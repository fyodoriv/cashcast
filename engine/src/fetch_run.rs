//! `fetch run`: download exports and read balances with the scripts in
//! `fetchers/`, so no AI model reads a bank, card or broker page
//! (docs/scripted-downloads-plan.md, decision 0018).
//!
//! The engine reads one JSON line per service, with
//! fixed words and counts. Downloads land in the inbox unopened; only the
//! named readers (`ofx.rs`, `export.rs`…) parse them later. A balance read on
//! a page is used only when it matches, to the cent, the closing balance of
//! the file the same run downloaded for that account (the cross-check);
//! everything else is refused, so a wrong number never reaches a transfer plan.
//!
//! State: `data/site-balances.json` (private, per user) holds the balances
//! that passed, one entry per service, replaced on each attempt; `transfers`
//! and `weekly` read only today's entries. A row marked `page_only` had no
//! file to compare, and a `held` row was refused: neither reaches a plan unless
//! MoneyWiz agrees later (`second_source.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use chrono::NaiveDate;

use crate::core::paths::{self, AppError, UserHome};
use crate::core::pyjson::{self, Json};
use crate::core::{events, procgroup, settings};
use crate::second_source;

/// Every service with a script, in the order a run visits them.
pub const SERVICES: [&str; 8] = [
    "cibc",
    "td",
    "scotiabank",
    "wealthsimple",
    "sunlife",
    "etrade",
    "casa",
    "paypal",
];

/// The only reasons a script may give; any other word is refused.
pub const REASONS: [&str; 11] = [
    "drift",
    "unknown-popup",
    "session",
    "wrong-file",
    "blocked",
    "timeout",
    "no-files",
    "in-downloads",
    "money-word",
    "money-page",
    "error",
];

/// The engine's own reason: the person did not click Allow in their Chrome.
const CHROME_ALLOW: &str = "chrome-allow";

/// A larger balance than this ($10 million) is not believed.
const SANE_CENTS: i64 = 1_000_000_000;

/// An unattended run may take this long.
const SERVICE_LIMIT: Duration = Duration::from_secs(20 * 60);

/// An attended run waits up to 18 minutes for the person's sign-in (`cli.ts`).
/// The work after a late sign-in needs its own time: a PayPal report builds for minutes.
const ATTENDED_LIMIT: Duration = Duration::from_secs((18 + 15) * 60);

/// The longest a run may take, or `CASHCAST_FETCH_LIMIT_SECONDS`
/// (tests only, so the stop is proven without the full wait).
fn service_limit(attended: bool) -> Duration {
    std::env::var("CASHCAST_FETCH_LIMIT_SECONDS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .map_or(
            if attended { ATTENDED_LIMIT } else { SERVICE_LIMIT },
            Duration::from_secs,
        )
}

fn err(msg: impl Into<String>) -> AppError {
    AppError::new("fetcherror", msg)
}

/// The status line a script prints, after strict checks.
#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    pub service: String,
    pub status: String,
    pub step: String,
    /// Other steps the run skipped, beside `step`.
    pub gaps: Vec<String>,
    pub reason: Option<String>,
    pub files: Vec<(String, String)>,
    pub balances: i64,
    /// Why the script's own line was refused (fixed words from `parse_line`).
    pub refused_line: Option<String>,
    /// Every step ran to the end; the run only skipped the named steps.
    pub complete: bool,
}

fn file_name_ok(service: &str, name: &str) -> bool {
    let Some(rest) = name.strip_prefix(&format!("{service}-")) else {
        return false;
    };
    let Some((stem, ext)) = rest.rsplit_once('.') else {
        return false;
    };
    if !matches!(ext, "qfx" | "csv" | "pdf" | "xlsx") || stem.len() < 12 {
        return false;
    }
    let (body, date) = stem.split_at(stem.len() - 10);
    let date_ok = NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok();
    date_ok
        && body.ends_with('-')
        && body.len() > 1
        && body
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The fixed sentences a script says for a stop the person must act on
/// (`STOP_SENTENCES` in fetchers/src/site.ts).
const STOPS: [&str; 3] = [
    "a control that names money was not clicked",
    "the tab reached a page that moves money, so this bank was stopped",
    "a file from this bank may be in your Downloads folder",
];

/// The script's line when the person did not click Allow (`owner-chrome.ts`).
const CHROME_REFUSED: &str = "cashcast-fetch: owner-chrome: Chrome did not allow the connection in time. Click Allow in Chrome, then run again.";

/// What the engine keeps from a run's stderr: fixed sentences and a day count.
#[derive(Debug, Default)]
struct Heard {
    allow_refused: bool,
    report_ends: BTreeMap<String, u32>,
}

impl Heard {
    fn note(&mut self, line: &str) {
        self.allow_refused |= line == CHROME_REFUSED;
        if let Some((id, msg)) = line
            .strip_prefix("cashcast-fetch: ")
            .and_then(|l| l.split_once(": "))
            && let Some(days) = report_days(msg)
        {
            self.report_ends.insert(id.to_string(), days);
        }
    }
}

/// N of "the report ends N days ago: newer rows are not in it".
fn report_days(msg: &str) -> Option<u32> {
    msg.strip_prefix("the report ends ")?
        .strip_suffix(" days ago: newer rows are not in it")
        .filter(|n| matches!(n.len(), 1..=3) && n.bytes().all(|b| b.is_ascii_digit()))?
        .parse()
        .ok()
}

/// What of a script's stderr line is shown to the person: only fixed messages
/// ("finish signing in"), never a stack trace, which could quote a page.
pub fn relay_line(line: &str, batch: bool, ids: &[String]) -> Option<String> {
    if !batch {
        return line
            .starts_with("cashcast-fetch: ")
            .then(|| line.to_string());
    }
    const FIXED: [&str; 7] = [
        "cashcast-fetch: owner-chrome: Click Allow in Chrome.",
        "cashcast-fetch: owner-chrome: Chrome is not accepting a connection. Turn on remote debugging in chrome://inspect/#remote-debugging, then run again.",
        CHROME_REFUSED,
        "cashcast-fetch: batch: Finish signing in directly in each new Chrome tab cashcast opened.",
        "cashcast-fetch: batch: Finish signing in directly in each Cashcast browser window.",
        "cashcast-fetch: batch: Finish signing in on each tab of the Cashcast browser window.",
        "cashcast-fetch: batch: No password manager in this window yet: install 1Password in it once (Chrome Web Store), sign in to it, then rerun.",
    ];
    if FIXED.contains(&line) {
        return Some(line.to_string());
    }
    let (id, msg) = line.strip_prefix("cashcast-fetch: ")?.split_once(": ")?;
    if !ids.iter().any(|s| s == id) {
        return None;
    }
    let phase = if msg.starts_with("finish signing in") {
        "waiting for sign-in"
    } else if msg.starts_with("starting open sign-in") {
        "opening window"
    } else if msg == "the bank asked for a sign-in after all; waiting for it" {
        "waiting for sign-in again"
    } else if msg == "signed in" {
        "signed in"
    } else if msg.starts_with("stopped at ") {
        "stopped"
    } else if STOPS.contains(&msg) {
        msg
    } else if report_days(msg).is_some() {
        // PayPal's report can end weeks back. The number of days is all that is passed on.
        msg
    } else {
        return None;
    };
    Some(format!("cashcast-fetch: {id}: {phase}"))
}

/// A sign-out after the run had signed in and read something.
fn signed_out_mid_run(reason: Option<&str>, step: &str) -> bool {
    reason == Some("session") && step != "sign in"
}

/// Stopped runs whose balances still count: read to the end, or before a sign-out.
fn keeps_balances(reason: Option<&str>, step: &str) -> bool {
    matches!(reason, Some("drift" | "no-files" | "money-word")) || signed_out_mid_run(reason, step)
}

/// Reads the one JSON line a script printed. Anything unexpected (another
/// key, a reason not in `REASONS`, page text in a step name, a file name
/// that is not the script's own pattern) is refused.
pub fn parse_line(text: &str, service: &str) -> Result<Line, String> {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let [one] = lines.as_slice() else {
        return Err(format!("expected one status line, got {}", lines.len()));
    };
    let Some(Json::Obj(items)) = pyjson::loads(one) else {
        return Err("the status line is not a JSON object".into());
    };
    let mut keys: Vec<&str> = items.iter().map(|(k, _)| k.as_str()).collect();
    keys.sort_unstable();
    let allowed = [
        "balances", "complete", "files", "gaps", "reason", "service", "status", "step",
    ];
    if keys.iter().any(|k| !allowed.contains(k)) || keys.len() < 5 {
        return Err("the status line has unexpected keys".into());
    }
    let v = Json::Obj(items.clone());
    let text_of = |k: &str| match v.get(k) {
        Some(Json::Str(s)) => Some(s.clone()),
        _ => None,
    };
    let got = text_of("service").unwrap_or_default();
    if got != service {
        return Err("the status line names another service".into());
    }
    let status = text_of("status").unwrap_or_default();
    if !matches!(status.as_str(), "ok" | "waiting" | "stopped") {
        return Err("unknown status".into());
    }
    let plain = |step: &str| {
        !step.is_empty()
            && step.len() <= 40
            && step
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == ' ' || c == '-')
    };
    let step = text_of("step").unwrap_or_default();
    if !plain(&step) {
        return Err("the step name is not a plain step name".into());
    }
    let gaps = match v.get("gaps") {
        None => Vec::new(),
        Some(Json::List(list)) if status != "ok" && list.len() <= 40 => list
            .iter()
            .map(|g| match g {
                Json::Str(g) if plain(g) => Ok(g.clone()),
                _ => Err("a skipped step name is not a plain step name".to_string()),
            })
            .collect::<Result<Vec<_>, _>>()?,
        _ => return Err("gaps is not a list of skipped steps".into()),
    };
    let reason = match v.get("reason") {
        None => None,
        Some(Json::Str(r)) if REASONS.contains(&r.as_str()) => Some(r.clone()),
        _ => return Err("unknown reason".into()),
    };
    if (status == "ok") != reason.is_none() {
        return Err("status and reason disagree".into());
    }
    let mut files = Vec::new();
    match v.get("files") {
        Some(Json::List(list)) => {
            for f in list {
                let (Some(Json::Str(name)), Some(Json::Str(kind))) = (f.get("name"), f.get("kind"))
                else {
                    return Err("a file entry is not {name, kind}".into());
                };
                if !file_name_ok(service, name) || !name.ends_with(&format!(".{kind}")) {
                    return Err("a file name is not the script's own pattern".into());
                }
                files.push((name.clone(), kind.clone()));
            }
        }
        _ => return Err("files is not a list".into()),
    }
    let complete = matches!(v.get("complete"), Some(Json::Bool(true)));
    let balances = match v.get("balances") {
        Some(Json::Int(n)) if *n >= 0 && *n < 1000 => *n,
        _ => return Err("balances is not a count".into()),
    };
    // "ok" always means a file was saved: an empty one is passed on as stopped.
    let (status, step, reason) = if status == "ok" && files.is_empty() {
        let why = Some("no-files".to_string());
        (
            "stopped".to_string(),
            "nothing to download".to_string(),
            why,
        )
    } else {
        (status, step, reason)
    };
    // A stopped run still reports the files it saved. Balances count only when the
    // run reached its end: it skipped a step ("drift") or had nothing to download.
    let gap = status == "stopped" && keeps_balances(reason.as_deref(), &step);
    if balances != 0 && status != "ok" && !gap {
        return Err("a run that did not finish reports balances".into());
    }
    Ok(Line {
        service: got,
        status,
        step,
        gaps,
        reason,
        files,
        balances,
        refused_line: None,
        complete,
    })
}

