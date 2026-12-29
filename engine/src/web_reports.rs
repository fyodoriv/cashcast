//! The weekly report and the strategy, as data for two views of the local web
//! app (`GET /api/weekly`, `GET /api/strategy`). They replace the hand-built
//! standalone Sunday page and the strategy HTML file.
//!
//! Numbers come from the engine at request time. Text the agent writes each
//! week comes from the private profile (decision 0019): `[[weekly_notes]]` for
//! the week's notes, and the `[investment_strategy]` keys the weekly already
//! sets (`weekly_actions`, `weekly_hold`, `calendar`, `account_checks`).
//! Nothing here uploads anything: the routes sit behind the same loopback host
//! and token check as every other route in `web.rs`.

pub mod automatic;
mod monthly;
pub mod status;

use crate::core::paths::UserHome;
use crate::core::pyjson;
use chrono::NaiveDate;
use serde_json::{Value, json};

pub mod cache;

pub use status::{take_baseline, take_weekly_baseline};

/// An error reply: (HTTP status, message).
pub type Fail = (u16, String);

/// Standalone reports must still follow the system when opened offline.
pub(crate) const REPORT_THEME: &str = concat!(
    r#"<meta name="color-scheme" content="light dark"><style>"#,
    include_str!("../../web/src/palette.css"),
    "a { color: var(--accent); } :focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; }</style>"
);

/// Process scope. A guided run uses the same UI as a browser review.
pub fn guided_ui() -> bool {
    std::env::var("CASHCAST_GUIDED_UI").as_deref() == Ok("1")
}

/// True while the old standalone Sunday file is still written (setting
/// `weekly.standalone_file`, off by default; a file written earlier stays on disk).
pub fn standalone_file_on() -> bool {
    !guided_ui() && crate::core::settings::get("weekly.standalone_file").is_ok_and(|v| v.truthy())
}

/// The line the weekly prints so the owner can open the report. It holds no
/// token: the page keeps the token from the link `bin/cashcast` printed.
pub fn open_line(port: u16) -> String {
    if guided_ui() {
        return "Open the Weekly report in Cashcast. Forecast and Investment strategy are in the same app.".into();
    }
    format!(
        "Open this week's report: http://127.0.0.1:{port}/#/weekly (run bin/cashcast first if it is closed). \
         No standalone Sunday file is written. To write the old one too: bin/cashcast config set weekly.standalone_file true"
    )
}

/// Whole cents of a money text such as "1,200.50" or "-3.10".
fn cents_of(text: &str) -> Option<i64> {
    let t: String = text.trim().chars().filter(|c| *c != ',').collect();
    t.parse::<f64>().ok().map(|f| (f * 100.0).round() as i64)
}

/// The rows of the transfer plan text (`bin/cashcast transfers`): each move
/// (from, to, amount, by when, why) and each card payment. Day 1 is today.
/// Why the transfer plan is empty when no live balance was read today.
pub const TRANSFERS_NEED_BALANCES: &str = "Not read this week: the transfer plan needs live balances. Read each balance on its site (weekly step 2c), then refresh.";

/// The coverage the status check uses (`moneywiz coverage`, since the
/// `[moneywiz] since` day), as one number and its start day. One measure
/// for the whole weekly view.
pub fn coverage_value(totals: Result<(NaiveDate, usize, usize, usize), String>) -> Value {
    match totals {
        Ok((since, covered, rows, _)) if rows > 0 => json!({
            "percent": (covered as f64 * 1000.0 / rows as f64).round() / 10.0,
            "since": since.to_string(),
        }),
        _ => Value::Null,
    }
}

/// `moneywiz budgets --check` text as data: the table headers and rows, the
/// "N of M" line and the notes, so the view needs no markdown.
pub fn budgets_view(text: &str) -> Value {
    let cells = |l: &str| -> Vec<String> {
        l.trim()
            .trim_matches('|')
            .split('|')
            .map(|c| c.trim().replace("**", ""))
            .collect()
    };
    let table: Vec<&str> = text.lines().filter(|l| l.starts_with('|')).collect();
    let headers = table.first().map(|l| cells(l)).unwrap_or_default();
    let rows: Vec<Vec<String>> = table
        .iter()
        .skip(1)
        .filter(|l| !l.starts_with("|---"))
        .map(|l| cells(l))
        .collect();
    let summary = text
        .lines()
        .find(|l| l.contains("budgets count every row"))
        .unwrap_or("")
        .to_string();
    let notes: Vec<String> = text
        .lines()
        .filter_map(|l| l.strip_prefix("- "))
        .map(|l| l.replace("**", ""))
        .collect();
    let empty = if rows.is_empty() {
        text.lines()
            .find(|l| l.contains("holds no budget"))
            .map(str::to_string)
    } else {
        None
    };
    json!({"headers": headers, "rows": rows, "summary": summary, "notes": notes, "empty": empty})
}

