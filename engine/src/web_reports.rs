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
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};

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

/// What a fresh read returns to `answer`.
pub(crate) struct Fresh {
    pub report: Value,
    /// Replace the kept copy with this one.
    pub keep: bool,
    /// Every part was read: while inputs stay the same, do not read again.
    pub complete: bool,
}

/// The last read of one report in this process.
struct Last {
    at: Instant,
    /// The same moment as text, for the page.
    read_at: String,
    key: String,
    report: Value,
    refreshed: bool,
    complete: bool,
}

type Gate = Arc<Mutex<Option<Last>>>;

/// An incomplete read is not tried again on its own before this: a failure that
/// stays would else be read on every visit. Refresh always reads.
const RETRY_AFTER: Duration = Duration::from_secs(300);

/// The one way a slow report is answered.
///
/// 1. The kept copy, when its inputs are unchanged and the owner did not press
///    Refresh. No engine read, no cache clear.
/// 2. Else one read per person and report: a request that arrives while it
///    runs takes its result. An incomplete read of the same inputs answers for
///    `RETRY_AFTER`, and never replaces a complete kept copy.
///
/// `inputs` is the key of the inputs, `extra` what else the answer depends on.
/// The second value is when a reused report was read.
///
/// Lifecycle scope: both statics are process scope and hold, per person, the
/// last inputs key and the last read of each report.
pub(crate) fn answer(
    user: &UserHome,
    stem: &str,
    inputs: Option<String>,
    extra: &str,
    refresh: bool,
    read: impl FnOnce() -> Result<Fresh, Fail>,
) -> Result<(Value, Option<String>), Fail> {
    static GATES: LazyLock<Mutex<HashMap<(PathBuf, String), Gate>>> =
        LazyLock::new(Default::default);
    static SEEN: LazyLock<Mutex<HashMap<PathBuf, String>>> = LazyLock::new(Default::default);
    let arrived = Instant::now();
    let gate = GATES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry((user.home.clone(), stem.to_string()))
        .or_default()
        .clone();
    let mut last = gate.lock().unwrap_or_else(|e| e.into_inner());
    // No key (the inbox cannot be listed): never reuse.
    let key = inputs.as_ref().map(|i| format!("{i}|{extra}"));
    // A Refresh never takes the result of a read that was not a Refresh.
    if let (Some(last), Some(key)) = (last.as_ref(), &key)
        && last.at >= arrived
        && &last.key == key
        && (last.refreshed || !refresh)
    {
        return Ok((last.report.clone(), None));
    }
    if !refresh
        && let Some(key) = &key
        && let Some(kept) = cache::load(&user.home, &user.name, stem)
        && kept.complete
        && &kept.inputs == key
    {
        return Ok((kept.report, Some(kept.read_at)));
    }
    if !refresh
        && let (Some(last), Some(key)) = (last.as_ref(), &key)
        && !last.complete
        && &last.key == key
        && last.at.elapsed() < RETRY_AFTER
    {
        return Ok((last.report.clone(), Some(last.read_at.clone())));
    }
    let changed = {
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        let now = inputs.clone().unwrap_or_default();
        seen.insert(user.home.clone(), now.clone())
            .is_some_and(|was| was != now)
    };
    if refresh || changed {
        cache::clear();
        crate::shared_reads::forget();
    }
    let fresh = read()?;
    if let Some(key) = key {
        // A kept file that cannot be written only costs the speed-up.
        let replaces = fresh.complete
            || !cache::load(&user.home, &user.name, stem).is_some_and(|k| k.complete);
        if fresh.keep && replaces {
            let _ = cache::keep(
                &user.home,
                &user.name,
                stem,
                &key,
                fresh.complete,
                &fresh.report,
            );
        }
        *last = Some(Last {
            at: Instant::now(),
            read_at: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            key,
            report: fresh.report.clone(),
            refreshed: refresh,
            complete: fresh.complete,
        });
    }
    Ok((fresh.report, None))
}

/// The weekly fields that only a live answer carries: today's decision and
/// balance checks. A kept copy shown before the check never has them.
const LIVE_ONLY: [&str; 4] = ["automatic", "monthly", "cardReviews", "syncPreview"];