/// A balance a script read on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct SiteBalance {
    pub key: String,
    pub kind: String,
    /// Cents (satoshis for crypto). A card's value is what it owes: positive
    /// owed, negative in credit (its QFX prints it the other way round).
    pub amount: i64,
    /// False for a card whose page shows only a size, with no sign or word
    /// that tells owed from credit. The file then gives the sign.
    pub signed: bool,
}

/// Reads the balances file a script wrote. A key must be the last 4 digits
/// (bank, card) or a plain name with no run of 4 digits (investment, crypto).
pub fn read_balances(text: &str) -> Result<Vec<SiteBalance>, String> {
    let Some(Json::List(list)) = pyjson::loads(text) else {
        return Err("the balances file is not a list".into());
    };
    let mut out = Vec::new();
    for b in list {
        let (Some(Json::Str(key)), Some(Json::Str(kind)), Some(Json::Int(amount))) =
            (b.get("key"), b.get("kind"), b.get("amount"))
        else {
            return Err("a balance is not {key, kind, amount}".into());
        };
        let signed = match b.get("signed") {
            None => true,
            Some(Json::Bool(v)) if kind == "card" || *v => *v,
            Some(_) => return Err("only a card can have signed: false".into()),
        };
        let digits4 = key.len() == 4 && key.chars().all(|c| c.is_ascii_digit());
        let plain = !key.is_empty()
            && key.len() <= 20
            && key.chars().all(|c| c.is_ascii_alphabetic() || c == ' ');
        let ok = match kind.as_str() {
            "bank" | "card" => digits4,
            "investment" | "crypto" => plain,
            _ => false,
        };
        if !ok || amount.abs() > SANE_CENTS * 10 {
            return Err("a balance has an unexpected key, kind or size".into());
        }
        // Two page balances under one key cannot be told apart: refuse them all.
        if out.iter().any(|o: &SiteBalance| &o.key == key) {
            return Err("two balances share one key".into());
        }
        out.push(SiteBalance {
            key: key.clone(),
            kind: kind.clone(),
            amount: *amount,
            signed,
        });
    }
    Ok(out)
}

/// The closing balances (OFX LEDGERBAL) of `files`, by the account's last 4.
/// Last 4 digits shared by two accounts vouch for neither: the key is left out,
/// so a page balance can never match the other account's file by luck.
pub fn ledger_balances(inbox: &Path, files: &[(String, String)]) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    let mut shared = std::collections::BTreeSet::new();
    for (name, kind) in files {
        if kind != "qfx" {
            continue;
        }
        let Ok(export) = crate::ofx::load(&inbox.join(name), &Default::default()) else {
            continue;
        };
        for (label, bal) in export.balances {
            if let Some((_, tail)) = label.rsplit_once('…') {
                if tail.len() == 4 && out.insert(tail.to_string(), bal.cents).is_some() {
                    shared.insert(tail.to_string());
                }
            }
        }
    }
    for tail in shared {
        out.remove(&tail);
    }
    out
}

/// Why a balance was not used.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    /// The same run downloaded no file with this account's closing balance.
    NoFile,
    /// The page and the file disagree.
    Mismatch,
    /// Larger than any believable balance.
    Range,
    /// A card: the page and the download give the same size and opposite
    /// signs (one says owed, the other says credit).
    Sign,
    /// An unsigned card with no file: nothing says owed or credit.
    NoSign,
}

/// The cross-check: a bank or card balance from a page counts only when it
/// equals the closing balance of the file the same run downloaded for that
/// account. A card's value is what it owes, and its QFX prints owed as
/// negative (OFX), so the file must equal minus the page. The signs are
/// compared: the same size with the opposite sign is `Sign`, never a match.
/// A page with no sign (`signed` false) gives the size only; the file's sign
/// then decides, so an owed card is never guessed.
pub fn cross_check(site: &SiteBalance, ledger: &BTreeMap<String, i64>) -> Result<i64, Refusal> {
    if site.amount.abs() > SANE_CENTS {
        return Err(Refusal::Range);
    }
    let Some(file) = ledger.get(&site.key) else {
        return Err(Refusal::NoFile);
    };
    if site.kind == "card" {
        if file.abs() != site.amount.abs() {
            return Err(Refusal::Mismatch);
        }
        return match (site.signed, -*file == site.amount) {
            (false, _) => Ok(-*file),
            (true, true) => Ok(site.amount),
            (true, false) => Err(Refusal::Sign),
        };
    }
    if *file == site.amount {
        Ok(site.amount)
    } else {
        Err(Refusal::Mismatch)
    }
}

/// Services whose script reads the last digits and the balance from the account's own
/// page, and whose downloads hold no closing balance (Wealthsimple's activity CSV).
const OWN_PAGE: &[&str] = &["wealthsimple"];

/// `cross_check`, plus one case: a listed service whose site gave exactly one account of
/// this kind, and no file covers it. The page balance stands, flagged `true` (read on
/// the site, no file to compare). A file that disagrees still refuses it.
pub fn check_balance(
    service: &str,
    site: &SiteBalance,
    ledger: &BTreeMap<String, i64>,
    same_kind: usize,
) -> Result<(i64, bool), Refusal> {
    match cross_check(site, ledger) {
        Ok(cents) => Ok((cents, false)),
        Err(Refusal::NoFile) if site.kind == "card" && !site.signed => Err(Refusal::NoSign),
        Err(Refusal::NoFile) if OWN_PAGE.contains(&service) && same_kind == 1 => {
            Ok((site.amount, true))
        }
        Err(r) => Err(r),
    }
}