/// The plan's own warning that it is not complete, or that an account stays
/// short: the web view must not read as "nothing to do" then.
pub fn transfer_caveat(text: &str) -> Option<&str> {
    text.lines().find(|l| {
        l.starts_with("The plan is not complete")
            || l.starts_with("No transfer is planned, but")
            || l.starts_with("Wait for pay to clear.")
    })
}

/// Keep waiting moves out of dated estimates. Their condition is the next step.
pub fn transfer_holds(text: &str) -> Vec<String> {
    let mut section = "";
    let mut held = Vec::new();
    for line in text.lines() {
        if let Some(title) = line.strip_prefix("## ") {
            section = title;
        }
        if let Some(item) = line.strip_prefix("- ") {
            if section == "Wait for pay" {
                let estimate = item
                    .strip_prefix("Pay the full current balance of ")
                    .unwrap_or(item);
                held.push(format!("Wait for pay · {estimate}"));
            } else if (section.starts_with("Card payments") && item.starts_with("Hold "))
                || section == "Check"
            {
                held.push(item.to_string());
            }
        }
    }
    held
}

pub fn transfer_rows(text: &str, today: NaiveDate) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut day = 1_i64;
    let mut last_day = 1_i64;
    let mut in_payments = false;
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("## Day ") {
            day = rest
                .split(|c: char| !c.is_ascii_digit())
                .next()
                .and_then(|n| n.parse().ok())
                .unwrap_or(1);
            last_day = day;
            in_payments = false;
        } else if line.starts_with("## ") {
            in_payments = line.starts_with("## Card payments");
        } else if let Some(item) = line.strip_prefix("- ") {
            if in_payments {
                // "Pay the full current balance of CARD from BANK: $AMOUNT"
                if let Some(rest) = item.strip_prefix("Pay the full current balance of ")
                    && let Some((card, tail)) = rest.split_once(" from ")
                    && let Some((bank, amount)) = tail.rsplit_once(": ")
                {
                    rows.push(json!({
                        "kind": "payment",
                        "from": bank,
                        "to": card,
                        "amount": amount,
                        "by": (today + chrono::Duration::days(last_day - 1)).to_string(),
                        "why": "Full balance estimate before scheduled payments or autopay",
                    }));
                }
            } else if let Some((pair, tail)) = item.split_once(": **")
                && let Some((from, to)) = pair.split_once(" \u{2192} ")
                && let Some((amount, why)) = tail.split_once("** (")
            {
                rows.push(json!({
                    "kind": "move",
                    "from": from,
                    "to": to,
                    "amount": amount,
                    "by": (today + chrono::Duration::days(day - 1)).to_string(),
                    "why": why.trim_end_matches(')'),
                }));
            }
        }
    }
    rows
}

/// Adds `fromId` and `toId` beside the labels a transfer row shows, for
/// programs only: a page shows `from` and `to`. Two accounts that share a name
/// get different labels, so every row keeps both ids.
pub fn with_ids(mut rows: Vec<Value>, user: &UserHome) -> Vec<Value> {
    let text = std::fs::read_to_string(user.profile()).unwrap_or_default();
    let profile: toml::Value =
        toml::from_str(&text).unwrap_or(toml::Value::Table(Default::default()));
    let mut ids: Vec<String> = Vec::new();
    for (table, key) in [("banking", "accounts"), ("wallet", "cards")] {
        let list = profile
            .get(table)
            .and_then(|t| t.get(key))
            .and_then(|l| l.as_array());
        ids.extend(
            list.into_iter()
                .flatten()
                .filter_map(|e| e.get("id").and_then(|i| i.as_str()))
                .map(str::to_string),
        );
    }
    let refs: Vec<&str> = ids.iter().map(String::as_str).collect();
    // The same distinct names the transfer plan printed.
    let labels = crate::labels::Labels::load(&text).distinct(&refs);
    let by_label: std::collections::BTreeMap<String, String> =
        ids.iter().map(|i| (labels.label(i), i.clone())).collect();
    for r in &mut rows {
        for (label_key, id_key) in [("from", "fromId"), ("to", "toId")] {
            if let Some(id) = r[label_key].as_str().and_then(|l| by_label.get(l)).cloned() {
                r[id_key] = json!(id);
            }
        }
    }
    rows
}

