//! The status of the latest weekly sync: one line and one row per check.
//!
//! One source feeds the Weekly view (`GET /api/weekly`, field `status`) and
//! the CLI (`bin/cashcast weekly --status [--json]`). Every check is read at
//! request time. A value that cannot be read is `unknown` with the reason,
//! never `pass`. The line says "finished" only when every check passes.

use crate::core::paths::UserHome;
use chrono::{Datelike, Duration, NaiveDate};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Pass,
    /// Measured, and short of its target.
    Open,
    /// Waiting on the owner: nothing the agent can do.
    Blocked,
    /// Could not be read (consent withheld, a command failed, no data yet).
    Unknown,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Pass => "pass",
            State::Open => "open",
            State::Blocked => "blocked",
            State::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Check {
    pub id: String,
    pub group: String,
    pub label: String,
    pub state: State,
    pub value: String,
    pub target: String,
    pub measured_on: Option<String>,
    pub why: String,
    pub next_text: String,
    pub next_who: String,
    pub link: Option<String>,
    pub baseline: Option<String>,
    /// What the check counts, one entry each (name, count, next step), when it
    /// counts items. Names are fixed check names: never a row.
    pub items: Vec<Value>,
}

impl Check {
    pub fn new(id: &str, group: &str, label: &str, state: State) -> Check {
        Check {
            id: id.into(),
            group: group.into(),
            label: label.into(),
            state,
            value: String::new(),
            target: String::new(),
            measured_on: None,
            why: String::new(),
            next_text: String::new(),
            next_who: "agent".into(),
            link: None,
            baseline: None,
            items: Vec::new(),
        }
    }
    fn value(mut self, v: impl Into<String>, target: &str) -> Check {
        self.value = v.into();
        self.target = target.into();
        self
    }
    fn on(mut self, day: impl ToString) -> Check {
        self.measured_on = Some(day.to_string());
        self
    }
    fn why(mut self, why: impl Into<String>) -> Check {
        self.why = why.into();
        self
    }
    fn next(mut self, text: &str, who: &str) -> Check {
        self.next_text = text.into();
        self.next_who = who.into();
        self
    }
    fn link(mut self, link: &str) -> Check {
        self.link = Some(link.into());
        self
    }
    /// A check that could not be read: never a pass.
    fn unknown(id: &str, group: &str, label: &str, target: &str, why: impl Into<String>) -> Check {
        Check::new(id, group, label, State::Unknown)
            .value("not read", target)
            .why(why)
            .next(
                "Run the weekly again, or read it with the command named in the reason.",
                "agent",
            )
    }
    fn json(&self) -> Value {
        // An open or unknown check always names its cause.
        let why = if self.state != State::Pass && self.why.is_empty() {
            format!("reads {}, target {}", self.value, self.target)
        } else {
            self.why.clone()
        };
        let mut out = json!({
            "id": self.id,
            "group": self.group,
            "label": self.label,
            "state": self.state.word(),
            "value": self.value,
            "target": self.target,
            "measuredOn": self.measured_on,
            "why": why,
            "next": {"text": self.next_text, "who": self.next_who},
            "link": self.link,
            "baseline": self.baseline,
        });
        if !self.items.is_empty() {
            out["items"] = Value::Array(self.items.clone());
        }
        out
    }
}

pub struct Overall {
    pub finished: bool,
    pub passed: usize,
    pub total: usize,
    pub line: String,
}

/// "Finished" only when there is at least one check and every one passes.
pub fn overall(checks: &[Check]) -> Overall {
    let passed = checks.iter().filter(|c| c.state == State::Pass).count();
    let total = checks.len();
    let finished = total > 0 && passed == total;
    let line = if finished {
        "Weekly sync: finished".to_string()
    } else {
        format!("Weekly sync: not finished, {passed} of {total} checks pass")
    };
    Overall {
        finished,
        passed,
        total,
        line,
    }
}

/// The Sunday that opens the week `today` is in.
pub fn week_start(today: NaiveDate) -> NaiveDate {
    today - Duration::days(today.weekday().num_days_from_sunday() as i64)
}

// ---------- the baseline: the value of each check when the weekly run started ----------

fn baseline_path(user: &UserHome) -> std::path::PathBuf {
    user.data().join("weekly-baseline.json")
}

/// A stored baseline: (day taken, value of each check id, label of each id).
type Stored = (String, BTreeMap<String, String>, BTreeMap<String, String>);