/// Which services `fetch.scripts` turns on: `none`, `all`, or names joined
/// by commas. Each bank is opt-in; an unknown name is an error.
pub fn enabled(setting: &str) -> Result<Vec<String>, AppError> {
    let s = setting.trim().to_lowercase();
    if s.is_empty() || s == "none" {
        return Ok(Vec::new());
    }
    if s == "all" {
        return Ok(SERVICES.iter().map(|s| s.to_string()).collect());
    }
    let mut out = Vec::new();
    for name in s.split(',').map(str::trim).filter(|n| !n.is_empty()) {
        if !SERVICES.contains(&name) {
            return Err(err(format!(
                "fetch.scripts names an unknown service '{name}'; services with a script: {}",
                SERVICES.join(", ")
            )));
        }
        out.push(name.to_string());
    }
    Ok(out)
}

/// This user's `[fetch.<service>]` table from `cashcast.toml`.
#[derive(Debug, Default, Clone)]
pub struct ServiceConfig {
    pub username: Option<String>,
    pub password: Option<String>,
    /// Account last 4 → the profile id `transfers` uses.
    pub accounts: BTreeMap<String, String>,
}

/// Reads `[fetch.<service>]`. A username or password must be a 1Password
/// reference (`op://…`): a value typed into the file is refused.
pub fn service_config(user: &UserHome, service: &str) -> Result<ServiceConfig, AppError> {
    let text = std::fs::read_to_string(user.config()).unwrap_or_default();
    let table: toml::Table = text.parse().unwrap_or_default();
    let Some(t) = table
        .get("fetch")
        .and_then(|f| f.get(service))
        .and_then(|s| s.as_table())
    else {
        return Ok(ServiceConfig::default());
    };
    let reference = |k: &str| -> Result<Option<String>, AppError> {
        match t.get(k) {
            None => Ok(None),
            Some(toml::Value::String(v)) if v.starts_with("op://") => Ok(Some(v.clone())),
            Some(_) => Err(err(format!(
                "[fetch.{service}] {k} must be a 1Password reference such as \"op://cashcast-banks/{service}/{k}\", never the value itself"
            ))),
        }
    };
    let mut accounts = BTreeMap::new();
    if let Some(a) = t.get("accounts").and_then(|a| a.as_table()) {
        for (tail, id) in a {
            if let Some(id) = id.as_str() {
                accounts.insert(tail.clone(), id.to_string());
            }
        }
    }
    Ok(ServiceConfig {
        username: reference("username")?,
        password: reference("password")?,
        accounts,
    })
}

/// What a run of one service did, for the report and the event log.
#[derive(Debug, Clone, Default)]
pub struct Outcome {
    pub service: String,
    pub status: String,
    pub step: String,
    pub gaps: Vec<String>,
    pub reason: Option<String>,
    pub files: Vec<(String, String)>,
    pub verified: usize,
    pub unmapped: usize,
    /// Balances kept because the site gave them and no file could be compared.
    pub site_only: usize,
    /// The label of each refused balance's profile account (None when not
    /// linked); never its id or its account digits, which stay off agent output.
    pub refused: Vec<(Option<String>, Refusal)>,
    /// The profile id of each card whose balance was not used ("a card" when
    /// not linked): its sign is not verified, so the plan cannot rest on it.
    pub cards_unverified: Vec<(String, &'static str)>,
    pub totals: usize,
    pub refused_line: Option<String>,
    /// Saved files whose account the import cannot tell (see `unknown_account_files`).
    pub unknown_files: usize,
    /// The script reached its end and skipped only the named steps.
    pub complete: bool,
    /// The kind of each checked balance with no profile account ("bank account", "credit card").
    pub unmapped_kinds: Vec<String>,
    /// The local file that holds the digits of the unlinked accounts (see `write_link_file`).
    pub link_file: Option<String>,
    /// Each account the script did not download: its label, or its kind when not linked.
    pub skipped: Vec<String>,
    /// PayPal: how many days before today its report ends.
    pub report_ends: Option<u32>,
}

/// True when `name` is a key, or starts the prefix of a key ending in `*`.
fn key_listed<'a>(mut keys: impl Iterator<Item = &'a String>, name: &str) -> bool {
    keys.any(|k| match k.strip_suffix('*') {
        Some(prefix) => name.starts_with(prefix),
        None => k == name,
    })
}

/// Saved CSV files that the import would put in an account it does not know: the file
/// name (the account) is in no `[accounts]` key (a key ending in `*` covers a prefix), no
/// `[moneywiz.export_aliases]` key, no `[files."name"] account`, and says nothing about its
/// class (`detect::guess_class`). Their rows would stay out of every total.
pub fn unknown_account_files(cfg: &crate::config::Config, files: &[(String, String)]) -> usize {
    files
        .iter()
        .filter(|(_, kind)| kind == "csv")
        .filter(|(name, _)| {
            let stem = name.strip_suffix(".csv").unwrap_or(name);
            let set_in_files = cfg.files.get(name).is_some_and(|f| f.account.is_some());
            let aliased = cfg
                .moneywiz
                .as_ref()
                .is_some_and(|m| key_listed(m.export_aliases.keys(), stem));
            !set_in_files
                && !aliased
                && !key_listed(cfg.accounts.keys(), stem)
                && crate::detect::guess_class(stem, None, "", "").1 == crate::detect::UNKNOWN_REASON
        })
        .count()
}

fn site_balances_path(user: &UserHome) -> PathBuf {
    user.data().join("site-balances.json")
}

/// One balance to save. Only the owner's private file holds it.
struct SavedRow {
    key: String,
    kind: String,
    cents: i64,
    /// False: only the size is known, not whether it is owed.
    signed: bool,
    profile: Option<String>,
    /// The one profile card an unlinked card can be.
    candidate: Option<String>,
    page_only: bool,
}

/// A balance the run refused: what a later check needs, and no account digits.
struct Held {
    kind: String,
    cents: i64,
    signed: bool,
    why: &'static str,
    profile: Option<String>,
    candidate: Option<String>,
}