/// `GET /api/weekly?user=&week=`: the weekly report of one week.
pub fn weekly(
    user: &UserHome,
    today: NaiveDate,
    week: Option<&str>,
    token: Option<&str>,
    refresh: bool,
) -> Result<Value, Fail> {
    let asked = week_parts(user, today, week)?.1;
    let live = asked == current_week(today);
    let stem = if live {
        cache::weekly_stem(&asked.to_string())
    } else {
        Some(format!("weekly-past-{asked}"))
    }
    .ok_or((400, "week is a Sunday date such as 2026-10-18".to_string()))?;
    // The inputs as they are before the read: a change during it shows as older.
    let inputs = crate::web::session::inputs_key(user, today);
    let owner = token.is_some_and(crate::tasks::start::owner_token_ok);
    let (mut report, read_at) = answer(
        user,
        &stem,
        inputs,
        &format!("owner={owner}"),
        refresh,
        || {
            let mut report = read_weekly(user, today, week, token)?;
            let good = report["moneywiz"]["error"].is_null();
            // A report whose MoneyWiz read failed never replaces a good one.
            let keep = good
                || (crate::web_fix::read_key(user, today).is_none()
                    && cache::load(&user.home, &user.name, &stem)
                        .is_none_or(|k| !k.report["moneywiz"]["error"].is_null()));
            let has_db = crate::web_fix::read_key(user, today).is_some();
            let failed = failed_parts(&report, has_db);
            let complete = failed.is_empty();
            if !complete {
                // The page names these, and keeps a complete copy over this one.
                report["incomplete"] = json!(failed);
            }
            Ok(Fresh {
                report,
                keep,
                complete,
            })
        },
    )?;
    if let Some(at) = read_at {
        report["readAt"] = json!(at);
    }
    Ok(report)
}

/// The reads behind a weekly report that failed; empty when it is complete. A
/// failed one can pass on a later try with no input changed. A person without
/// MoneyWiz has nothing there to retry. A check that is unknown for a stable
/// reason (never run, no `since` day) did not fail.
fn failed_parts(report: &Value, has_db: bool) -> Vec<&'static str> {
    let failed_check = report["status"]["checks"]
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| {
            let why = c["why"].as_str().unwrap_or("");
            c["state"] == "unknown"
                && (c["id"] == "category-decisions"
                    || (why.starts_with("moneywiz coverage: ") && !why.contains("`since`")))
        });
    [
        ("Transfers", !report["transfers"]["error"].is_null()),
        ("MoneyWiz", has_db && !report["moneywiz"]["error"].is_null()),
        ("Budgets", has_db && !report["budgets"]["error"].is_null()),
        ("MoneyWiz checks", has_db && failed_check),
    ]
    .into_iter()
    .filter_map(|(name, failed)| failed.then_some(name))
    .collect()
}

fn read_weekly(
    user: &UserHome,
    today: NaiveDate,
    week: Option<&str>,
    token: Option<&str>,
) -> Result<Value, Fail> {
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
/// changed since. Without `week`, the newest week kept stands in until this
/// week is read. `numbersAsOf` is the day it was read, never today, and the
/// live-only fields are left out. 404 when nothing good is kept.
pub fn weekly_kept(
    user: &UserHome,
    today: NaiveDate,
    week: Option<&str>,
    token: Option<&str>,
) -> Result<Value, Fail> {
    let asked = week_parts(user, today, week)?.1;
    let mut stems: Vec<String> = cache::weekly_stem(&asked.to_string()).into_iter().collect();
    if week.is_none() {
        let mut older: Vec<String> = std::fs::read_dir(user.data())
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                let week = name.strip_prefix("weekly-last-")?.strip_suffix(".json")?;
                (week < asked.to_string().as_str())
                    .then(|| cache::weekly_stem(week))
                    .flatten()
            })
            .collect();
        older.sort();
        stems.extend(older.into_iter().rev());
    }
    let mut kept = stems
        .iter()
        .find_map(|stem| {
            cache::load(&user.home, &user.name, stem).filter(|k| k.report["live"] == true)
        })
        .ok_or((404, "no kept report".to_string()))?;
    if let Some(report) = kept.report.as_object_mut() {
        for field in LIVE_ONLY {
            report.remove(field);
        }
    }
    if let Some(day) = kept.read_at.get(..10) {
        kept.report["numbersAsOf"] = json!(day);
    }
    let owner = token.is_some_and(crate::tasks::start::owner_token_ok);
    let base = crate::web::session::inputs_key(user, today).unwrap_or_default();
    Ok(kept.json(&format!("{base}|owner={owner}")))
}