/// One row per MoneyWiz account from the Bank sync view: MoneyWiz balance,
/// bank balance, the difference, and the last day of its export.
pub fn account_rows(view: &Value) -> Vec<Value> {
    let Some(list) = view["accounts"].as_array() else {
        return Vec::new();
    };
    list.iter()
        .map(|a| {
            let note = a["balance"].as_str().unwrap_or("");
            // "MoneyWiz X vs bank Y after sync" | "matches the bank (Y)" | "MoneyWiz X after sync"
            let (mw, bank): (Option<&str>, Option<&str>) =
                if let Some(rest) = note.strip_prefix("MoneyWiz ") {
                    match rest.split_once(" vs bank ") {
                        Some((x, y)) => (Some(x), y.strip_suffix(" after sync")),
                        None => (rest.strip_suffix(" after sync"), None),
                    }
                } else if let Some(y) = note
                    .strip_prefix("matches the bank (")
                    .and_then(|r| r.strip_suffix(')'))
                {
                    (Some(y), Some(y))
                } else {
                    (None, None)
                };
            let diff = match (mw.and_then(cents_of), bank.and_then(cents_of)) {
                (Some(m), Some(b)) => Some(m - b),
                _ => None,
            };
            let mut out = json!({
                "account": a["moneywiz"],
                "moneywiz": mw,
                "bank": bank,
                "difference": diff.map(|d| crate::money::fmt_cents(d.abs())),
                "off": diff.map(|d| d != 0),
                "lastDay": a["to"],
                "note": note,
            });
            if a["monthly"] == true {
                out["monthly"] = json!(true);
            }
            out
        })
        .collect()
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    v[key]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

fn profile_value(user: &UserHome, key: &str) -> Value {
    crate::core::users::load_profile(user)
        .ok()
        .and_then(|p| p.get(key).and_then(|v| serde_json::to_value(v).ok()))
        .unwrap_or(Value::Null)
}

/// The Sunday that ends the week `today` belongs to the review of: the most
/// recent Sunday on or before `today`.
fn current_week(today: NaiveDate) -> NaiveDate {
    status::week_start(today)
}

fn note_entry(n: &Value) -> Value {
    json!({
        "today": strings(n, "today"),
        "restOfWeek": strings(n, "rest_of_week"),
        "changed": strings(n, "changed"),
        "improvements": strings(n, "improvements"),
        "checked": strings(n, "checked"),
        "asks": n["asks"].as_array().map(|a| a.iter().map(|x| json!({
            "title": x["title"].as_str().unwrap_or(""),
            "steps": strings(x, "steps"),
        })).collect::<Vec<_>>()).unwrap_or_default(),
    })
}

fn actions_block(
    user: &UserHome,
    policy: &Value,
    today: NaiveDate,
    reads: &crate::second_source::Day,
) -> Value {
    let as_of = policy["actions_as_of"].as_str().unwrap_or("").to_string();
    let rows: Vec<Value> = policy["weekly_actions"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|r| {
                    json!({
                        "when": r["when"].as_str().unwrap_or(""),
                        "action": r["action"].as_str().unwrap_or(""),
                        "why": r["why"].as_str().unwrap_or(""),
                        "planB": r["plan_b"].as_str().unwrap_or(""),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    // The investment brief shows these only on the day they were set.
    let stale = as_of != today.to_string();
    let wallet = profile_value(user, "wallet");
    let cards = wallet["cards"].as_array().map_or(&[][..], Vec::as_slice);
    let payments =
        crate::strategy::investment_review::payment_decisions(policy, today, cards, reads);
    json!({"asOf": as_of, "stale": stale, "rows": rows,"payments":payments})
}

fn holds(policy: &Value) -> Value {
    json!(
        policy["weekly_hold"]
            .as_array()
            .map(|a| a
                .iter()
                .map(|h| match h.as_str() {
                    Some(text) => json!({"title": "", "text": text}),
                    None => json!({
                        "title": h["title"].as_str().unwrap_or(""),
                        "text": h["text"].as_str().unwrap_or(""),
                    }),
                })
                .collect::<Vec<_>>())
            .unwrap_or_default()
    )
}

fn calendar(policy: &Value) -> Value {
    json!(
        policy["calendar"]
            .as_array()
            .map(|a| a
                .iter()
                .map(|c| json!({
                    "by": c["by"].as_str().unwrap_or(""),
                    "title": c["title"].as_str().unwrap_or(""),
                    "action": c["action"].as_str().unwrap_or(""),
                    "why": c["why"].as_str().unwrap_or(""),
                    "planB": c["plan_b"].as_str().unwrap_or(""),
                    "done": c["done"].as_bool().unwrap_or(false),
                }))
                .collect::<Vec<_>>())
            .unwrap_or_default()
    )
}

fn five_day(user: &UserHome, policy: &Value, today: NaiveDate) -> Value {
    let listed = status::evidence_accounts(user, policy);
    let mut joined = policy.clone();
    crate::kraken_orders::join(user, &mut joined);
    let monthly = status::monthly_accounts(user, listed.as_deref().unwrap_or_default());
    let rows = status::five_day_rows_for(&joined, today, listed.as_deref().ok(), &monthly);
    // A list that was not read never reads as verified.
    let all = listed.is_ok() && !rows.is_empty() && rows.iter().all(|r| status::five_day_ok(&r.4));
    json!({
        "allVerified": all,
        "unread": listed.as_ref().err(),
        "rows": rows.iter().map(|r| json!({
            "account": r.0, "holdings": r.1, "balance": r.2, "orders": r.3, "status": r.4, "cause": r.5,
        })).collect::<Vec<_>>(),
    })
}

fn plan_json(
    user: &UserHome,
    today: NaiveDate,
    preview_token: Option<&str>,
    checks: Option<&crate::second_source::Day>,
) -> Result<(Value, Option<Value>), Fail> {
    let mut preview = None;
    let mut monthly = None;
    let mut card_reviews = None;
    let plan = crate::profile::timed("plan (forecast, cards)", || {
        crate::web::plan_payload_with_tasks(user, today, |ctx, tasks| {
            monthly = checks.map(|reads| monthly::facts(ctx, reads));
            if preview_token.is_some_and(crate::tasks::start::owner_token_ok) {
                card_reviews = checks.map(|reads| automatic::card_reviews(ctx, reads));
                preview = automatic::sync_preview(user, ctx.sit.today, &ctx.sit.profile, tasks);
            }
        })
    })
    .map_err(|e| (500, format!("not ported yet: {}", e.0)))?;
    let mut data: Value = serde_json::from_str(&pyjson::dumps(&plan, None, false))
        .map_err(|e| (500, e.to_string()))?;
    if let Some(facts) = monthly {
        data["monthly"] = facts;
    }
    if let Some(cards) = card_reviews {
        data["cardReviews"] = cards;
    }
    Ok((data, preview))
}

/// The week list, the asked week, its note and the investment policy: the
/// parts of a weekly report that come from the profile alone.
fn week_parts(
    user: &UserHome,
    today: NaiveDate,
    week: Option<&str>,
) -> Result<(Vec<String>, NaiveDate, Value, Value), Fail> {
    let live_week = current_week(today);
    let notes = profile_value(user, "weekly_notes");
    let mut weeks: Vec<String> = notes
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|n| n["week"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    weeks.push(live_week.to_string());
    weeks.sort();
    weeks.dedup();
    weeks.reverse();
    let asked = match week {
        None => live_week,
        Some(w) => w
            .parse::<NaiveDate>()
            .map_err(|_| (400, "week is a Sunday date such as 2026-10-18".to_string()))?,
    };
    let note = notes
        .as_array()
        .and_then(|a| {
            a.iter()
                .find(|n| n["week"].as_str() == Some(&asked.to_string()))
        })
        .map(note_entry)
        .unwrap_or_else(|| note_entry(&Value::Null));
    let policy = profile_value(user, "investment_strategy");
    Ok((weeks, asked, note, policy))
}

/// `GET /api/weekly?user=&week=`: the weekly report of one week.
pub fn weekly(
    user: &UserHome,
    today: NaiveDate,
    week: Option<&str>,
    token: Option<&str>,
    refresh: bool,
) -> Result<Value, Fail> {
    if refresh {
        cache::clear();
        crate::shared_reads::forget();
    }
    // The inputs as they are before the read: a change during it shows as older.
    let inputs = crate::web_fix::weekly_inputs_key(user, today);
    let live_week = current_week(today);
    let (weeks, asked, note, policy) = week_parts(user, today, week)?;
    let checks = (asked == live_week).then(|| crate::second_source::resolve(&user.home, today));
    let (plan, preview) = plan_json(
        user,
        today,
        token.filter(|_| checks.is_some()),
        checks.as_ref(),
    )?;
    let Some(checks) = checks else {
        // A past week keeps its notes and the numbers stored when its run started.
        // Live numbers are not kept for past weeks, so none are shown.
        let past = status::baseline_for_week(user, asked).map(|(on, values, labels)| {
            json!({
                "takenOn": on,
                "rows": values.iter().map(|(id, v)| json!({
                    "id": id,
                    "label": labels.get(id).unwrap_or(id),
                    "value": v,
                })).collect::<Vec<_>>(),
            })
        });
        return Ok(json!({
            "user": plan["user"],
            "today": today.to_string(),
            "week": asked.to_string(),
            "weeks": weeks,
            "live": false,
            "numbersAsOf": today.to_string(),
            "status": Value::Null,
            "pastBaseline": past,
            "notes": note,
            "actions": actions_block(user, &policy, today, &Default::default()),
            "holds": holds(&policy),
            "calendar": calendar(&policy),
            "forecast": {"rows": [], "low": Value::Null, "floor": Value::Null, "accuracy": Value::Null},
            "netTotal": Value::Null,
            "cards": Value::Null,
            "tasks": [],
            "moneywiz": {"rows": []},
            "transfers": {"rows": []},
            "budgets": {},
            "fiveDay": {"allVerified": false, "rows": []},
        }));
    };
    let this_month = today.format("%Y-%m").to_string();
    let rows: Vec<Value> = plan["forecast"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|r| r["month"].as_str().unwrap_or("") >= this_month.as_str())
                .take(6)
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let low = rows
        .iter()
        .min_by(|a, b| {
            a["end"]
                .as_f64()
                .unwrap_or(f64::MAX)
                .total_cmp(&b["end"].as_f64().unwrap_or(f64::MAX))
        })
        .map(|r| json!({"month": r["month"], "end": r["end"]}))
        .unwrap_or(Value::Null);
    // The slow reads run at the same time; each keeps its result for the
    // lines below, which then find them ready.
    let balances: Vec<_> = checks
        .verified
        .iter()
        .map(|v| format!("{}={}", v.id, crate::fetch_run::dollars(v.cents)))
        .collect();
    std::thread::scope(|s| {
        s.spawn(|| status::prewarm(user, today, token));
        if !balances.is_empty() {
            s.spawn(|| {
                let mut a = vec!["transfers"];
                for b in &balances {
                    a.extend(["--balance", b.as_str()]);
                }
                let _ = status::run_engine(user, &a, token);
            });
        }
    });
    let view = status::sync_view(user, today, token);
    let moneywiz = match &view {
        Ok(v) => json!({
            "accounts": v["accounts"].as_array().map_or(0, Vec::len),
            "toAdd": v["accounts"].as_array().map_or(0, |a| a.iter().map(|x| x["add"].as_array().map_or(0, Vec::len)).sum::<usize>()),
            "coverage": coverage_value(status::coverage_totals(user, today)),
            "links": v["links"],
            "rows": account_rows(v),
        }),
        Err(e) => json!({"error": e}),
    };
    let mut args = vec!["transfers"];
    for b in &balances {
        args.extend(["--balance", b.as_str()]);
    }
    let transfers = if balances.is_empty() {
        let mut why = TRANSFERS_NEED_BALANCES.to_string();
        if !crate::fetch_run::unverified_for(&user.home, today).is_empty() {
            why +=
                " Some were read on their site and have no second source yet: type those yourself.";
        }
        if let Some(line) = crate::second_source::unreadable(&user.home) {
            why = format!("{why} {line}");
        }
        json!({"rows": [], "notRead": why})
    } else {
        match status::run_engine(user, &args, token) {
            Ok(t) => json!({
                "rows": with_ids(transfer_rows(&t, today), user),
                "caveat": transfer_caveat(&t),
                "holds": transfer_holds(&t),
                "text": t,
            }),
            Err(e) => json!({"rows": [], "error": e}),
        }
    };
    let budgets = match status::budgets_text(user, today, token) {
        Ok(t) => budgets_view(&t),
        Err(e) => json!({"error": e}),
    };
    let st = status::build_with(user, today, token, Some(&view));
    let mut report = json!({
        "user": plan["user"],
        "today": today.to_string(),
        "week": asked.to_string(),
        "weeks": weeks,
        "live": true,
        "pastBaseline": Value::Null,
        "numbersAsOf": today.to_string(),
        "status": st,
        "notes": note,
        "actions": actions_block(user, &policy, today, &checks),
        "holds": holds(&policy),
        "calendar": calendar(&policy),
        "forecast": {
            "rows": rows,
            "investToday": plan["headline"]["investToday"],
            "total": plan["headline"]["canInvest"],
            "by": plan["forecast"].as_array().and_then(|a| a.last()).map(|r| r["month"].clone()),
            "low": low,
            "floor": plan["headline"]["forecastFloor"],
            "accuracy": plan["forecastAccuracy"],
        },
        "netTotal": plan["netTotal"],
        "cards": plan["cashback"],
        "tasks": plan["tasks"],
        "moneywiz": moneywiz,
        "transfers": transfers,
        "budgets": budgets,
        "fiveDay": five_day(user, &policy, today),
    });
    // The next open shows this report at once, while the next read runs.
    // A kept file that cannot be written only costs that speed-up. A report
    // whose MoneyWiz read failed is not "good": the last good one stays.
    if report["moneywiz"]["error"].is_null() {
        let _ = cache::keep_report(&user.home, &user.name, &asked.to_string(), &inputs, &report);
    }
    // Only live reports carry today's decision and balance checks.
    report["automatic"] = automatic::summarize(user, today, &checks);
    report["monthly"] = plan["monthly"].clone();
    if let Some(cards) = plan.get("cardReviews") {
        report["cardReviews"] = cards.clone();
    }
    report["syncPreview"] = preview.unwrap_or(Value::Null);
    Ok(report)
}

/// `GET /api/weekly-kept?user=&week=`: the last good report of the week, read
/// from the kept file only (fast), with when it was read and whether an input
/// changed since. `numbersAsOf` is the day it was read, never today. 404 when
/// nothing good is kept.
pub fn weekly_kept(user: &UserHome, today: NaiveDate, week: Option<&str>) -> Result<Value, Fail> {
    let asked = week_parts(user, today, week)?.1;
    let inputs = crate::web_fix::weekly_inputs_key(user, today);
    let kept = cache::load_report(&user.home, &user.name, &asked.to_string(), &inputs)
        .ok_or((404, "no kept report".to_string()))?;
    let mut out = kept.json();
    if let Some(day) = kept.read_at.get(..10) {
        out["report"]["numbersAsOf"] = json!(day);
    }
    Ok(out)
}

/// `GET /api/weekly-text?user=&week=`: the parts that come from the profile
/// alone (today, rest of the week, changes, improvements, actions, holds,
/// calendar, the week list). No slow read: it answers at once.
pub fn weekly_text(user: &UserHome, today: NaiveDate, week: Option<&str>) -> Result<Value, Fail> {
    let live_week = current_week(today);
    let (weeks, asked, note, policy) = week_parts(user, today, week)?;
    Ok(json!({
        "today": today.to_string(),
        "week": asked.to_string(),
        "weeks": weeks,
        "live": asked == live_week,
        "notes": note,
        "actions": actions_block(user, &policy, today, &Default::default()),
        "holds": holds(&policy),
        "calendar": calendar(&policy),
    }))
}

/// `GET /api/strategy?user=`: the strategy sections and the saved investment plan.
pub fn strategy(user: &UserHome, today: NaiveDate) -> Result<Value, Fail> {
    let policy = profile_value(user, "investment_strategy");
    let (plan, _) = plan_json(user, today, None, None)?;
    let wanted = [
        "net_total",
        "reserve",
        "invest",
        "invest_plan",
        "tax",
        "review",
    ];
    let sections: Vec<Value> = plan["sections"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|s| wanted.contains(&s["id"].as_str().unwrap_or("")))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let saved_path = user.out().join("investment-strategy.md");
    let saved = std::fs::read_to_string(&saved_path).ok().map(|md| {
        let day = std::fs::metadata(&saved_path)
            .and_then(|m| m.modified())
            .map(|t| {
                chrono::DateTime::<chrono::Local>::from(t)
                    .date_naive()
                    .to_string()
            })
            .unwrap_or_default();
        json!({"markdown": md, "savedOn": day})
    });
    Ok(json!({
        "user": plan["user"],
        "today": today.to_string(),
        "sections": sections,
        "saved": saved,
        "actions": actions_block(user, &policy, today, &crate::second_source::resolve(&user.home, today)),
        "holds": holds(&policy),
        "calendar": calendar(&policy),
        "fiveDay": five_day(user, &policy, today),
        "headline": plan["headline"],
    }))
}