/// Saves the checked bank and card balances of one service for `day`.
fn save_verified(
    user: &UserHome,
    service: &str,
    day: NaiveDate,
    rows: &[SavedRow],
    held: &[Held],
    cards_unverified: &[(String, &'static str)],
) -> Result<(), AppError> {
    let path = site_balances_path(user);
    let mut data = match std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| pyjson::loads(&t))
    {
        Some(Json::Obj(items)) => items,
        _ => Vec::new(),
    };
    // A refused read outlives this write until a run reads that account again.
    let mut refused_before = Vec::new();
    if let Some((_, old)) = data.iter().find(|(k, _)| k == service) {
        let had = second_source::ids_in(old);
        let read: BTreeSet<&String> = rows
            .iter()
            .filter_map(|r| second_source::id_for(&r.profile, &r.candidate, r.cents))
            .chain(
                held.iter()
                    .filter_map(|h| second_source::id_for(&h.profile, &h.candidate, h.cents)),
            )
            .collect();
        for (id, (on, why)) in second_source::refused(&user.home, day) {
            if had.contains(&id) && !read.contains(&id) {
                refused_before.push(Json::Obj(vec![
                    ("profile".into(), Json::Str(id)),
                    ("day".into(), Json::Str(on.to_string())),
                    ("why".into(), Json::Str(why)),
                ]));
            }
        }
    }
    let text = |v: &Option<String>| v.clone().map_or(Json::Null, Json::Str);
    let accounts = rows
        .iter()
        .map(|r| {
            Json::Obj(vec![
                ("key".into(), Json::Str(r.key.clone())),
                ("kind".into(), Json::Str(r.kind.clone())),
                ("cents".into(), Json::Int(r.cents)),
                ("signed".into(), Json::Bool(r.signed)),
                ("profile".into(), text(&r.profile)),
                ("candidate".into(), text(&r.candidate)),
                ("page_only".into(), Json::Bool(r.page_only)),
            ])
        })
        .collect();
    let held = held
        .iter()
        .map(|h| {
            Json::Obj(vec![
                ("kind".into(), Json::Str(h.kind.clone())),
                ("cents".into(), Json::Int(h.cents)),
                ("signed".into(), Json::Bool(h.signed)),
                ("why".into(), Json::Str(h.why.into())),
                ("profile".into(), text(&h.profile)),
                ("candidate".into(), text(&h.candidate)),
            ])
        })
        .collect();
    let mut entry = vec![
        ("fetched_on".into(), Json::Str(day.to_string())),
        ("accounts".into(), Json::List(accounts)),
        ("held".into(), Json::List(held)),
        (
            "cards_unverified".into(),
            Json::List(
                cards_unverified
                    .iter()
                    .map(|(id, why)| {
                        Json::Obj(vec![
                            ("id".into(), Json::Str(id.clone())),
                            ("why".into(), Json::Str((*why).into())),
                        ])
                    })
                    .collect(),
            ),
        ),
    ];
    if !refused_before.is_empty() {
        entry.push(("refused_before".into(), Json::List(refused_before)));
    }
    let entry = Json::Obj(entry);
    match data.iter_mut().find(|(k, _)| k == service) {
        Some(slot) => slot.1 = entry,
        None => data.push((service.to_string(), entry)),
    }
    std::fs::create_dir_all(user.data()).map_err(AppError::io)?;
    crate::write_private(&path, &pyjson::dumps(&Json::Obj(data), Some(1), false))
        .map_err(|e| AppError::new("oserror", e))
}

/// Whether a saved row had no file to compare. A file saved before the flag
/// existed has none: a row of an own-page service then counts as page-only.
pub fn page_only(service: &str, flag: Option<bool>) -> bool {
    flag.unwrap_or_else(|| OWN_PAGE.contains(&service))
}

/// Today's balances the plan may use, as `transfers` takes them:
/// `PROFILE-ID=AMOUNT`. Each was fetched on `day` and agrees with a second
/// source: its download, or MoneyWiz.
pub fn verified_for(user: &UserHome, day: NaiveDate) -> Vec<String> {
    verified_in(&user.home, day)
}

/// `verified_for` for a person's home folder.
pub fn verified_in(home: &Path, day: NaiveDate) -> Vec<String> {
    second_source::resolve(home, day)
        .verified
        .into_iter()
        .map(|v| format!("{}={}", v.id, dollars(v.cents)))
        .collect()
}

/// Today's balances still without a second source: (profile id, why).
pub fn unverified_for(home: &Path, day: NaiveDate) -> Vec<(String, String)> {
    second_source::resolve(home, day)
        .open
        .into_iter()
        .filter_map(|o| Some((o.id?, o.why)))
        .collect()
}

/// The program that runs a script: `CASHCAST_FETCHER` (tests), or Node with
/// `fetchers/src/cli.ts` from this checkout.
fn fetcher() -> Result<(PathBuf, Vec<String>), AppError> {
    if let Some(p) = std::env::var_os("CASHCAST_FETCHER").filter(|p| !p.is_empty()) {
        return Ok((PathBuf::from(p), Vec::new()));
    }
    let dir = paths::root().join("fetchers");
    if !dir.join("node_modules").join("playwright-core").exists() {
        return Err(err(
            "the download scripts are not installed: run scripts/setup.sh (it runs pnpm install in fetchers/)",
        ));
    }
    Ok((
        PathBuf::from("node"),
        vec![dir.join("src").join("cli.ts").to_string_lossy().to_string()],
    ))
}

/// Options of one `fetch run`.
#[derive(Debug, Clone, Default)]
pub struct Opts {
    pub service: Option<String>,
    pub headed: bool,
    pub monthly: bool,
}

/// The `.env` key of the 1Password service account token. The owner makes
/// that account with read-only access to one vault that holds only the bank
/// logins; the engine hands the token to the script and nothing else.
pub const OP_TOKEN: &str = "CASHCAST_FETCH_OP_TOKEN";

fn op_token(user: &UserHome) -> Option<String> {
    crate::core::http::secret(user, OP_TOKEN).ok()
}

/// `fetch.browser`: `own` (default) or `owner` (the person's running Chrome).
pub fn owner_browser() -> Result<bool, AppError> {
    match settings::get("fetch.browser")?.py_str().as_str() {
        "own" => Ok(false),
        "owner" => Ok(true),
        _ => Err(err("fetch.browser must be own or owner".to_string())),
    }
}

/// Runs one service's script and returns its checked status line.
fn launch(
    user: &UserHome,
    services: &[String],
    opts: &Opts,
    day: NaiveDate,
    cfg: &ServiceConfig,
) -> Result<(Vec<Line>, Heard), AppError> {
    // Owner's Chrome always runs as a batch: one new tab per bank, no profile.
    let owner = owner_browser()?;
    let batch = services.len() > 1 || owner;
    let service = services.join(",");
    let (program, mut args) = fetcher()?;
    let fetch_dir = user.data().join("fetch");
    std::fs::create_dir_all(&fetch_dir).map_err(AppError::io)?;
    for id in services {
        let path = fetch_dir.join(format!("{id}-balances.json"));
        if path.try_exists().map_err(AppError::io)? {
            std::fs::remove_file(path).map_err(AppError::io)?;
        }
        // A failed retry must not leave an earlier balance available for transfers.
        save_verified(user, id, day, &[], &[], &[])?;
    }
    let balances = if batch {
        fetch_dir
    } else {
        fetch_dir.join(format!("{service}-balances.json"))
    };
    args.extend([
        if batch { "batch".into() } else { "run".into() },
        service.clone(),
        "--inbox".into(),
        user.inbox().to_string_lossy().to_string(),
        "--balances".into(),
        balances.to_string_lossy().to_string(),
        "--today".into(),
        day.to_string(),
        "--shape-dir".into(),
        user.out()
            .join("fetch-shapes")
            .to_string_lossy()
            .to_string(),
        // Bank files wait here until the run ends; finished ones go to the inbox.
        "--stage".into(),
        user.home.join("downloads").to_string_lossy().to_string(),
    ]);
    // The owner's own Chrome has its own profile: pass none.
    if !owner {
        // One Chrome profile per user, outside the repo and iCloud. An attended
        // run (a batch or one site) is one window with a tab per service, in
        // the profile `shared`, which keeps the person's password manager.
        let profile = std::env::var_os("CASHCAST_BROWSER_PROFILES")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(std::env::var("HOME").unwrap_or_default())
                    .join(".local/state/cashcast/browser")
            })
            .join(&user.name)
            .join(if opts.headed {
                "shared"
            } else {
                service.as_str()
            });
        args.extend(["--profile".into(), profile.to_string_lossy().to_string()]);
    }
    if opts.headed || owner {
        args.push("--headed".into());
    }
    if owner {
        args.push("--owner-chrome".into());
    }
    if opts.monthly {
        args.push("--monthly".into());
    }
    // Tests only: serve synthetic pages from a folder, so no request leaves the computer.
    if let Some(dir) = std::env::var_os("CASHCAST_FETCH_FIXTURES").filter(|d| !d.is_empty()) {
        args.extend([
            "--fixtures".into(),
            dir.to_string_lossy().to_string(),
            "--wait-seconds".into(),
            "5".into(),
        ]);
    }
    let mut cmd = Command::new(&program);
    cmd.args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env_remove("CASHCAST_FETCH_USERNAME_REF")
        .env_remove("CASHCAST_FETCH_PASSWORD_REF")
        .env_remove(OP_TOKEN);
    // No 1Password session, token or account from the caller's shell reaches
    // the script, and `op` may never fall back to the desktop app, which asks
    // for the whole account (decision 0018).
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("OP_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("OP_BIOMETRIC_UNLOCK_ENABLED", "false");
    if !batch && (cfg.username.is_some() || cfg.password.is_some()) {
        match op_token(user) {
            Some(token) => {
                cmd.env("OP_SERVICE_ACCOUNT_TOKEN", token);
                if let Some(u) = &cfg.username {
                    cmd.env("CASHCAST_FETCH_USERNAME_REF", u);
                }
                if let Some(p) = &cfg.password {
                    cmd.env("CASHCAST_FETCH_PASSWORD_REF", p);
                }
            }
            None => eprintln!(
                "cashcast-fetch: {service}: no {OP_TOKEN} in .env, so 1Password is not used; sign in yourself in the window (--headed)"
            ),
        }
    }
    // Its own process group, so a timeout can stop the script and its Chrome together.
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| {
        err(format!(
            "cannot start the {service} script ({}): {e}",
            program.display()
        ))
    })?;
    // Pass on only the script's own fixed messages ("finish signing in…"):
    // never a stack trace, which could quote a page.
    let stderr = child.stderr.take();
    let ids = services.to_vec();
    let heard = Arc::new(Mutex::new(Heard::default()));
    let hearing = Arc::clone(&heard);
    let relay = std::thread::spawn(move || {
        if let Some(s) = stderr {
            for line in BufReader::new(s).lines().map_while(Result::ok) {
                hearing.lock().unwrap_or_else(|e| e.into_inner()).note(&line);
                if let Some(shown) = relay_line(&line, batch, &ids) {
                    eprintln!("{shown}");
                }
            }
        }
    });
    let stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        for raw in BufReader::new(stdout).lines().map_while(Result::ok) {
            if !raw.trim().is_empty() && tx.send(raw).is_err() {
                break;
            }
        }
    });
    let mut lines = BTreeMap::new();
    // Why a bank's line was refused: the report must say so, not only "stopped".
    let mut refused: BTreeMap<String, String> = BTreeMap::new();
    let mut timeout = false;
    let mut collect = || {
        for raw in rx.try_iter() {
            let Some(line) = services.iter().find_map(|s| parse_line(&raw, s).ok()) else {
                // A bad line that names a bank drops that bank only; one that
                // names none is reported and changes no result.
                let named = pyjson::loads(&raw).and_then(|v| match v.get("service") {
                    Some(Json::Str(s)) if services.contains(s) => Some(s.clone()),
                    _ => None,
                });
                // With one bank, an unnamed line can only be that bank's.
                let owner = named
                    .clone()
                    .or_else(|| (services.len() == 1).then(|| services[0].clone()));
                if let Some(s) = owner {
                    if let Err(why) = parse_line(&raw, &s) {
                        refused.insert(s, why);
                    }
                }
                match named {
                    Some(s) => {
                        lines.insert(s, None);
                    }
                    None => {
                        eprintln!("cashcast-fetch: ignored a status line that could not be read")
                    }
                }
                continue;
            };
            if batch {
                eprintln!(
                    "cashcast-fetch: {}: {} ({} files)",
                    line.service,
                    line.status,
                    line.files.len()
                );
            }
            let key = line.service.clone();
            if lines.insert(key.clone(), Some(line)).is_some() {
                refused.insert(key.clone(), "expected one status line, got more".into());
                lines.insert(key, None);
            }
        }
    };
    let start = Instant::now();
    let limit = service_limit(opts.headed || owner);
    loop {
        collect();
        if child.try_wait().map_err(AppError::io)?.is_some() {
            break;
        }
        if start.elapsed() > limit {
            // Stop the whole group (Node and its Chrome), not only Node: a
            // child left alive would hold the pipes open. TERM first, so the
            // script can close the tabs it opened, then KILL. The reader threads
            // are not joined, so a stray holder cannot hang this run.
            // The `kill` program must not take the group: see `procgroup`.
            let group = i64::from(child.id());
            let _ = procgroup::stop_group(group, procgroup::Signal::Term);
            let asked = Instant::now();
            while asked.elapsed() < Duration::from_secs(5) && matches!(child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = procgroup::stop_group(group, procgroup::Signal::Kill);
            let _ = child.kill();
            let _ = child.wait();
            timeout = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    if !timeout {
        let _ = relay.join();
        let _ = reader.join();
    }
    collect();
    let heard = std::mem::take(&mut *heard.lock().unwrap_or_else(|e| e.into_inner()));
    let lines = services
        .iter()
        .map(|id| {
            let result = lines.remove(id).flatten().filter(|_| batch || !timeout);
            result.unwrap_or_else(|| Line {
                service: id.clone(),
                status: "stopped".into(),
                step: "start".into(),
                gaps: Vec::new(),
                reason: Some(if timeout { "timeout" } else { "error" }.into()),
                files: Vec::new(),
                balances: 0,
                refused_line: refused.remove(id),
                complete: false,
            })
        })
        .collect();
    Ok((lines, heard))
}

/// The services whose script reads card balances.
const CARD_SERVICES: [&str; 4] = ["cibc", "scotiabank", "td", "wealthsimple"];

/// The profile's cards of this service's bank: the ones its runs should read.
pub fn cards_of(profile: &toml::Table, service: &str) -> Vec<String> {
    if !CARD_SERVICES.contains(&service) {
        return Vec::new();
    }
    let none = ServiceConfig::default();
    unlinked_ids(profile, "wallet", "cards", bank_word(service), &none)
        .into_iter()
        .map(str::to_string)
        .collect()
}

/// Profile ids start with the bank's word (`td-…`), as `transfers` reads them.
fn bank_word(service: &str) -> &str {
    if service == "scotiabank" {
        "scotia"
    } else {
        service
    }
}

/// The ids of this bank's `[[table.key]]` profile entries that no digits link to.
fn unlinked_ids<'a>(
    profile: &'a toml::Table,
    table: &str,
    key: &str,
    word: &str,
    cfg: &ServiceConfig,
) -> Vec<&'a str> {
    profile
        .get(table)
        .and_then(|t| t.get(key))
        .and_then(|l| l.as_array())
        .into_iter()
        .flatten()
        .filter_map(|e| e.get("id").and_then(|id| id.as_str()))
        .filter(|id| id.split('-').next() == Some(word))
        .filter(|id| !cfg.accounts.values().any(|linked| linked == id))
        .collect()
}