/// The key a kept plan or strategy is compared with, to say whether an input
/// changed since it was read.
fn inputs_now(user: &UserHome, today: NaiveDate) -> String {
    let base = crate::web::session::inputs_key(user, today).unwrap_or_default();
    format!("{base}|")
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

/// `GET /api/strategy?user=`, from the kept copy while nothing changed.
pub fn strategy_answer(user: &UserHome, today: NaiveDate, refresh: bool) -> Result<Value, Fail> {
    let inputs = crate::web::session::inputs_key(user, today);
    let (mut report, read_at) = answer(user, "strategy-last", inputs, "", refresh, || {
        Ok(Fresh {
            report: strategy(user, today)?,
            keep: true,
            complete: true,
        })
    })?;
    if let Some(at) = read_at {
        report["readAt"] = json!(at);
    }
    Ok(report)
}

/// `GET /api/plan?user=` as JSON text (its key order is kept), from the kept
/// copy while nothing changed.
pub fn plan_answer(user: &UserHome, today: NaiveDate, refresh: bool) -> Result<String, Fail> {
    let inputs = crate::web::session::inputs_key(user, today);
    let (report, read_at) = answer(user, "plan-last", inputs, "", refresh, || {
        let plan = crate::web::plan_payload(user, today)
            .map_err(|e| (500, format!("not ported yet: {}", e.0)))?;
        Ok(Fresh {
            report: Value::String(pyjson::dumps(&plan, None, false)),
            keep: true,
            complete: true,
        })
    })?;
    let text = report
        .as_str()
        .filter(|t| t.starts_with('{'))
        .ok_or((500, "bad report JSON".to_string()))?;
    Ok(match read_at {
        Some(at) => format!("{{\"readAt\":{},{}", json!(at), &text[1..]),
        None => text.to_string(),
    })
}

/// `GET /api/strategy-kept?user=`: the kept copy only, as JSON text.
pub fn strategy_kept(user: &UserHome, today: NaiveDate) -> Result<String, Fail> {
    let kept = cache::load(&user.home, &user.name, "strategy-last")
        .ok_or((404, "no kept report".to_string()))?;
    Ok(kept.json(&inputs_now(user, today)).to_string())
}

/// `GET /api/plan-kept?user=`: the kept copy only, as JSON text.
pub fn plan_kept(user: &UserHome, today: NaiveDate) -> Result<String, Fail> {
    let kept = cache::load(&user.home, &user.name, "plan-last")
        .ok_or((404, "no kept report".to_string()))?;
    let plan = kept
        .report
        .as_str()
        .ok_or((404, "no kept report".to_string()))?;
    let older = kept.inputs != inputs_now(user, today);
    Ok(format!(
        "{{\"kept\":{{\"readAt\":{},\"older\":{older}}},\"report\":{plan}}}",
        json!(kept.read_at)
    ))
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

#[cfg(test)]
mod complete_tests {
    use super::{Fresh, answer, cache, failed_parts};
    use crate::core::paths::UserHome;
    use serde_json::{Value, json};

    #[test]
    fn a_failed_category_check_never_replaces_a_complete_copy() {
        let home = std::env::temp_dir().join(format!("cashcast-keep-{}", std::process::id()));
        std::fs::create_dir_all(home.join("data")).unwrap();
        let user = UserHome {
            name: "alex".into(),
            home: home.clone(),
        };
        let read = |check: Value, inputs: &str| {
            let report = report(check);
            let complete = failed_parts(&report, true).is_empty();
            answer(&user, "weekly-test", Some(inputs.into()), "", false, || {
                Ok(Fresh {
                    report,
                    keep: true,
                    complete,
                })
            })
            .unwrap()
        };
        read(json!({"id": "category-decisions", "state": "pass"}), "one");
        read(
            json!({"id": "category-decisions", "state": "unknown", "why": "CANARY locked"}),
            "two",
        );
        let kept = cache::load(&home, "alex", "weekly-test").unwrap();
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(kept.report["status"]["checks"][0]["state"], "pass");
    }

    fn report(check: Value) -> Value {
        json!({"transfers": {}, "moneywiz": {}, "budgets": {}, "status": {"checks": [check]}})
    }

    #[test]
    fn a_failed_check_is_read_again() {
        let ok = report(json!({"id": "moneywiz-coverage", "state": "pass", "why": ""}));
        assert!(failed_parts(&ok, true).is_empty());
        for failed in [
            json!({"id": "category-decisions", "state": "unknown", "why": "CANARY locked"}),
            json!({"id": "moneywiz-coverage", "state": "unknown", "why": "moneywiz coverage: CANARY"}),
        ] {
            assert!(!failed_parts(&report(failed.clone()), true).is_empty(), "{failed}");
            assert!(failed_parts(&report(failed), false).is_empty());
        }
        // Unknown for a stable reason: another read would say the same.
        for stable in [
            json!({"id": "forecast-run", "state": "unknown", "why": "never ran"}),
            json!({"id": "moneywiz-coverage", "state": "unknown",
                   "why": "moneywiz coverage: no `since` day under [moneywiz]"}),
        ] {
            assert!(failed_parts(&report(stable), true).is_empty());
        }
    }
}