/// Every stored baseline by week. The file holds the last 12 weeks. An older
/// file with one week is read as that week.
fn read_all(user: &UserHome) -> BTreeMap<String, Stored> {
    let mut out = BTreeMap::new();
    let Some(v) = std::fs::read_to_string(baseline_path(user))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return out;
    };
    let strs = |x: &Value| -> BTreeMap<String, String> {
        x.as_object()
            .map(|o| {
                o.iter()
                    .filter_map(|(k, y)| Some((k.clone(), y.as_str()?.to_string())))
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut one = |week: &str, x: &Value| {
        if let Some(on) = x["takenOn"].as_str() {
            out.insert(
                week.to_string(),
                (on.to_string(), strs(&x["values"]), strs(&x["labels"])),
            );
        }
    };
    if let Some(weeks) = v["weeks"].as_object() {
        for (week, x) in weeks {
            one(week, x);
        }
    } else if let Some(week) = v["week"].as_str() {
        one(week, &v);
    }
    out
}

/// The baseline of the week that starts on `week` (a Sunday).
pub fn baseline_for_week(user: &UserHome, week: NaiveDate) -> Option<Stored> {
    read_all(user).remove(&week.to_string())
}

fn read_baseline(user: &UserHome, today: NaiveDate) -> Option<(String, BTreeMap<String, String>)> {
    baseline_for_week(user, week_start(today)).map(|(on, values, _)| (on, values))
}

/// `take_baseline` for a `weekly` run: a dry run stores nothing.
pub fn take_weekly_baseline(
    user: &UserHome,
    today: NaiveDate,
    dry_run: bool,
) -> Result<bool, String> {
    if dry_run {
        return Ok(false);
    }
    take_baseline(user, today)
}

/// How many stored values were not read.
fn unread(values: &BTreeMap<String, String>) -> usize {
    values.values().filter(|v| v.ends_with("(unknown)")).count()
}

/// Stores the value of every check once per week (the first weekly run of the
/// week). True when it wrote; false when this week already has one. A stored
/// baseline that is mostly unread (more than half "unknown") is replaced by a
/// read with a smaller share of unread values.
pub fn take_baseline(user: &UserHome, today: NaiveDate) -> Result<bool, String> {
    let stored = read_baseline(user, today);
    let checks = collect(user, today, None);
    let values: BTreeMap<String, String> = checks
        .iter()
        .map(|c| (c.id.clone(), format!("{} ({})", c.value, c.state.word())))
        .collect();
    if let Some((_, old)) = &stored
        && !(unread(old) * 2 > old.len()
            && unread(&values) * old.len() < unread(old) * values.len())
    {
        return Ok(false);
    }
    let labels: BTreeMap<String, String> = checks
        .iter()
        .map(|c| (c.id.clone(), c.label.clone()))
        .collect();
    let mut all = read_all(user);
    all.insert(
        week_start(today).to_string(),
        (today.to_string(), values, labels),
    );
    while all.len() > 12 {
        let Some(oldest) = all.keys().next().cloned() else {
            break;
        };
        all.remove(&oldest);
    }
    let weeks: BTreeMap<String, Value> = all
        .into_iter()
        .map(|(w, (on, values, labels))| {
            (
                w,
                json!({"takenOn": on, "values": values, "labels": labels}),
            )
        })
        .collect();
    std::fs::create_dir_all(user.data()).map_err(|e| e.to_string())?;
    let path = baseline_path(user);
    // A file that exists but does not parse is kept as `.bad`, not overwritten.
    if let Ok(text) = std::fs::read_to_string(&path)
        && serde_json::from_str::<Value>(&text).is_err()
    {
        let mut bad = path.clone().into_os_string();
        bad.push(".bad");
        std::fs::rename(&path, bad).map_err(|e| e.to_string())?;
    }
    // Write beside it, then rename: a crash leaves the old file whole.
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    crate::write_private(&tmp, &json!({"weeks": weeks}).to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(true)
}

// ---------- the checks ----------

fn days_text(n: i64) -> String {
    match n {
        0 => "today".into(),
        1 => "1 day ago".into(),
        n => format!("{n} days ago"),
    }
}

/// The calendar days rule of `investment_review/age.rs`, for one date.
fn within(raw: &str, today: NaiveDate, days: i64) -> bool {
    raw.parse::<NaiveDate>()
        .is_ok_and(|d| (0..=days).contains(&(today - d).num_days()))
}

/// One row of the five-day check:
/// (account, holdings, balance, orders, status, cause).
pub type FiveDayRow = (String, String, String, String, String, String);

/// Rows of the five-day check from the profile's `account_checks` alone.
pub fn five_day_rows(policy: &Value, today: NaiveDate) -> Vec<FiveDayRow> {
    five_day_rows_for(policy, today, None, &Default::default())
}

/// A row that passes: verified, or a monthly account's last value.
pub fn five_day_ok(status: &str) -> bool {
    status == "Verified" || status.starts_with("Monthly, from ")
}

/// The investment accounts downloaded once a month (`fetch.monthly`).
pub fn monthly_accounts(
    user: &UserHome,
    accounts: &[String],
) -> std::collections::BTreeSet<String> {
    let cfg = load_cfg(user)
        .ok()
        .and_then(|c| c.moneywiz)
        .unwrap_or_default();
    crate::tasks::monthly::Monthly::load().accounts(accounts, &cfg)
}

/// Rows of the five-day check. With `accounts` (the list the investment plan's
/// account table uses) there is one row per listed account: an account with no
/// dated read is open with its cause, never dropped.
pub fn five_day_rows_for(
    policy: &Value,
    today: NaiveDate,
    accounts: Option<&[String]>,
    monthly: &std::collections::BTreeSet<String>,
) -> Vec<FiveDayRow> {
    let text = |c: &Value, k: &str| c[k].as_str().unwrap_or("").to_string();
    let list: Vec<Value> = policy["account_checks"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let names: Vec<String> = match accounts {
        Some(a) => a.to_vec(),
        None => list.iter().map(|c| text(c, "account")).collect(),
    };
    names
        .into_iter()
        .map(|account| {
            let found: Vec<&Value> = list.iter().filter(|c| text(c, "account") == account).collect();
            let Some(c) = found.first() else {
                return (
                    account,
                    "—".into(),
                    "—".into(),
                    "—".into(),
                    "Refresh account".into(),
                    "no dated read in account_checks: read holdings, balance and pending orders on the broker site and record their dates".into(),
                );
            };
            let holdings = text(c, "holdings_as_of");
            let balance = text(c, "balance_as_of");
            let na = c["orders"].as_str() == Some("not-applicable");
            let orders = if na {
                "not applicable".into()
            } else {
                text(c, "orders_as_of")
            };
            // A monthly account keeps its last value until it is stale.
            let days = if monthly.contains(&account) {
                crate::tasks::monthly::STALE_DAYS
            } else {
                5
            };
            let recent = |raw: &str| within(raw, today, days);
            let mut causes = Vec::new();
            if found.len() > 1 {
                causes.push("listed more than once in account_checks".to_string());
            }
            if !recent(&holdings) {
                causes.push(format!(
                    "holdings date {} is not in the last {days} days",
                    or_dash(&holdings)
                ));
            }
            if !recent(&balance) {
                causes.push(format!(
                    "balance date {} is not in the last {days} days",
                    or_dash(&balance)
                ));
            }
            if !na && !recent(&orders) {
                causes.push(format!(
                    "pending orders date {} is not in the last {days} days",
                    or_dash(&orders)
                ));
                causes.extend(crate::kraken_orders::hint(c));
            }
            let mut dates = vec![holdings.as_str(), balance.as_str()];
            if !na {
                dates.push(orders.as_str());
            }
            let oldest = dates.iter().filter(|d| !within(d, today, 5)).min();
            let status = match oldest {
                _ if !causes.is_empty() => "Refresh account".to_string(),
                Some(d) => format!("Monthly, from {d}"),
                None => "Verified".to_string(),
            };
            let mut orders = or_dash(&orders);
            if let Some(words) = c["open_orders"].as_u64().and_then(crate::kraken_orders::said) {
                orders = format!("{orders} ({words})");
            }
            (
                account,
                or_dash(&holdings),
                or_dash(&balance),
                orders,
                status,
                causes.join("; "),
            )
        })
        .collect()
}

/// The accounts the investment plan's account table lists, or why the list
/// cannot be built. Dates the agent typed in `account_checks` never stand in
/// for a list that was not read.
pub fn evidence_accounts(user: &UserHome, policy: &Value) -> Result<Vec<String>, String> {
    let cfg = load_cfg(user)?;
    crate::strategy::investment_review::evidence_account_list(
        policy,
        &cfg,
        &user.home.join("inbox"),
    )
    .ok_or_else(|| "the investment account list could not be built".to_string())
}

fn or_dash(s: &str) -> String {
    if s.is_empty() { "—".into() } else { s.into() }
}

fn five_day_check(user: &UserHome, policy: &Value, today: NaiveDate) -> Check {
    let (id, group, label) = (
        "five-day",
        "Investments",
        "Investment accounts verified in the five-day check",
    );
    let accounts = match evidence_accounts(user, policy) {
        Ok(a) => a,
        Err(e) => {
            return Check::unknown(
                id,
                group,
                label,
                "all accounts",
                format!("the list of investment accounts was not read: {e}"),
            );
        }
    };
    let mut joined = policy.clone();
    crate::kraken_orders::join(user, &mut joined);
    let monthly = monthly_accounts(user, &accounts);
    let rows = five_day_rows_for(&joined, today, Some(&accounts), &monthly);
    if rows.is_empty() {
        return Check::unknown(
            id,
            group,
            label,
            "all accounts",
            "no investment account and no account_checks in the private investment strategy",
        );
    }
    let bad: Vec<_> = rows.iter().filter(|r| !five_day_ok(&r.4)).collect();
    let mut value = format!("{} of {} verified", rows.len() - bad.len(), rows.len());
    // A monthly value names its date: it was not checked this week.
    for r in rows.iter().filter(|r| r.4.starts_with("Monthly, from ")) {
        value += &format!("; {}: {}", r.0, r.4.replacen('M', "m", 1));
    }
    // An open order is shown even on a verified account.
    for r in rows.iter().filter(|r| r.3.contains(" open order")) {
        value += &format!("; {}: orders {}", r.0, r.3);
    }
    if bad.is_empty() {
        return Check::new(id, group, label, State::Pass)
            .value(value, "all accounts")
            .on(today);
    }
    let why = bad
        .iter()
        .map(|r| format!("{}: {}", r.0, r.5))
        .collect::<Vec<_>>()
        .join(" | ");
    Check::new(id, group, label, State::Open)
        .value(value, "all accounts")
        .on(today)
        .why(why)
        .next("Read each failing account's holdings, balance and orders on the broker site today, then record the dates.", "agent")
}

/// The data check items that are information, not a decision.
const INFORMATION: [&str; 10] = [
    "rows dropped as duplicates of another file",
    "future-dated rows skipped",
    "rows before the window",
    "rows matched as own-account transfers",
    "split-transaction candidates",
    "accounts with a guessed class",
    "rows passed through an other account",
    crate::summarize::HELD_PASS_CHECK,
    crate::summarize::HELD_NOFILE_CHECK,
    "own-account transfers that lost a fee or exchange spread",
];

/// Whether a data check line only informs. Only a line that asks for a
/// decision counts as an open item. Names are matched by their start, as the
/// currency and the explanation inside a name vary.
pub fn is_information(name: &str) -> bool {
    name.starts_with("rows left uncategorized")
        || name.starts_with("rows converted to ")
        || INFORMATION.iter().any(|i| name.starts_with(i))
}

/// The checks whose detail names each open item, so the status can too.
fn names_items(name: &str) -> bool {
    name.starts_with("own-account transfer pairs that do not net")
        || name.starts_with("possible duplicate groups inside one file")
        || name.starts_with("salary rows outside cash accounts")
        || name.starts_with("statistics.accepted entries")
}

/// What `data/summary.json` holds for the statistics check: its lines
/// (name, count, detail) and the open transfer pairs, one entry each.
struct SummaryRead {
    checks: Vec<(String, i64, String)>,
    pairs: Vec<Value>,
}

/// Leave and Undo change the config without rewriting the import. Use the
/// importer's matching rule on each pair, including previously closed pairs.
fn open_pairs(user: &UserHome, imported: &[Value]) -> Result<Vec<Value>, String> {
    #[derive(serde::Deserialize)]
    struct Facts {
        key: (String, String),
        gap_cents: i64,
        rows: usize,
        months: Vec<String>,
    }
    let cfg = load_cfg(user).map_err(|_| "Cannot read transfer decisions in cashcast.toml.")?;
    let accepted = cfg.statistics.accepted;
    let mut open = Vec::new();
    for pair in imported {
        let facts: Facts = serde::Deserialize::deserialize(pair)
            .map_err(|_| "Cannot read the imported transfer pairs. Run bin/cashcast import.")?;
        let key = format!("{} / {}", facts.key.0, facts.key.1);
        let settled = accepted
            .get(&key)
            .and_then(|value| crate::summarize::parse_accepted(&key, value).ok())
            .is_some_and(|a| a.holds(Some(facts.gap_cents), facts.rows, &facts.months));
        if !settled {
            open.push(pair.clone());
        }
    }
    Ok(open)
}

fn summary_checks(user: &UserHome) -> Result<SummaryRead, String> {
    let text = std::fs::read_to_string(user.data().join("summary.json"))
        .map_err(|_| "no data/summary.json yet: run bin/cashcast import".to_string())?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    let mut checks: Vec<_> = v["checks"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|c| {
                    let name = c["name"].as_str()?.to_string();
                    let detail = c["detail"].as_str().unwrap_or("");
                    let detail = if names_items(&name) { detail } else { "" };
                    Some((name, c["count"].as_i64()?, detail.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    // Older summaries only have a check count and detail. Keep those intact.
    let mut pairs = Vec::new();
    if let Some(imported) = v["transfer_pairs"].as_array().filter(|a| !a.is_empty()) {
        pairs = open_pairs(user, imported)?;
        for (name, count, _) in &mut checks {
            if name.starts_with(PAIRS_CHECK) {
                *count = pairs.len() as i64;
            }
        }
    }
    Ok(SummaryRead { checks, pairs })
}

fn category_check(user: &UserHome, today: NaiveDate, _token: Option<&str>) -> Check {
    let (id, group, label) = (
        "category-decisions",
        "MoneyWiz",
        "Rows needing a category decision",
    );
    match category_decisions(user, today) {
        Err(e) => Check::unknown(
            id,
            group,
            label,
            "0",
            format!("the category check could not read MoneyWiz: {e}"),
        )
        .link("/#/fixcategories"),
        Ok(n) => {
            let c = Check::new(
                id,
                group,
                label,
                if n == 0 { State::Pass } else { State::Open },
            )
            .value(n.to_string(), "0")
            .on(today)
            .link("/#/fixcategories");
            if n == 0 {
                c
            } else {
                c.why(format!(
                    "{n} {} a category decision in the Fix categories view",
                    if n == 1 { "item needs" } else { "items need" }
                ))
                .next("Decide the categories in the Fix categories view.", "you")
            }
        }
    }
}

const PAIRS_CHECK: &str = "own-account transfer pairs that do not net to zero";
const DUPLICATES_CHECK: &str = "possible duplicate groups inside one file";

/// Percent-encodes a value for a link query.
fn url_encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The months and accounts a check detail names ("months: A, B; accounts: C").
fn detail_list(detail: &str, key: &str) -> Vec<String> {
    detail
        .split(';')
        .find_map(|part| part.trim().strip_prefix(key))
        .map(|rest| {
            rest.trim_start_matches(':')
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// One open transfer pair as an item: a short title, the months, the rows,
/// the gap, one plain sentence per reason, the question for the owner and a
/// link to that pair on the Fix categories page.
fn pair_item(p: &Value) -> Value {
    let (a, b) = (
        p["key"][0].as_str().unwrap_or(""),
        p["key"][1].as_str().unwrap_or(""),
    );
    let title = format!("{a} / {b}");
    let rows = p["rows"].as_i64().unwrap_or(0);
    let reasons: Vec<String> = p["reasons"]
        .as_array()
        .map(|r| r.iter().filter_map(|x| x.as_str().map(sentence)).collect())
        .unwrap_or_default();
    let gap = p["gap_cents"]
        .as_i64()
        .filter(|g| *g != 0)
        .map(|g| crate::money::fmt_cents(g.abs()));
    json!({
        "id": format!("pair:{title}"),
        "kind": "transfer-pair",
        "title": title,
        "name": title,
        "count": rows,
        "rows": rows,
        "months": p["months"],
        "gap": gap,
        "reasons": reasons,
        "detail": reasons.join(" "),
        "ask": "Is each left-over row one real move between these two accounts? If yes, fix the rows in MoneyWiz. If it is right as it is, leave the pair.",
        "link": format!("/#/fixcategories?group=transfers-to-check&pair={}", url_encode(&title)),
        "next": {"text": "Decide this pair in Fix categories.", "who": "you"},
    })
}

/// A reason as one sentence: first letter up, a full stop at the end.
fn sentence(s: &str) -> String {
    let s = s.trim().trim_end_matches('.');
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => format!("{}{}.", c.to_uppercase(), chars.as_str()),
        None => String::new(),
    }
}

fn duplicate_item(count: i64, detail: &str) -> Value {
    json!({
        "id": "duplicates",
        "kind": "duplicate-group",
        "title": if count == 1 { "1 possible duplicate group in one file".to_string() } else { format!("{count} possible duplicate groups in one file") },
        "name": "possible duplicate groups inside one file",
        "count": count,
        "rows": count,
        "months": detail_list(detail, "months"),
        "gap": Value::Null,
        "reasons": ["A file holds rows that look the same, so one may be a double entry."],
        "detail": detail,
        "accounts": detail_list(detail, "accounts"),
        "ask": "Is each of these rows a real second purchase? If one is a double, remove it.",
        "link": "/#/fixcategories",
        "next": {"text": "Look at the rows in the file and decide.", "who": "you"},
    })
}

/// Moves to an account held for someone else that no single deposit explains.
/// Counts only: never the account's name.
fn held_ask_item(name: &str, count: i64) -> Value {
    json!({
        "id": name,
        "kind": "check",
        "title": "Money moved to an account you hold for someone else",
        "name": name,
        "count": count,
        "rows": count,
        "months": [],
        "gap": Value::Null,
        "reasons": ["No single deposit explains the move: there is none, there are two possible ones, or the move is larger than the deposit."],
        "detail": "",
        "ask": "Did this money come from someone else and pass through to them? If yes, tell the agent which deposit it was. If it is yours, say so.",
        "link": Value::Null,
        "next": {"text": "Say whether this money came from someone else.", "who": "you"},
    })
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn data_items_check(user: &UserHome, today: NaiveDate) -> Check {
    let (id, group, label) = (
        "data-check-items",
        "Data",
        "Statistics check items needing a decision",
    );
    match summary_checks(user) {
        Err(e) => Check::unknown(id, group, label, "0", e),
        Ok(read) => {
            let mut items: Vec<Value> = Vec::new();
            let (mut pairs, mut dupes, mut other) = (0usize, 0usize, 0usize);
            for (name, count, detail) in read
                .checks
                .iter()
                .filter(|(name, c, _)| *c > 0 && !is_information(name))
            {
                if name.starts_with(PAIRS_CHECK) && !read.pairs.is_empty() {
                    pairs += read.pairs.len();
                    items.extend(read.pairs.iter().map(pair_item));
                } else if name.starts_with(DUPLICATES_CHECK) {
                    dupes += 1;
                    items.push(duplicate_item(*count, detail));
                } else if name.starts_with(crate::summarize::HELD_ASK_CHECK) {
                    other += 1;
                    items.push(held_ask_item(name, *count));
                } else {
                    other += 1;
                    items.push(json!({
                        "id": name,
                        "kind": "check",
                        "title": name,
                        "name": name,
                        "count": count,
                        "rows": count,
                        "months": [],
                        "gap": Value::Null,
                        "reasons": if detail.is_empty() { Vec::<String>::new() } else { vec![sentence(detail)] },
                        "detail": detail,
                        "ask": "Read this item with bin/cashcast status, then decide it.",
                        "link": Value::Null,
                        "next": {
                            "text": format!("Read this item in bin/cashcast status, then decide it: {name}."),
                            "who": "agent",
                        },
                    }));
                }
            }
            let n = items.len() as i64;
            let passed: i64 = read
                .checks
                .iter()
                .filter(|(name, _, _)| name.starts_with(crate::summarize::HELD_PASS_CHECK))
                .map(|(_, c, _)| *c)
                .sum();
            let nofile = read.checks.iter().any(|(name, c, _)| {
                *c > 0 && name.starts_with(crate::summarize::HELD_NOFILE_CHECK)
            });
            let mut notes = Vec::new();
            if passed > 0 {
                notes.push(format!("Passed through, not yours: {} rows.", passed));
            }
            if nofile {
                // One plain line, never the account's name or id.
                notes.push(format!(
                    "{} Add its bank file to the inbox.",
                    sentence(crate::summarize::HELD_NOFILE_CHECK)
                ));
            }
            let passed_line = notes.join(" ");
            let c = Check::new(
                id,
                group,
                label,
                if n == 0 { State::Pass } else { State::Open },
            )
            .value(n.to_string(), "0")
            .on(today);
            if n == 0 {
                return if passed_line.is_empty() {
                    c
                } else {
                    c.why(passed_line)
                };
            }
            let mut parts = Vec::new();
            if pairs > 0 {
                parts.push(plural(pairs, "transfer pair", "transfer pairs"));
            }
            if dupes > 0 {
                parts.push(plural(dupes, "duplicate group", "duplicate groups"));
            }
            if other > 0 {
                parts.push(plural(other, "other item", "other items"));
            }
            let list = match parts.as_slice() {
                [one] => one.clone(),
                [init @ .., last] => format!("{} and {last}", init.join(", ")),
                [] => String::new(),
            };
            let verb = if n == 1 { "needs" } else { "need" };
            let asks_you = items.iter().any(|i| i["next"]["who"] == "you");
            let mut c = c
                .why(
                    format!("{list} {verb} a look. {passed_line}")
                        .trim_end()
                        .to_string(),
                )
                .next(
                    if asks_you {
                        "Open each item and decide it in Fix categories."
                    } else {
                        "Read the data check list (bin/cashcast status) and decide each item."
                    },
                    if asks_you { "you" } else { "agent" },
                );
            if asks_you {
                c = c.link("/#/fixcategories");
            }
            c.items = items;
            c
        }
    }
}

/// Cards with no fresh verified balance: each card of a bank that
/// `fetch.scripts` turns on needs one from that bank's last saved run, and a
/// card a run saw and could not verify stays listed. Only profile ids and
/// fixed words are read, never an amount. None when no card is expected and no
/// run has saved one.
pub(crate) fn card_sign_check(user: &UserHome, today: NaiveDate) -> Option<Check> {
    let (id, group, label) = ("card-sign", "Downloads", "Card balances verified");
    if let Some(why) = crate::second_source::unreadable(&user.home) {
        return Some(
            Check::unknown(id, group, label, "all verified", why)
                .next("Run bin/cashcast fetch run to rebuild the file.", "agent"),
        );
    }
    let data: Value = std::fs::read_to_string(user.data().join("site-balances.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| json!({}));
    let profile_text = std::fs::read_to_string(user.profile()).unwrap_or_default();
    let profile: toml::Table = profile_text.parse().unwrap_or_default();
    let labels = crate::labels::Labels::load(&profile_text);
    let name = |id: Option<&str>| id.map_or("a card".to_string(), |i| labels.label(i));
    let day_of = |entry: &Value| {
        entry["fetched_on"]
            .as_str()
            .and_then(|d| d.parse::<NaiveDate>().ok())
    };
    let mut bad: Vec<String> = Vec::new();
    let mut named = std::collections::BTreeSet::new();
    // Cards a run read with no link to a profile: (service, why).
    let mut unlinked: Vec<(String, String)> = Vec::new();
    // Each entry is read for its own day: an older run's card stays listed.
    let mut days = std::collections::BTreeSet::new();
    // The days of the runs this check rests on: the oldest one dates it.
    let mut used = std::collections::BTreeSet::new();
    for (_, entry) in data.as_object()? {
        days.extend(day_of(entry));
        // A file saved before refused rows were kept names its cards here only.
        if entry["held"].is_null() {
            for c in entry["cards_unverified"].as_array().into_iter().flatten() {
                named.extend(c["id"].as_str().map(str::to_string));
                bad.push(format!(
                    "{}: {}",
                    name(c["id"].as_str()),
                    c["why"].as_str().unwrap_or("not verified")
                ));
            }
        }
    }
    for day in days {
        for o in crate::second_source::resolve(&user.home, day).open {
            if !o.card {
                continue;
            }
            used.insert(day);
            if o.id.is_none() {
                unlinked.push((o.service, o.why));
            } else {
                bad.push(format!("{}: {}", name(o.id.as_deref()), o.why));
                named.extend(o.id);
            }
        }
    }
    let scripts = crate::core::settings::get("fetch.scripts")
        .ok()
        .and_then(|v| crate::fetch_run::enabled(&v.py_str()).ok())
        .unwrap_or_default();
    let monthly = crate::tasks::monthly::Monthly::load();
    let mut expected = false;
    for service in &scripts {
        let day = day_of(&data[service.as_str()]);
        let limit = if monthly.has(service) {
            crate::tasks::monthly::STALE_DAYS
        } else {
            crate::forecast::net_worth::STALE_DAYS
        };
        let mut unread = Vec::new();
        for card in crate::fetch_run::cards_of(&profile, service) {
            expected = true;
            used.extend(day);
            if named.contains(&card) {
                continue;
            }
            let read = day.filter(|d| {
                crate::second_source::resolve(&user.home, *d)
                    .verified
                    .iter()
                    .any(|v| v.id == card)
            });
            // A day after today is a wrong clock or file, never a fresh read.
            let why = match read {
                Some(d) if (0..=limit).contains(&(today - d).num_days()) => continue,
                Some(d) => format!("last read on {d}"),
                None => "the last run read no balance for it".to_string(),
            };
            unread.push((card, why));
        }
        // A card with no link is one of the unread ones: list it once.
        let (mine, rest): (Vec<_>, Vec<_>) = unlinked.into_iter().partition(|u| u.0 == *service);
        unlinked = rest;
        if let ([one], [(_, why)]) = (&mut unread[..], &mine[..]) {
            one.1 = why.clone();
        } else if !unread.is_empty() && !mine.is_empty() {
            for one in &mut unread {
                one.1 = "the last run read a card that is not linked to a profile".into();
            }
        }
        unlinked.extend(mine.into_iter().skip(unread.len()));
        bad.extend(
            unread
                .iter()
                .map(|(card, why)| format!("{}: {why}", labels.label(card))),
        );
    }
    bad.extend(
        unlinked
            .iter()
            .map(|(_, why)| format!("{}: {why}", name(None))),
    );
    // Cards of a bank that is off never make the check pass by themselves.
    if !expected && bad.is_empty() {
        return None;
    }
    let on = used.first().copied().unwrap_or(today);
    Some(if bad.is_empty() {
        Check::new(id, group, label, State::Pass)
            .value("all verified", "all verified")
            .on(on)
    } else {
        Check::new(id, group, label, State::Open)
            .value(format!("{} not verified", bad.len()), "all verified")
            .on(on)
            .why(bad.join("; "))
            .next(
                "Run bin/cashcast fetch run for a card with no fresh read. Then import the downloads and sync MoneyWiz, or compare the card on its site with its download. The transfer plan leaves these cards out until then.",
                "agent",
            )
    })
}

fn consent_check(user: &UserHome, today: NaiveDate) -> Check {
    let (id, group, label) = (
        "consent-expiry",
        "Access",
        "Consent that ends within 7 days",
    );
    match crate::core::consent::active(user, today) {
        Err(e) => Check::unknown(id, group, label, "none", e.message),
        Ok(active) if active.is_empty() => Check::new(id, group, label, State::Open)
            .value("no grant is active", "none ending soon")
            .on(today)
            .next(
                "Run bin/cashcast consent grant SCOPE in Terminal for the scopes the weekly needs.",
                "you",
            ),
        Ok(active) => {
            let soon: Vec<String> = active
                .iter()
                .filter(|(_, end)| **end <= today + Duration::days(7))
                .map(|(scope, end)| format!("{scope} ends {end}"))
                .collect();
            if soon.is_empty() {
                Check::new(id, group, label, State::Pass)
                    .value("none", "none")
                    .on(today)
            } else {
                Check::new(id, group, label, State::Open)
                    .value(soon.join(", "), "none")
                    .on(today)
                    .next(
                        "Renew each scope in Terminal: bin/cashcast consent grant SCOPE.",
                        "you",
                    )
            }
        }
    }
}

fn reminders_check(user: &UserHome, today: NaiveDate) -> Check {
    let (id, group, label) = ("reminders-sync", "Tasks", "Reminders and Calendar sync");
    let state = crate::tasks::sync::read_state(user);
    let one = |name: &str| state.get(name).filter(|s| s.truthy()).cloned();
    let (Some(reminders), calendar) = (one("reminders"), one("calendar")) else {
        return Check::new(id, group, label, State::Open)
            .value("never synced", "last run ok")
            .why("Nothing goes into Reminders or Calendar until you confirm.")
            .next(
                "Confirm the week's tasks, then run bin/cashcast sync all.",
                "you",
            );
    };
    let result =
        |s: &crate::core::pyjson::Json| s.get("result").map(|r| r.py_str()) == Some("ok".into());
    let at = reminders.get("at").map(|a| a.py_str()).unwrap_or_default();
    let day = at.get(..10).unwrap_or("").to_string();
    let fresh = day
        .parse::<NaiveDate>()
        .is_ok_and(|d| d >= week_start(today));
    // A Calendar state that was never written is a value not read: not a pass.
    let calendar_missing = calendar.is_none();
    let ok = result(&reminders) && calendar.as_ref().is_some_and(result);
    let c = Check::new(
        id,
        group,
        label,
        if ok && fresh {
            State::Pass
        } else {
            State::Open
        },
    )
    .value(
        if ok {
            format!("last run ok, {day}")
        } else if calendar_missing && result(&reminders) {
            "Calendar never synced".into()
        } else {
            "last run failed".into()
        },
        "ok this week",
    )
    .on(&day);
    if ok && fresh {
        c
    } else {
        let c = if calendar_missing {
            c.why("Calendar never synced: there is no Calendar state in data/sync-state.json.")
        } else if !ok {
            c.why("the last Reminders or Calendar run did not end ok.")
        } else {
            c.why(format!(
                "the last sync was {day}, before this week started."
            ))
        };
        c.next(
            "Run bin/cashcast sync status, then bin/cashcast sync all after you confirm.",
            "you",
        )
    }
}

/// Last successful forecast and backtest days in local time, in that order.
pub(crate) fn command_days(user: &UserHome) -> [Option<NaiveDate>; 2] {
    let mut days = [None; 2];
    let Ok(text) = std::fs::read_to_string(user.logs().join("events.jsonl")) else {
        return days;
    };
    for v in text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
    {
        if v["event"] != "command" || v["result"] != "ok" {
            continue;
        }
        let index = match v["command"].as_str() {
            Some("forecast") => 0,
            Some("backtest") => 1,
            _ => continue,
        };
        let day = v["ts"]
            .as_f64()
            .and_then(|ts| chrono::DateTime::from_timestamp(ts as i64, 0))
            .map(|t| t.with_timezone(&chrono::Local).date_naive());
        days[index] = days[index].max(day);
    }
    days
}

fn run_day_check(
    id: &str,
    group: &str,
    label: &str,
    day: Option<NaiveDate>,
    today: NaiveDate,
    why: &str,
    fix: &str,
) -> Check {
    let target = "this week";
    match day {
        None => Check::unknown(id, group, label, target, why).next(fix, "agent"),
        Some(d) if d >= week_start(today) => Check::new(id, group, label, State::Pass)
            .value(format!("ran {d}"), target)
            .on(d),
        Some(d) => Check::new(id, group, label, State::Open)
            .value(
                format!("last ran {d} ({})", days_text((today - d).num_days())),
                target,
            )
            .on(d)
            .why(format!("it last ran {d}, before this week started"))
            .next(fix, "agent"),
    }
}

fn file_day(path: &std::path::Path) -> Option<NaiveDate> {
    let t = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(chrono::DateTime::<chrono::Local>::from(t).date_naive())
}

// ---------- the checks that need the running engine program ----------

/// The engine program's own output, or why it cannot run here (a test binary
/// is not the engine).
pub fn run_engine(user: &UserHome, args: &[&str], token: Option<&str>) -> Result<String, String> {
    // Only the web app, which holds its own token, may run these reads. The CLI
    // has none and borrows none (decision 0019).
    let token = token.ok_or_else(|| "owner token needed".to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let name = exe
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if !name.starts_with("cashcast-engine") {
        return Err("the engine program is not running this page".into());
    }
    // The key holds the person, the arguments (the day is one of them) and the
    // engine build, so a new build or a new day reads again.
    let build = std::fs::metadata(&exe)
        .map(|m| format!("{}@{:?}", m.len(), m.modified().ok()))
        .unwrap_or_default();
    let key = format!("{}|{}|{build}", user.home.display(), args.join("\u{1f}"));
    super::cache::get_or_run(&key, READ_KEPT_SECS, || {
        crate::profile::timed("engine subprocess (transfers)", || {
            run_program(user, args, token, exe)
        })
    })
}

/// How long a slow read stays kept (seconds). Refresh clears it.
const READ_KEPT_SECS: u64 = 120;

fn run_program(
    user: &UserHome,
    args: &[&str],
    token: &str,
    exe: std::path::PathBuf,
) -> Result<String, String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.args(args).arg("--home").arg(&user.home);
    // The web app passes its own token. No other caller gets here.
    cmd.env("CASHCAST_OWNER_UI", token);
    let o = cmd.output().map_err(|e| e.to_string())?;
    let mut out = String::from_utf8_lossy(&o.stdout).to_string();
    if !o.status.success() {
        out.push_str(&String::from_utf8_lossy(&o.stderr));
        return Err(out.trim().chars().take(200).collect());
    }
    Ok(out)
}

/// The person's `cashcast.toml`, or the defaults when there is none.
fn load_cfg(user: &UserHome) -> Result<crate::config::Config, String> {
    match std::fs::read_to_string(user.home.join("cashcast.toml")) {
        Ok(text) => crate::config::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("cannot read cashcast.toml: {e}")),
    }
}

/// An in-process read kept for a short time (see `cache`). The key holds the
/// person, the day and the engine build. A panic becomes an error text.
fn kept(
    user: &UserHome,
    tag: &str,
    today: NaiveDate,
    read: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    let build = std::env::current_exe()
        .ok()
        .and_then(|e| std::fs::metadata(e).ok())
        .map(|m| format!("{}@{:?}", m.len(), m.modified().ok()))
        .unwrap_or_default();
    // With a key that names MoneyWiz, the inbox and the config files, a read
    // stays kept for an hour: a change to any of them reads again. Without
    // one (no MoneyWiz database found), the short time to live applies.
    let (key, ttl) = match crate::web_fix::read_key(user, today) {
        Some(k) => (format!("{tag}|{k}"), crate::web_fix::KEPT_SECS),
        None => (
            format!("{tag}|{}|{today}|{build}", user.home.display()),
            READ_KEPT_SECS,
        ),
    };
    super::cache::get_or_run(&key, ttl, || {
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(read))
            .unwrap_or_else(|_| Err("the read stopped unexpectedly".to_string()))
            .map_err(|e| e.chars().take(200).collect())
    })
}

/// The Bank sync view's JSON, or why it could not be read. It calls the
/// library in process (the same code as `moneywiz sync --dry-run`), so it
/// needs no web token; it returns counts and account names, never bank text.
pub fn sync_view(user: &UserHome, today: NaiveDate, _token: Option<&str>) -> Result<Value, String> {
    let raw = kept(user, "sync-view", today, || {
        let cfg = load_cfg(user)?;
        let db = crate::moneywiz::find_db(cfg.moneywiz.as_ref())?;
        let exports = crate::shared_reads::exports(&user.home, &cfg, today)?;
        let store = crate::shared_reads::store(&user.home, &db, today)?;
        // The same plan and coverage as the coverage check below builds: shared.
        let plan = crate::shared_reads::plan(&user.home, &cfg, &store, &exports, today)?;
        let coverage = crate::shared_reads::coverage(
            &user.home,
            &cfg,
            &store,
            &crate::core::paths::root().join("connectors"),
            today,
        )?;
        let v = crate::profile::timed("sync view (links, balances)", || {
            crate::moneywiz_view::view_with(
                &store, &exports, &cfg, &user.home, &plan, &coverage, today,
            )
        })?;
        Ok(v.to_string())
    })?;
    serde_json::from_str(&raw).map_err(|_| "bad JSON from the sync view".to_string())
}

/// "Coverage since DAY" of `moneywiz coverage`, in process: (day, MoneyWiz
/// rows matched by a bank row, MoneyWiz rows, bank rows not in MoneyWiz).
pub fn coverage_totals(
    user: &UserHome,
    today: NaiveDate,
) -> Result<(NaiveDate, usize, usize, usize), String> {
    let raw = kept(user, "coverage-since", today, || {
        let cfg = load_cfg(user)?;
        let db = crate::moneywiz::find_db(cfg.moneywiz.as_ref())?;
        let store = crate::shared_reads::store(&user.home, &db, today)?;
        let c = crate::shared_reads::coverage(
            &user.home,
            &cfg,
            &store,
            &crate::core::paths::root().join("connectors"),
            today,
        )?;
        let (day, covered, rows, to_add) = crate::moneywiz_coverage::since_summary(&c)
            .ok_or("no `since` day under [moneywiz] in cashcast.toml: coverage has no start day")?;
        Ok(format!("{day} {covered} {rows} {to_add}"))
    })?;
    let mut it = raw.split_whitespace();
    let day = it.next().and_then(|d| d.parse::<NaiveDate>().ok());
    let mut n = || it.next().and_then(|x| x.parse::<usize>().ok());
    match (day, n(), n(), n()) {
        (Some(d), Some(c), Some(r), Some(a)) => Ok((d, c, r, a)),
        _ => Err("bad coverage totals".to_string()),
    }
}

fn coverage_check(user: &UserHome, today: NaiveDate) -> Check {
    let (id, group) = ("moneywiz-coverage", "MoneyWiz");
    let target = "99 % or more, and 0 bank rows missing";
    match coverage_totals(user, today) {
        Err(e) => Check::unknown(
            id,
            group,
            "MoneyWiz rows with a bank row",
            target,
            format!("moneywiz coverage: {e}"),
        ),
        Ok((day, covered, rows, to_add)) => {
            let label = format!("MoneyWiz rows with a bank row, since {day}");
            if rows == 0 {
                return Check::unknown(
                    id,
                    group,
                    &label,
                    target,
                    "MoneyWiz holds no counted row since that day",
                );
            }
            let share = crate::moneywiz_coverage::share_text(covered, rows);
            let pass = to_add == 0 && covered * 100 >= rows * 99;
            let c = Check::new(id, group, &label, if pass { State::Pass } else { State::Open })
                .value(
                    format!(
                        "{covered} of {rows} MoneyWiz rows ({share}), {to_add} bank rows not in MoneyWiz"
                    ),
                    target,
                )
                .on(today);
            if pass {
                c
            } else {
                c.why(format!(
                    "{} MoneyWiz rows have no bank row and {to_add} bank rows are not in MoneyWiz",
                    rows - covered
                ))
                .next(
                    "Download newer exports for the accounts the Bank sync view lists, then sync.",
                    "agent",
                )
            }
        }
    }
}

/// The category check, in process: the same call `moneywiz history --check` makes.
pub fn category_result(
    user: &UserHome,
    today: NaiveDate,
) -> Result<crate::moneywiz_history::CheckResult, String> {
    use crate::moneywiz_history as hist;
    let cfg = load_cfg(user)?;
    let db = crate::moneywiz::find_db(cfg.moneywiz.as_ref())?;
    let store = crate::shared_reads::store(&user.home, &db, today)?;
    let since = hist::default_since(
        &store,
        cfg.moneywiz.as_ref().and_then(|m| m.since.as_deref()),
    )
    .ok_or("MoneyWiz holds no rows to start from")?;
    let exports = crate::shared_reads::exports(&user.home, &cfg, today)?;
    let c = crate::shared_reads::coverage(
        &user.home,
        &cfg,
        &store,
        &crate::core::paths::root().join("connectors"),
        today,
    )?;
    let mut ctx = hist::context(
        &store,
        &exports,
        cfg.moneywiz.as_ref(),
        cfg.currencies.base.as_deref(),
        &c,
    )?;
    ctx.rates = crate::fx_rates::load(&ctx.home, &hist::currencies(&store, since), since, today);
    let options = hist::Options {
        since,
        today,
        by: hist::By::Year,
        large_cents: None,
    };
    Ok(crate::profile::timed("history check", || {
        hist::check(&store, &ctx, &options)
    }))
}

/// Rows that need a category decision: the number the Fix categories header
/// shows (the check's count, less the accounts and rows the owner set aside).
pub fn category_decisions(user: &UserHome, today: NaiveDate) -> Result<usize, String> {
    let raw = kept(user, "category-decisions", today, || {
        let r = category_result(user, today)?;
        let json = crate::moneywiz_history::check_json(&r, true).to_string();
        let n = crate::web_fix::rows_payload(user, &json)
            .and_then(|v| v["decisions"].as_u64())
            .map_or(r.decisions, |n| n as usize);
        Ok(n.to_string())
    })?;
    raw.parse()
        .map_err(|_| "the check printed no decision count".to_string())
}

/// Text of `moneywiz budgets --check`, or why it could not be read.
pub fn budgets_text(
    user: &UserHome,
    today: NaiveDate,
    _token: Option<&str>,
) -> Result<String, String> {
    kept(user, "budgets", today, || {
        let cfg = load_cfg(user)?;
        let db = crate::moneywiz::find_db(cfg.moneywiz.as_ref())?;
        let store = crate::shared_reads::store(&user.home, &db, today)?;
        let budgets = crate::shared_reads::budgets(&user.home, &db, today)?;
        Ok(crate::profile::timed("budgets check", || {
            crate::moneywiz_budgets::check(&store, &budgets, today)
        }))
    })
}

fn moneywiz_checks(
    user: &UserHome,
    today: NaiveDate,
    token: Option<&str>,
    view: Option<&Result<Value, String>>,
) -> Vec<Check> {
    let group = "MoneyWiz";
    let mut out = Vec::new();
    let fetched;
    let view = match view {
        Some(v) => v,
        None => {
            fetched = sync_view(user, today, token);
            &fetched
        }
    };
    let ids = [
        ("moneywiz-rows-to-add", "MoneyWiz rows still to add", "0"),
        (
            "moneywiz-accounts-off",
            "Accounts off from the bank balance",
            "0",
        ),
    ];
    match view {
        Err(e) => {
            for (id, label, target) in ids {
                out.push(Check::unknown(
                    id,
                    group,
                    label,
                    target,
                    format!("Bank sync view: {e}"),
                ));
            }
        }
        Ok(v) => {
            let accounts = v["accounts"].as_array().cloned().unwrap_or_default();
            let add: usize = accounts
                .iter()
                .map(|a| a["add"].as_array().map_or(0, Vec::len))
                .sum();
            let c = Check::new(
                ids[0].0,
                group,
                ids[0].1,
                if add == 0 { State::Pass } else { State::Open },
            )
            .value(add.to_string(), ids[0].2)
            .on(today);
            let by_account: Vec<String> = accounts
                .iter()
                .filter_map(|a| {
                    let n = a["add"].as_array().map_or(0, Vec::len);
                    (n > 0).then(|| format!("{}: {n}", a["moneywiz"].as_str().unwrap_or("?")))
                })
                .collect();
            out.push(if add == 0 {
                c
            } else {
                c.why(by_account.join(", ")).next(
                    "Run bin/cashcast moneywiz weekly (a dry run first).",
                    "agent",
                )
            });
            let off: Vec<String> = accounts
                .iter()
                .filter(|a| {
                    a["balance"]
                        .as_str()
                        .is_some_and(|b| b.contains(" vs bank "))
                })
                .map(|a| a["moneywiz"].as_str().unwrap_or("?").to_string())
                .collect();
            let c = Check::new(
                ids[1].0,
                group,
                ids[1].1,
                if off.is_empty() {
                    State::Pass
                } else {
                    State::Open
                },
            )
            .value(off.len().to_string(), ids[1].2)
            .on(today);
            out.push(if off.is_empty() {
                c
            } else {
                c.why(off.join(", ")).next(
                    "Run bin/cashcast moneywiz diagnose for each account, then fix the gap.",
                    "agent",
                )
            });
        }
    }
    out.push(coverage_check(user, today));
    let (id, label, target) = ("budgets", "Budgets that count every row", "all");
    out.push(match budgets_text(user, today, token) {
        Err(e) => Check::unknown(id, group, label, target, format!("budgets check: {e}")),
        Ok(text) => {
            let line = text.lines().find(|l| l.contains("budgets count every row"));
            let nums = line.and_then(|l| {
                let mut it = l.split_whitespace();
                let good: usize = it.next()?.parse().ok()?;
                it.next()?; // "of"
                let total: usize = it.next()?.parse().ok()?;
                Some((good, total))
            });
            match nums {
                None => Check::unknown(id, group, label, target, "the budgets check printed no total"),
                Some((good, total)) => {
                    let c = Check::new(id, group, label, if good == total { State::Pass } else { State::Open })
                        .value(format!("{good} of {total}"), target)
                        .on(today);
                    if good == total {
                        c
                    } else {
                        let named: Vec<String> = text
                            .lines()
                            .filter(|l| l.starts_with('|') && !l.contains("counts every row") && !l.starts_with("|---") && !l.starts_with("| Budget"))
                            .filter_map(|l| {
                                let cells: Vec<&str> = l.split('|').map(str::trim).collect();
                                Some(format!("{}: {}", cells.get(1)?, cells.get(cells.len().checked_sub(2)?)?))
                            })
                            .collect();
                        c.why(if named.is_empty() { format!("{} budgets leave out rows of their categories", total - good) } else { named.join("; ") })
                            .next("Open each budget in MoneyWiz and tick the categories and accounts the check names.", "you")
                    }
                }
            }
        }
    });
    out
}

/// The label, the value and the target of one download check. The rule is
/// `fetch::plan`'s: fresh when the newest row or the saved file is within
/// the limit, so the value names both days and a Pass never shows a value
/// outside its target.
pub fn download_text(n: &crate::tasks::fetch::Need, today: NaiveDate) -> (String, String, String) {
    let cadence = if n.monthly.is_some() { "monthly, " } else { "" };
    let label = format!(
        "{}: {cadence}newest row or saved file within {} days",
        n.name, n.limit
    );
    let target = format!("newest row or saved file within {} days", n.limit);
    let Some(row_days) = n.days_old else {
        return (label, "no export in the inbox".to_string(), target);
    };
    let mut value = format!("newest row {}", days_text(row_days));
    if let Some(saved) = n
        .downloaded
        .as_deref()
        .and_then(|d| d.parse::<NaiveDate>().ok())
    {
        value += &format!(", file saved {}", days_text((today - saved).num_days()));
    }
    if let Some(last) = n.monthly.as_ref().and_then(|m| m.last_good) {
        value += &format!(", last download {last}");
    }
    (label, value, target)
}

fn service_checks(user: &UserHome, today: NaiveDate) -> Vec<Check> {
    use crate::tasks::{connectors, fetch};
    let group = "Downloads";
    let setting = |k: &str, d: i64| match crate::core::settings::get(k) {
        Ok(crate::core::settings::Value::Int(n)) => n,
        _ => d,
    };
    let (limit, crypto) = (
        setting("fetch.stale_days", 35),
        setting("fetch.crypto_stale_days", 31),
    );
    let all_label = format!("A download for each service: newest row within {limit} days");
    let monthly = crate::tasks::monthly::Monthly::load();
    let needs = connectors::load_all().map_err(|e| e.0).and_then(|specs| {
        fetch::plan(&user.home, &specs, today, true, limit, crypto, &monthly.ids).map_err(|e| e.0)
    });
    let needs = match needs {
        Ok(n) => n,
        Err(e) => {
            return vec![Check::unknown(
                "downloads",
                group,
                &all_label,
                "all fresh",
                e,
            )];
        }
    };
    let balances: Value = std::fs::read_to_string(user.data().join("site-balances.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let api_balances: Value = std::fs::read_to_string(user.data().join("api-balances.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    // A service is listed when it has an export, is turned on for scripted
    // downloads (`fetch.scripts`) or has a recorded live balance. One with no
    // export in the inbox stays in the table, open.
    let turned_on = crate::core::settings::get("fetch.scripts")
        .ok()
        .and_then(|v| crate::fetch_run::enabled(&v.py_str()).ok())
        .unwrap_or_default();
    let needs: Vec<_> = needs
        .into_iter()
        .filter(|n| {
            n.newest.is_some()
                || turned_on.contains(&n.service)
                || !balances[&n.service].is_null()
                || !api_balances[&n.service].is_null()
        })
        .collect();
    if needs.is_empty() {
        return vec![Check::unknown(
            "downloads",
            group,
            &all_label,
            "all fresh",
            "no service has an export in the inbox, is turned on in fetch.scripts or has a recorded balance",
        )];
    }
    let start = week_start(today);
    let mut out = Vec::new();
    for n in needs {
        let (label, age, target) = download_text(&n, today);
        let fresh_dl = !n.stale;
        let c = Check::new(
            &format!("download-{}", n.service),
            group,
            &label,
            if fresh_dl { State::Pass } else { State::Open },
        )
        .value(age, &target)
        .on(n
            .downloaded
            .clone()
            .or(n.newest.clone())
            .unwrap_or_default());
        out.push(if fresh_dl {
            c
        } else {
            c.why(if n.newest.is_none() {
                "no export in the inbox".to_string()
            } else {
                format!("the newest row is older than {} days", n.limit)
            })
            .next(
                &format!(
                    "Download a fresh export from {} (bin/cashcast fetch run {}).",
                    n.name, n.service
                ),
                if n.route == "manual" { "you" } else { "agent" },
            )
        });
        // A live balance comes from the site read (`fetch run`) or from the
        // API store (`api balances`, `api record`): the newer day counts. Only
        // the day is read here, never an amount.
        let day_of = |v: &Value, svc: &str| {
            v[svc]["fetched_on"]
                .as_str()
                .and_then(|d| d.parse::<NaiveDate>().ok())
        };
        let (site, api) = (
            day_of(&balances, &n.service),
            day_of(&api_balances, &n.service),
        );
        let (read, via_api) = match (site, api) {
            (Some(s), Some(a)) if a > s => (Some(a), true),
            (None, Some(a)) => (Some(a), true),
            (s, _) => (s, false),
        };
        // A monthly balance is read with its download: the last one stands
        // until it is stale.
        let days = crate::tasks::monthly::STALE_DAYS;
        let (ok, target) = if monthly.has(&n.service) {
            (
                read.is_some_and(|d| (today - d).num_days() <= days),
                format!("read within {days} days (monthly)"),
            )
        } else {
            (
                read.is_some_and(|d| d >= start),
                "read this week".to_string(),
            )
        };
        let c = Check::new(
            &format!("balance-{}", n.service),
            group,
            &format!("{}: live balance", n.name),
            if ok { State::Pass } else { State::Open },
        )
        .value(
            read.map_or("not read".to_string(), |d| {
                format!("{} {d}", if via_api { "API read" } else { "read" })
            }),
            &target,
        );
        out.push(if ok {
            c.on(read.map(|d| d.to_string()).unwrap_or_default())
        } else {
            c.why(match read {
                Some(d) if monthly.has(&n.service) => {
                    format!("the balance was last read {d}, more than {days} days ago")
                }
                Some(d) => format!("the balance was last read {d}, before this week"),
                None => "no live balance has been recorded".to_string(),
            })
            .next(
                &format!("Read the {} balance on its site and record it.", n.name),
                "agent",
            )
        });
    }
    out
}

/// Starts the slow in-process reads of the status at the same time. They
/// share the exports and the coverage (`shared_reads`), and each one keeps its
/// own result (`kept`), so the checks that follow find them ready. The numbers
/// are the same as when they run one after another.
pub fn prewarm(user: &UserHome, today: NaiveDate, token: Option<&str>) {
    std::thread::scope(|s| {
        s.spawn(|| {
            let _ = sync_view(user, today, token);
        });
        s.spawn(|| {
            let _ = coverage_totals(user, today);
        });
        s.spawn(|| {
            let _ = category_decisions(user, today);
        });
        s.spawn(|| {
            let _ = budgets_text(user, today, token);
        });
    });
}

/// Every check of the weekly sync, in the order the table shows them.
pub fn collect(user: &UserHome, today: NaiveDate, token: Option<&str>) -> Vec<Check> {
    collect_with(user, today, token, None)
}

pub fn collect_with(
    user: &UserHome,
    today: NaiveDate,
    token: Option<&str>,
    view: Option<&Result<Value, String>>,
) -> Vec<Check> {
    prewarm(user, today, token);
    let mut checks = service_checks(user, today);
    checks.extend(moneywiz_checks(user, today, token, view));
    let policy = crate::core::users::load_profile(user)
        .ok()
        .and_then(|p| {
            p.get("investment_strategy")
                .and_then(|v| serde_json::to_value(v).ok())
        })
        .unwrap_or(Value::Null);
    checks.push(five_day_check(user, &policy, today));
    let [forecast, backtest] = command_days(user);
    checks.push(run_day_check(
        "forecast-run",
        "Forecast",
        "Forecast run",
        forecast,
        today,
        "no successful forecast run in the event log",
        "Run bin/cashcast forecast.",
    ));
    checks.push(run_day_check(
        "backtest-run",
        "Forecast",
        "Backtest run",
        backtest,
        today,
        "no successful backtest run in the event log",
        "Run bin/cashcast backtest.",
    ));
    let strategy = file_day(&user.out().join("investment-strategy.md"));
    checks.push(run_day_check(
        "strategy-run",
        "Investments",
        "Strategy and investment plan run",
        strategy,
        today,
        "no saved strategy in the private out folder",
        "Run bin/cashcast invest-plan.",
    ));
    checks.push(category_check(user, today, token));
    checks.push(data_items_check(user, today));
    checks.push(reminders_check(user, today));
    checks.push(consent_check(user, today));
    checks.extend(card_sign_check(user, today));
    let imported = user.data().join("summary.json").exists();
    checks
        .into_iter()
        .map(|c| name_the_step(c, imported))
        .collect()
}

/// An unread check that a retry cannot fix names the step that does.
fn name_the_step(c: Check, imported: bool) -> Check {
    if c.state != State::Unknown {
        return c;
    }
    let needs_export = [
        "downloads",
        "data-check-items",
        "forecast-run",
        "backtest-run",
        "strategy-run",
    ];
    if c.why.contains("no MoneyWiz database found") {
        c.next(
            "Connect MoneyWiz: open it once on this Mac, or set [moneywiz] db = \"PATH\" in cashcast.toml. Without MoneyWiz this check stays unread.",
            "you",
        )
    } else if !imported && needs_export.contains(&c.id.as_str()) {
        c.next(
            "Add a bank export to your inbox, then run bin/cashcast import.",
            "you",
        )
    } else if c.id == "five-day" && c.why.starts_with("no investment account") {
        c.next(
            "Add your investment accounts to profile.toml. With none, this check stays unread.",
            "you",
        )
    } else {
        c
    }
}

/// The status as JSON: the overall line and one object per check, with the
/// start-of-week value beside each where a baseline exists.
pub fn build(user: &UserHome, today: NaiveDate) -> Value {
    build_with(user, today, None, None)
}

pub fn build_with(
    user: &UserHome,
    today: NaiveDate,
    token: Option<&str>,
    view: Option<&Result<Value, String>>,
) -> Value {
    let mut checks = collect_with(user, today, token, view);
    let base = read_baseline(user, today);
    if let Some((_, values)) = &base {
        for c in &mut checks {
            c.baseline = values.get(&c.id).cloned();
        }
    }
    let o = overall(&checks);
    json!({
        "overall": {
            "finished": o.finished,
            "passed": o.passed,
            "total": o.total,
            "line": o.line,
            "style": if o.finished { "finished" } else { "warning" },
        },
        "baselineOn": base.map(|(on, _)| on),
        "checks": checks.iter().map(Check::json).collect::<Vec<_>>(),
    })
}

/// The CLI text: the line, then one row per check.
pub fn cli_text(status: &Value) -> String {
    let mut out = format!("{}\n", status["overall"]["line"].as_str().unwrap_or(""));
    for c in status["checks"].as_array().into_iter().flatten() {
        let s = |k: &str| c[k].as_str().unwrap_or("");
        let mut row = format!(
            "- [{}] {}: {} (target {})",
            s("state"),
            s("label"),
            s("value"),
            s("target")
        );
        if !s("measuredOn").is_empty() {
            row += &format!(", measured {}", s("measuredOn"));
        }
        if let Some(b) = c["baseline"].as_str() {
            row += &format!(", at week start {b}");
        }
        if !s("why").is_empty() {
            row += &format!(". Why: {}", s("why").trim_end_matches('.'));
        }
        if !s("state").eq("pass") && !c["next"]["text"].as_str().unwrap_or("").is_empty() {
            row += &format!(
                ". Next ({}): {}",
                c["next"]["who"].as_str().unwrap_or(""),
                c["next"]["text"].as_str().unwrap_or("")
            );
        }
        out += &(row + "\n");
        for i in c["items"].as_array().into_iter().flatten() {
            if i["kind"].is_null() {
                continue;
            }
            let months = i["months"]
                .as_array()
                .map(|m| {
                    m.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default();
            let reasons = i["reasons"]
                .as_array()
                .map(|m| {
                    m.iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            out += &format!(
                "    - {}: {} row(s){}{}{}\n",
                i["title"].as_str().unwrap_or(""),
                i["rows"],
                if months.is_empty() {
                    String::new()
                } else {
                    format!(" in {months}")
                },
                i["gap"]
                    .as_str()
                    .map(|g| format!(", gap {g}"))
                    .unwrap_or_default(),
                if reasons.is_empty() {
                    String::new()
                } else {
                    format!(". {reasons}")
                },
            );
        }
    }
    out
}