/// When the page shows exactly one card with no link, and the profile holds
/// exactly one of that bank's cards with none: that card's id. Only a second
/// source that agrees on the amount can use it.
fn unlinked_card(
    user: &UserHome,
    service: &str,
    site: &[SiteBalance],
    cfg: &ServiceConfig,
) -> Option<String> {
    let cards = site
        .iter()
        .filter(|b| b.kind == "card" && !cfg.accounts.contains_key(&b.key))
        .count();
    let profile: toml::Table = std::fs::read_to_string(user.profile())
        .unwrap_or_default()
        .parse()
        .unwrap_or_default();
    let ids = unlinked_ids(&profile, "wallet", "cards", bank_word(service), cfg);
    match ids[..] {
        [id] if cards == 1 => Some(id.to_string()),
        _ => None,
    }
}

/// One card can have several numbers, all linked to one profile id. When the
/// page's number is in no file, the only other one that is stands in for it.
/// A disagreement is kept, so no later source can override it. None: nothing
/// in the files speaks (no other number, or several that all agree).
fn other_number(
    site: &SiteBalance,
    cfg: &ServiceConfig,
    ledger: &BTreeMap<String, i64>,
) -> Option<Result<i64, Refusal>> {
    let id = cfg.accounts.get(&site.key)?;
    let checked: Vec<Result<i64, Refusal>> = cfg
        .accounts
        .iter()
        .filter(|(key, linked)| *linked == id && **key != site.key && ledger.contains_key(*key))
        .map(|(key, _)| {
            let same = SiteBalance {
                key: key.clone(),
                ..site.clone()
            };
            cross_check(&same, ledger)
        })
        .collect();
    match checked.as_slice() {
        [] => None,
        [one] => Some(one.clone()),
        several => several.iter().find(|r| r.is_err()).cloned(),
    }
}

/// A refusal as the saved file names it.
fn code(r: &Refusal) -> &'static str {
    match r {
        Refusal::NoFile => "no-file",
        Refusal::NoSign => "no-sign",
        Refusal::Mismatch => "mismatch",
        Refusal::Range => "range",
        Refusal::Sign => "sign",
    }
}

/// The one place the last 4 digits of an unlinked account are written: an owner-only
/// file in `out/`, which agents may not read and no run publishes or logs. The
/// report names the file, never the digits. When one unlinked account and one
/// profile account of that kind and service are left, it names that id; else the
/// person picks. Returns the file's path when there is something to link; an
/// older file is removed when there is not.
fn write_link_file(
    user: &UserHome,
    service: &str,
    unlinked: &[(String, String)],
    cfg: &ServiceConfig,
) -> Result<Option<String>, AppError> {
    let dir = user.out();
    let path = dir.join(format!("link-accounts-{service}.md"));
    if unlinked.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(None);
    }
    let profile: toml::Table = std::fs::read_to_string(user.profile())
        .unwrap_or_default()
        .parse()
        .unwrap_or_default();
    let word = bank_word(service);
    // A second copy of a table stops the whole config from loading, so the
    // heading is in the block only when the config has no such table yet.
    let has_table = std::fs::read_to_string(user.config())
        .unwrap_or_default()
        .parse::<toml::Table>()
        .is_ok_and(|t| {
            t.get("fetch")
                .and_then(|f| f.get(service))
                .is_some_and(|s| s.get("accounts").is_some())
        });
    let heading = format!("[fetch.{service}.accounts]");
    let mut text = format!("# Accounts to link: {service}\n\n");
    if has_table {
        text.push_str(&format!(
            "In cashcast.toml, add these lines under the existing heading {heading}:\n\n```toml\n"
        ));
    } else {
        text.push_str(&format!(
            "cashcast.toml has no {heading} yet. Add this heading and the lines at its end:\n\n```toml\n{heading}\n"
        ));
    }
    let mut notes = String::new();
    for (kind, table, key, name) in [
        ("bank", "banking", "accounts", "bank account"),
        ("card", "wallet", "cards", "credit card"),
    ] {
        let tails: Vec<&str> = unlinked
            .iter()
            .filter(|(_, k)| k == kind)
            .map(|(tail, _)| tail.as_str())
            .collect();
        if tails.is_empty() {
            continue;
        }
        let left = unlinked_ids(&profile, table, key, word, cfg);
        match (tails.as_slice(), left.as_slice()) {
            ([tail], [id]) => text.push_str(&format!("\"{tail}\" = \"{id}\"\n")),
            _ => {
                for tail in &tails {
                    text.push_str(&format!("\"{tail}\" = \"PROFILE-ID\"\n"));
                }
                let ids = if left.is_empty() {
                    "none: add the account to profile.toml first".to_string()
                } else {
                    left.join(", ")
                };
                notes.push_str(&format!(
                    "\n{name} ids in profile.toml that are not linked yet: {ids}. Pick the right one for each PROFILE-ID.\n"
                ));
            }
        }
    }
    text.push_str("```\n");
    text.push_str(&notes);
    std::fs::create_dir_all(&dir).map_err(AppError::io)?;
    crate::write_private(&path, &text).map_err(|e| AppError::new("oserror", e))?;
    Ok(Some(paths::rel(&path)))
}

/// The keys of the accounts a script marked `"skipped": true` in its balances file.
fn skipped_keys(text: &str) -> Vec<String> {
    let Some(Json::List(list)) = pyjson::loads(text) else {
        return Vec::new();
    };
    list.iter()
        .filter(|b| matches!(b.get("skipped"), Some(Json::Bool(true))))
        .filter_map(|b| b.get("key").map(Json::py_str))
        .collect()
}

/// Uses one finished run: cross-checks bank and card balances against the
/// downloaded files, saves those that pass, and records investment and crypto
/// totals with `api record`'s store.
fn settle(
    user: &UserHome,
    line: &Line,
    day: NaiveDate,
    cfg: &ServiceConfig,
) -> Result<Outcome, AppError> {
    let mut out = Outcome {
        service: line.service.clone(),
        status: line.status.clone(),
        step: line.step.clone(),
        gaps: line.gaps.clone(),
        reason: line.reason.clone(),
        files: line.files.clone(),
        refused_line: line.refused_line.clone(),
        complete: line.complete,
        ..Outcome::default()
    };
    let user_config = std::fs::read_to_string(user.config())
        .ok()
        .and_then(|text| crate::config::parse(&text).ok())
        .unwrap_or_default();
    out.unknown_files = unknown_account_files(&user_config, &line.files);
    let path = user
        .data()
        .join("fetch")
        .join(format!("{}-balances.json", line.service));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| "[]".into());
    let _ = std::fs::remove_file(&path);
    let gap = line.status == "stopped" && keeps_balances(line.reason.as_deref(), &line.step);
    if line.status != "ok" && !(gap && line.balances > 0) {
        return Ok(out);
    }
    let site = match read_balances(&text) {
        Ok(site) if site.len() as i64 == line.balances => site,
        _ => {
            out.status = "stopped".into();
            out.step = "check balances".into();
            out.reason = Some("error".into());
            return Ok(out);
        }
    };
    let skipped = skipped_keys(&text);
    let ledger = ledger_balances(&user.inbox(), &line.files);
    let labels = crate::labels::Labels::load(
        &std::fs::read_to_string(user.profile()).unwrap_or_default(),
    );
    let mut keep = Vec::new();
    let mut money = Vec::new();
    let mut crypto = Vec::new();
    let mut unlinked = Vec::new();
    let mut held = Vec::new();
    let card_candidate = unlinked_card(user, &line.service, &site, cfg);
    for b in &site {
        let candidate = card_candidate
            .clone()
            .filter(|_| b.kind == "card" && !cfg.accounts.contains_key(&b.key));
        if matches!(b.kind.as_str(), "bank" | "card") && !cfg.accounts.contains_key(&b.key) {
            unlinked.push((b.key.clone(), b.kind.clone()));
        }
        if skipped.contains(&b.key) {
            out.skipped.push(match cfg.accounts.get(&b.key) {
                Some(id) => format!("account {}", labels.label(id)),
                None if b.kind == "card" => "a credit card, not linked to a profile".into(),
                None => "a bank account, not linked to a profile".into(),
            });
        }
        match b.kind.as_str() {
            "bank" | "card" => match match check_balance(
                &line.service,
                b,
                &ledger,
                site.iter().filter(|o| o.kind == b.kind).count(),
            ) {
                r @ (Err(Refusal::NoFile | Refusal::NoSign) | Ok((_, true))) => {
                    other_number(b, cfg, &ledger).map_or(r, |c| c.map(|c| (c, false)))
                }
                r => r,
            } {
                Ok((cents, page_only)) => {
                    if page_only {
                        out.site_only += 1;
                    } else {
                        out.verified += 1;
                    }
                    let profile = cfg.accounts.get(&b.key).cloned();
                    if profile.is_none() {
                        out.unmapped += 1;
                        out.unmapped_kinds.push(
                            if b.kind == "card" {
                                "credit card"
                            } else {
                                "bank account"
                            }
                            .into(),
                        );
                    }
                    keep.push(SavedRow {
                        key: b.key.clone(),
                        kind: b.kind.clone(),
                        cents,
                        signed: b.signed || !page_only,
                        profile,
                        candidate,
                        page_only,
                    });
                }
                Err(r) => {
                    let profile = cfg.accounts.get(&b.key).cloned();
                    if b.kind == "card" {
                        out.cards_unverified.push((
                            profile.clone().unwrap_or_else(|| "a card".into()),
                            why(&r),
                        ));
                    }
                    held.push(Held {
                        kind: b.kind.clone(),
                        cents: b.amount,
                        signed: b.signed,
                        why: code(&r),
                        profile: profile.clone(),
                        candidate,
                    });
                    out.refused
                        .push((profile.as_deref().map(|id| labels.label(id)), r));
                }
            },
            "crypto" => crypto.push(format!(
                "{}={}.{:08}",
                b.key,
                b.amount / 100_000_000,
                b.amount % 100_000_000
            )),
            _ => money.push(format!("{}={}", b.key, dollars(b.amount))),
        }
    }
    save_verified(
        user,
        &line.service,
        day,
        &keep,
        &held,
        &out.cards_unverified,
    )?;
    // The file is extra: a write error must not stop the run.
    match write_link_file(user, &line.service, &unlinked, cfg) {
        Ok(file) => out.link_file = file,
        Err(_) => eprintln!(
            "cashcast-fetch: {}: could not save the accounts to link",
            line.service
        ),
    }
    if !money.is_empty() {
        out.totals += crate::tasks::balances::record(user, &line.service, &money.join(","), "CAD")?;
    }
    if !crypto.is_empty() {
        out.totals +=
            crate::tasks::balances::record(user, &line.service, &crypto.join(","), "BTC")?;
    }
    Ok(out)
}

/// `-12.05` from -1205: the form `--balance` and `api record` read.
pub fn dollars(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", cents.abs() / 100, cents.abs() % 100)
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

/// What to do about a service that did not finish, in plain words.
pub fn advice(o: &Outcome) -> String {
    if let Some(why) = &o.refused_line {
        return format!(
            "the script's result was refused: {why}. Files it saved are still in the inbox. Fix the script or the engine, then run again"
        );
    }
    if o.gaps.is_empty() {
        return advice_for_step(o);
    }
    let others: Vec<String> = o.gaps.iter().map(|g| format!("\"{g}\"")).collect();
    format!("{}. Also skipped: {}", advice_for_step(o), others.join(", "))
}

fn advice_for_step(o: &Outcome) -> String {
    let svc = &o.service;
    match o.reason.as_deref() {
        Some("session") if signed_out_mid_run(o.reason.as_deref(), &o.step) => format!(
            "the bank signed out during the run at step \"{}\": {} kept{}. Run `bin/cashcast fetch run {svc} --headed` for the rest",
            o.step,
            plural(o.files.len(), "file"),
            if o.verified + o.totals > 0 {
                ", checked balances kept"
            } else if o.site_only > 0 {
                ", balances read on the page kept, not checked"
            } else {
                ""
            }
        ),
        Some("session") => format!(
            "sign-in needed. Run `bin/cashcast fetch run {svc} --headed` and finish signing in (passkey or code) in the window that opens"
        ),
        Some("drift") => format!(
            "the site changed at step \"{}\". A masked outline of the page (no values) is saved; `bin/cashcast fetch shape {svc}` prints it for fixing the script",
            o.step
        ),
        Some("unknown-popup") => format!(
            "a pop-up the script does not know covered the page at step \"{}\". Close it by hand with `--headed`, or add it to fetchers/src/sites/{svc}.ts",
            o.step
        ),
        Some("wrong-file") => format!(
            "the site sent a file that is not a real export at step \"{}\" (often an error page). Nothing was saved",
            o.step
        ),
        Some("blocked") => format!(
            "the browser or 1Password stopped at step \"{}\". Open 1Password, then run `bin/cashcast fetch run {svc} --headed`",
            o.step
        ),
        Some("timeout") => "the run took too long and was stopped".into(),
        Some("in-downloads") => format!(
            "a file from {svc} may be in your Downloads folder: Chrome saved it itself. Check there, delete it, then export this bank by hand"
        ),
        Some("money-word") => format!(
            "a control that names money was not clicked at step \"{}\" (an account nickname can do this). Export that account from {svc} by hand, or rename it at the bank",
            o.step
        ),
        Some("money-page") => format!(
            "the tab reached a page that moves money, so {svc} was stopped and nothing was clicked there. Export this bank by hand"
        ),
        Some("no-files") => format!(
            "nothing new to download: no file was saved. Check {svc} later, or run again with `--headed` to watch"
        ),
        _ => format!("the script stopped at step \"{}\"", o.step),
    }
}

/// A refusal in plain words (fixed text, no amount).
fn why(r: &Refusal) -> &'static str {
    match r {
        Refusal::NoFile => "no download from this run holds its closing balance",
        Refusal::Mismatch => "the page and the download disagree",
        Refusal::Range => "the number is not believable",
        Refusal::NoSign => "the page does not say owed or credit, and no file says it",
        Refusal::Sign => {
            "the page and the download give opposite signs: one says owed, the other credit"
        }
    }
}

/// Balances that were not used, and checked ones with no profile account.
fn push_balance_notes(s: &mut String, o: &Outcome) {
    for (profile, r) in &o.refused {
        let why = why(r);
        let name = match profile {
            Some(label) => format!("account {label}"),
            None => "an account not linked to a profile".to_string(),
        };
        let next = match r {
            Refusal::NoFile | Refusal::NoSign => {
                "The plan uses it only if MoneyWiz agrees after the sync; else type it"
            }
            _ => "The transfer plan needs it typed",
        };
        s.push_str(&format!(
            "  - {name}: not used ({why}). {next}: `--balance ID=AMOUNT`.\n"
        ));
    }
    if o.site_only > 0 {
        s.push_str(&format!(
            "  - {}: read on the site, no file to compare. The plan uses it only when MoneyWiz agrees after the sync; else type it: `--balance ID=AMOUNT`.\n",
            plural(o.site_only, "bank or card balance")
        ));
    }
    for name in &o.skipped {
        s.push_str(&format!(
            "  - {name}: not downloaded. Export its activity on the {} site and put the file in the inbox.\n",
            o.service
        ));
    }
    if o.unmapped > 0 {
        s.push_str(&format!(
            "  - {} not linked to a profile account ({}): add `[fetch.{}.accounts]` \"LAST4\" = \"profile-id\" in cashcast.toml.\n",
            plural(o.unmapped, "checked balance"),
            o.unmapped_kinds.join(", "),
            o.service
        ));
    }
    if let Some(file) = &o.link_file {
        s.push_str(&format!(
            "  - Which digits, and the line to add: open {file} yourself (the digits are only there).\n"
        ));
    }
}

/// The report: counts and fixed words only, never an amount.
pub fn render(outcomes: &[Outcome]) -> String {
    let mut s = String::from("# Scripted downloads\n\n");
    if outcomes.is_empty() {
        s.push_str(
            "No service is turned on. Each bank is opt-in: `bin/cashcast config set fetch.scripts all` (or a list such as `cibc,td`).\n",
        );
        return s;
    }
    let history_only =
        |o: &Outcome| o.verified == 0 && o.refused.is_empty() && o.totals == 0 && o.site_only == 0;
    // One Allow prompt covers every service: say it once.
    let not_allowed: Vec<&str> = outcomes
        .iter()
        .filter(|o| o.reason.as_deref() == Some(CHROME_ALLOW))
        .map(|o| o.service.as_str())
        .collect();
    if !not_allowed.is_empty() {
        s.push_str(&format!(
            "- {}: stopped — Chrome did not allow the connection. Click Allow in Chrome when it asks, then run `bin/cashcast fetch run {} --headed` again.\n",
            not_allowed.join(", "),
            not_allowed.join(",")
        ));
    }
    for o in outcomes {
        if o.reason.as_deref() == Some(CHROME_ALLOW) {
            continue;
        }
        if o.status == "ok" && o.unknown_files > 0 {
            s.push_str(&format!(
                "- {}: saved, but the account is not known for {} ({} in the inbox). Their rows stay out of every total. Name each file's account under `[accounts]` in cashcast.toml (a key may end in `*`), or fix the script's file names.\n",
                o.service,
                plural(o.unknown_files, "file"),
                plural(o.files.len(), "file"),
            ));
        } else if o.status == "ok" {
            let mut kinds: Vec<&str> = o.files.iter().map(|(_, k)| k.as_str()).collect();
            kinds.sort_unstable();
            kinds.dedup();
            s.push_str(&format!(
                "- {}: done. {} ({}) in the inbox",
                o.service,
                plural(o.files.len(), "file"),
                if kinds.is_empty() {
                    "none".into()
                } else {
                    kinds.join(", ")
                }
            ));
            if o.verified + o.refused.len() > 0 {
                s.push_str(&format!(
                    "; {} of {} bank and card balances match the download",
                    o.verified,
                    o.verified + o.refused.len()
                ));
            }
            if o.totals > 0 {
                s.push_str(&format!(
                    "; {} recorded",
                    plural(o.totals, "investment total")
                ));
            }
            if let Some(days) = o.report_ends {
                s.push_str(&format!(
                    "; the report ends {days} days ago: newer rows are not in it"
                ));
            }
            s.push_str(".\n");
            if history_only(o) {
                s.push_str("  - No live balance from this script. Verify it separately.\n");
            }
            push_balance_notes(&mut s, o);
        } else {
            let word = if o.complete && o.status == "stopped" && !o.files.is_empty() {
                "ok with gaps"
            } else {
                &o.status
            };
            s.push_str(&format!("- {}: {word} — {}.", o.service, advice(o)));
            if !o.files.is_empty() {
                s.push_str(&format!(" {} in the inbox.", plural(o.files.len(), "file")));
            }
            if o.verified + o.refused.len() > 0 {
                s.push_str(&format!(
                    " {} of {} bank and card balances match the download.",
                    o.verified,
                    o.verified + o.refused.len()
                ));
            }
            if o.totals > 0 {
                s.push_str(&format!(
                    " {} recorded.",
                    plural(o.totals, "investment total")
                ));
            }
            if let Some(days) = o.report_ends {
                s.push_str(&format!(
                    " The report ends {days} days ago: newer rows are not in it."
                ));
            }
            s.push('\n');
            push_balance_notes(&mut s, o);
        }
    }
    let done = outcomes
        .iter()
        .filter(|o| o.status == "ok" && o.unknown_files == 0)
        .count();
    if done != outcomes.len()
        || outcomes
            .iter()
            .any(|o| !o.refused.is_empty() || history_only(o) || o.unmapped > 0 || o.site_only > 0)
    {
        s.push_str(&format!(
            "\n{done} of {} done. Check missing and refused balances before planning transfers.\n",
            outcomes.len()
        ));
        return s;
    }
    s.push_str(&format!(
        "\n{done} of {} done. Next: `bin/cashcast import`, then `bin/cashcast transfers` uses today's checked balances.\n",
        outcomes.len()
    ));
    s
}

/// `fetch run [SERVICE] [--headed] [--monthly]`.
pub fn run(user: &UserHome, opts: &Opts, day: NaiveDate) -> Result<(String, i32), AppError> {
    let setting = settings::get("fetch.scripts")?.py_str();
    let on = enabled(&setting)?;
    let mut requested = match &opts.service {
        Some(s) if opts.headed => s.split(',').map(|id| id.trim().to_owned()).collect(),
        Some(s) => vec![s.clone()],
        None => on.clone(),
    };
    // A run with no names leaves a monthly service that is not due.
    let mut skipped = String::new();
    if opts.service.is_none() {
        let monthly = crate::tasks::monthly::services()?;
        let specs = crate::tasks::connectors::load_all().map_err(|e| err(e.0))?;
        let later = crate::tasks::fetch::not_due(&user.home, &specs, day, &monthly)
            .map_err(|e| err(e.0))?;
        requested.retain(|s| match later.iter().find(|(id, _)| id == s) {
            Some((_, next)) => {
                skipped += &format!(
                    "- {s}: skipped, monthly: next due {next}. `bin/cashcast fetch run {s}` downloads it now.\n"
                );
                false
            }
            None => true,
        });
    }
    let mut todo = Vec::new();
    let mut configs = BTreeMap::new();
    for s in requested {
        if !SERVICES.contains(&s.as_str()) {
            return Err(err(format!(
                "no download script for '{s}'; services with a script: {}",
                SERVICES.join(", ")
            )));
        }
        if !on.contains(&s) {
            return Err(err(format!(
                "{s} is not turned on. Each bank is opt-in: `bin/cashcast config set fetch.scripts all` (or a list that includes {s})"
            )));
        }
        if !configs.contains_key(&s) {
            configs.insert(s.clone(), service_config(user, &s)?);
            todo.push(s);
        }
    }
    // One writer per user. The OS releases the directory lock even on a crash.
    let lock = std::fs::File::open(&user.home).map_err(AppError::io)?;
    lock.try_lock().map_err(|e| match e {
        std::fs::TryLockError::WouldBlock => err("another download is running for this user"),
        std::fs::TryLockError::Error(e) => AppError::io(e),
    })?;
    let mut outcomes = Vec::new();
    let size = if opts.headed { todo.len().max(1) } else { 1 };
    for group in todo.chunks(size) {
        let (lines, heard) = launch(user, group, opts, day, &configs[&group[0]])?;
        for line in lines {
            let service = &line.service;
            // The report is extra: a write error must not stop the other banks.
            if keep(user, &line).is_err() {
                eprintln!("cashcast-fetch: {service}: could not save the download report");
            }
            let mut o = settle(user, &line, day, &configs[service])?;
            // The script only says "blocked": the fixed line says which block.
            if heard.allow_refused && o.reason.as_deref() == Some("blocked") && o.step == "start" {
                o.reason = Some(CHROME_ALLOW.into());
            }
            o.report_ends = heard.report_ends.get(service).copied();
            events::log(
                user,
                "fetch_run",
                &[
                    ("service", Json::Str(service.clone())),
                    ("result", Json::Str(o.status.clone())),
                    ("reason", o.reason.clone().map_or(Json::Null, Json::Str)),
                    ("files", Json::Int(o.files.len() as i64)),
                    ("verified", Json::Int(o.verified as i64)),
                    ("refused", Json::Int(o.refused.len() as i64)),
                    ("headed", Json::Bool(opts.headed)),
                    ("monthly", Json::Bool(opts.monthly)),
                ],
            );
            outcomes.push(o);
        }
    }
    let code = if outcomes
        .iter()
        .all(|o| o.status == "ok" && o.unknown_files == 0)
    {
        0
    } else {
        4
    };
    let report = match (skipped.is_empty(), outcomes.is_empty()) {
        (true, _) => render(&outcomes),
        (false, true) => format!("# Scripted downloads\n\n{skipped}"),
        (false, false) => format!("{}\n{skipped}", render(&outcomes)),
    };
    Ok((report, code))
}

/// What `fetch downloads` keeps about a bank's last runs: counts, sizes and
/// times only, never a file name.
#[derive(Default)]
struct Kept {
    /// (files, bytes, time) of the last run that moved files to the inbox.
    saved: Option<(usize, u64, String)>,
    /// When Chrome saved one of our files by itself, until a run works again.
    by_chrome: Option<String>,
}

fn kept_path(user: &UserHome, service: &str) -> PathBuf {
    user.data()
        .join("fetch")
        .join(format!("{service}-last.txt"))
}

fn read_kept(user: &UserHome, service: &str) -> Kept {
    let mut kept = Kept::default();
    for line in std::fs::read_to_string(kept_path(user, service))
        .unwrap_or_default()
        .lines()
    {
        match line.split('\t').collect::<Vec<_>>()[..] {
            ["saved", files, bytes, at] => {
                if let (Ok(f), Ok(b)) = (files.parse(), bytes.parse()) {
                    kept.saved = Some((f, b, at.into()));
                }
            }
            ["chrome", at] => kept.by_chrome = Some(at.into()),
            _ => {}
        }
    }
    kept
}

fn stamp(at: std::time::SystemTime) -> String {
    chrono::DateTime::<chrono::Local>::from(at)
        .format("%F %H:%M")
        .to_string()
}

fn keep(user: &UserHome, line: &Line) -> Result<(), AppError> {
    let mut kept = read_kept(user, &line.service);
    let sizes: Vec<u64> = line
        .files
        .iter()
        .filter_map(|(name, _)| std::fs::metadata(user.inbox().join(name)).ok())
        .map(|m| m.len())
        .collect();
    if !sizes.is_empty() {
        let now = stamp(std::time::SystemTime::now());
        kept.saved = Some((sizes.len(), sizes.iter().sum(), now));
    }
    if line.reason.as_deref() == Some("in-downloads") {
        kept.by_chrome = Some(stamp(std::time::SystemTime::now()));
    } else if line.status == "ok" || !sizes.is_empty() {
        kept.by_chrome = None;
    }
    let mut text = String::new();
    if let Some((files, bytes, at)) = &kept.saved {
        text.push_str(&format!("saved\t{files}\t{bytes}\t{at}\n"));
    }
    if let Some(at) = &kept.by_chrome {
        text.push_str(&format!("chrome\t{at}\n"));
    }
    std::fs::write(kept_path(user, &line.service), text).map_err(AppError::io)
}

/// Files a run left in its folder under `downloads/`: (count, bytes, newest).
fn left_over(user: &UserHome, service: &str) -> (usize, u64, Option<std::time::SystemTime>) {
    let mut total = (0, 0, None);
    let runs = std::fs::read_dir(user.home.join("downloads"));
    for run in runs.into_iter().flatten().filter_map(Result::ok) {
        // `cashcast-fetch-<pid>-<service>-<random>`: only folders a run made.
        let name = run.file_name();
        let mut parts = name.to_str().unwrap_or_default().split('-');
        if (parts.next(), parts.next()) != (Some("cashcast"), Some("fetch"))
            || parts.next().and_then(|p| p.parse::<u32>().ok()).is_none()
            || parts.next() != Some(service)
        {
            continue;
        }
        for file in std::fs::read_dir(run.path())
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
        {
            let Ok(meta) = file.metadata() else { continue };
            total.0 += 1;
            total.1 += meta.len();
            total.2 = total.2.max(meta.modified().ok());
        }
    }
    total
}

/// `fetch downloads`: what each bank's runs saved, left behind or lost to
/// Chrome. Reads only; prints no file name and no file content.
pub fn downloads(user: &UserHome) -> String {
    let mut out = String::new();
    for service in SERVICES {
        let kept = read_kept(user, service);
        if let Some((files, bytes, at)) = kept.saved {
            out.push_str(&format!(
                "{service}: saved to inbox: {}, {bytes} bytes, {at}\n",
                plural(files, "file")
            ));
        }
        let (files, bytes, at) = left_over(user, service);
        if files > 0 {
            out.push_str(&format!(
                "{service}: left over: {}, {bytes} bytes, {} (a run that is still going, or one that was killed; the next run removes a killed run's folder)\n",
                plural(files, "file"),
                at.map(stamp).unwrap_or_default()
            ));
        }
        if let Some(at) = kept.by_chrome {
            out.push_str(&format!(
                "{service}: saved by Chrome itself, {at}: a file is in your browser's Downloads folder; count and size are not known\n"
            ));
        }
    }
    if out.is_empty() {
        out.push_str("No scripted download has saved or left a file yet.\n");
    }
    out
}

/// `fetch shape SERVICE`: the masked page outlines of the newest day a run stopped
/// on a page, one per step.
pub fn shape(user: &UserHome, service: &str) -> Result<String, AppError> {
    if !SERVICES.contains(&service) {
        return Err(err(format!(
            "no download script for '{service}'; services with a script: {}",
            SERVICES.join(", ")
        )));
    }
    let dir = user.out().join("fetch-shapes");
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.file_name().and_then(|n| n.to_str()).is_some_and(|n| {
                        n.starts_with(&format!("{service}-")) && n.ends_with(".txt")
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    // `<service>-YYYY-MM-DD`, with or without a step after it.
    let day_of = |p: &PathBuf| -> String {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        name.chars().take(service.len() + 11).collect()
    };
    let Some(newest) = found.last().map(day_of) else {
        return Ok(format!(
            "No page outline saved for {service}: its last run did not stop on a page.\n"
        ));
    };
    let mut out = String::new();
    for path in found.iter().filter(|p| day_of(p) == newest) {
        let text = std::fs::read_to_string(path).map_err(AppError::io)?;
        out.push_str(&format!(
            "# {} (masked: letters are a, digits 9; only common control words are kept)\n\n{text}\n",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
        ));
    }
    Ok(out)
}
