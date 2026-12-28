//! Transfer plan: the balances an agent read from the bank sites in, the
//! e-Transfers that bring each bank to its keep amount out.
//!
//! Each bank keeps `keep` in chequing, plus what its own card needs to come
//! down to `target`. The hub account (`[transfers] hub`) sends what a bank is
//! short and takes back what a bank holds above that. One account sends at
//! most `daily_limit` a day, and every amount is whole dollars that are quick
//! to type (few runs of the same digit: 999, 2000, 1555). Nothing here moves
//! money: the owner sends each e-Transfer.

use std::collections::BTreeMap;

use chrono::NaiveDate;

use crate::core::pyjson::Json;
use crate::money::fmt_cents;
use crate::strategy::py::from_toml;

pub use crate::accounts::Use;

#[derive(Debug, Clone)]
pub struct Account {
    pub id: String,
    pub keep: i64,
    /// A savings account: it has no keep and is never the hub or a card's funding account.
    pub savings: bool,
    /// Yearly interest as a decimal (0.0225 is 2.25 %).
    pub rate: f64,
    /// A savings account's chequing account at the same bank.
    pub link: Option<String>,
    pub use_: Use,
    /// Cents a withdrawal costs. A savings account that charges one is not a free source.
    pub withdraw_fee: i64,
    /// Days until a withdrawal lands. Above 0 it is not an instant source.
    pub transfer_days: u32,
    /// The `knowledge/data/savings.toml` id that supplies what the profile leaves out.
    pub product: Option<String>,
    /// `status = "planned"`: not open yet. The plan never draws on it or sweeps into it.
    pub planned: bool,
    /// Which of rate, withdraw_fee and transfer_days the profile set itself.
    pub set: [bool; 3],
    /// The profile or the catalog states the wait. An unknown wait is not a quick source.
    pub wait_known: bool,
    /// Where the rate comes from when it is not the profile (catalog, promo, estimate).
    pub rate_note: String,
    /// The MoneyWiz account that holds its balance (`moneywiz = "..."`).
    pub moneywiz: Option<String>,
    /// Cents below which the bank charges a monthly fee it would otherwise waive
    /// (0: no such line). From the profile or `knowledge/data/banks.toml`.
    pub fee_line: i64,
}

#[derive(Debug, Clone)]
pub struct Card {
    pub id: String,
    pub target: i64,
    pub paid_from: String,
    /// The day the card's bill is due (`pay_by = "2027-01-12"`), when the owner gave it.
    pub pay_by: Option<NaiveDate>,
}

#[derive(Debug, Clone)]
pub struct Profile {
    pub hub: String,
    pub daily_limit: u32,
    pub min_move: u32,
    /// Percent above `keep` each bank aims for, as a safety margin (0 to 20).
    pub buffer: u32,
    /// Skip a sweep that gains less than this many dollars a year.
    pub min_sweep_gain: f64,
    /// The next pay day (`[transfers] pay_day = "2027-01-05"`), when the owner gave it.
    pub pay_day: Option<NaiveDate>,
    pub accounts: Vec<Account>,
    pub cards: Vec<Card>,
    /// Cards no account can pay (no `paid_from`, no account at their bank).
    /// The plan pays none of them, and still says when one is not read.
    pub unfunded: Vec<Card>,
    /// Config values the plan did not understand and treated the safe way.
    pub warnings: Vec<String>,
    /// The words a person reads for each id (profile name, catalog name, readable id).
    pub labels: crate::labels::Labels,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Move {
    pub day: u32,
    pub from: String,
    pub to: String,
    pub dollars: u32,
    /// Both accounts are at one bank: instant and free, no e-Transfer, no daily limit.
    pub same_bank: bool,
    /// Yearly interest this move adds, in cents (a sweep into savings; else 0).
    pub gain_cents: i64,
    /// The sender would end below its own keep: not a step for today, wait for pay.
    pub wait: bool,
}

/// Pay a card's whole balance from its bank, after the money lands.
#[derive(Debug, Clone, PartialEq)]
pub struct Payment {
    pub card: String,
    pub from: String,
    pub cents: i64,
    /// It needs money from a move that waits for pay: not a step for today.
    pub wait: bool,
    /// The card's due date, shown when the payment waits.
    pub pay_by: Option<NaiveDate>,
}

#[derive(Debug, Default)]
pub struct Plan {
    pub moves: Vec<Move>,
    pub payments: Vec<Payment>,
    /// Cents each account needs (positive) or holds above its need (negative).
    pub gaps: BTreeMap<String, i64>,
    /// Yearly interest all the sweeps add, in cents.
    pub gain_cents: i64,
    /// A move that was not planned, and why (no balance read for its sender).
    pub not_planned: Vec<String>,
    /// Balances filled from the records, each with the day it was read.
    pub dated: Vec<(String, NaiveDate)>,
    /// A record that was left out, with its plain cause.
    pub record_notes: Vec<String>,
    /// (id, why) of each balance read today that has no second source.
    pub unverified: Vec<(String, String)>,
    /// Ids whose balance today's `fetch run` read and verified.
    pub read: Vec<String>,
    /// Ids whose balance was given by hand. Both empty: no run read today.
    pub typed: Vec<String>,
}

/// A balance recorded earlier (a typed `[balances]` value or a bank file's
/// closing balance), by profile account id. The same pick the forecast makes.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub id: String,
    pub cents: i64,
    pub date: Option<NaiveDate>,
}

/// The oldest a recorded balance may be and still plan a move out of its account.
pub const MAX_RECORD_DAYS: i64 = 5;

/// The recorded balance of each profile account with a `moneywiz` name, in
/// CAD, by `accounts::balance` (decision 0020: the newest dated reading wins).
pub fn records_from(
    p: &Profile,
    typed: &Json,
    summary: Option<&Json>,
    today: NaiveDate,
) -> Vec<Record> {
    let accounts = match summary.and_then(|s| s.get("accounts")) {
        Some(Json::List(a)) => a.as_slice(),
        _ => &[],
    };
    let mut out = Vec::new();
    for a in &p.accounts {
        let Some(name) = a.moneywiz.as_deref() else {
            continue;
        };
        let account = accounts
            .iter()
            .find(|x| x.get("name").map(Json::py_str).as_deref() == Some(name));
        let cad = account.is_none_or(|x| {
            x.get("currency")
                .map(Json::py_str)
                .is_none_or(|c| c.is_empty() || c == "CAD")
        });
        if !cad {
            continue;
        }
        let Ok(Some(chosen)) = crate::accounts::balance(typed, name, account, today) else {
            continue;
        };
        let (cents, date) = match chosen {
            crate::accounts::Balance::Typed(t) => ((t.value * 100.0).round() as i64, t.date),
            crate::accounts::Balance::Bank(c) => {
                (c.round() as i64, account.and_then(crate::accounts::bank_day))
            }
        };
        out.push(Record {
            id: a.id.clone(),
            cents,
            date,
        });
    }
    out
}

/// Fills the accounts that have no balance today from `records`. A record
/// counts only when its day is known and at most `MAX_RECORD_DAYS` old. The
/// plan prints each used day. A balance already given is never replaced.
pub fn fill_from_records(
    labels: &crate::labels::Labels,
    balances: &mut BTreeMap<String, i64>,
    records: &[Record],
    today: NaiveDate,
) -> (Vec<(String, NaiveDate)>, Vec<String>) {
    let mut used = Vec::new();
    let mut notes = Vec::new();
    let missing: Vec<&Record> = records
        .iter()
        .filter(|r| !balances.contains_key(&r.id))
        .collect();
    for r in missing {
        match r.date {
            Some(d) if d <= today && (today - d).num_days() <= MAX_RECORD_DAYS => {
                balances.insert(r.id.clone(), r.cents);
                used.push((r.id.clone(), d));
            }
            Some(d) if d <= today => notes.push(format!(
                "{}: the last recorded balance is from {d}, more than {MAX_RECORD_DAYS} days old: not used",
                labels.label(&r.id)
            )),
            _ => notes.push(format!(
                "{}: the recorded balance has no usable day: not used",
                labels.label(&r.id)
            )),
        }
    }
    (used, notes)
}

const DEFAULT_DAILY_LIMIT: u32 = 3000;
const DEFAULT_MIN_MOVE: u32 = 100;
const DEFAULT_BUFFER: u32 = 5;
const MAX_BUFFER: u32 = 20;
const DEFAULT_MIN_SWEEP_GAIN: f64 = 25.0;

/// A day written as `"2027-01-12"` or as a TOML date; anything else is not known.
fn date_of(v: Option<&toml::Value>) -> Option<NaiveDate> {
    let text = match v? {
        toml::Value::String(s) => s.clone(),
        toml::Value::Datetime(d) => d.to_string(),
        _ => return None,
    };
    NaiveDate::parse_from_str(text.get(..10)?, "%Y-%m-%d").ok()
}

fn cents(v: Option<&toml::Value>) -> i64 {
    match v {
        Some(toml::Value::Integer(i)) => i * 100,
        Some(toml::Value::Float(f)) => (f * 100.0).round() as i64,
        _ => 0,
    }
}

/// Reads `[[banking.accounts]]` (`id`, `keep`), `[[wallet.cards]]` (`id`,
/// `target`, optional `paid_from`) and `[transfers]` (`hub`, `daily_limit`,
/// `min_move`) from a profile. A card without `paid_from` is paid from the
/// account whose id starts with the same word (`td-…` card → `td-…` account).
pub fn parse(text: &str) -> Result<Profile, String> {
    let v: toml::Value =
        toml::from_str(text).map_err(|e| format!("profile.toml: {}", e.message()))?;
    let list = |a: &str, b: &str| {
        v.get(a)
            .and_then(|t| t.get(b))
            .and_then(|l| l.as_array())
            .cloned()
            .unwrap_or_default()
    };
    let word = |id: &str| id.split('-').next().unwrap_or(id).to_string();
    let mut accounts: Vec<Account> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    let raw = list("banking", "accounts");
    let as_json: Vec<Json> = raw.iter().map(from_toml).collect();
    for (a, entry) in raw.iter().zip(crate::accounts::read(&as_json)?) {
        let id = entry.id.as_str();
        let savings = entry.savings;
        let use_ = entry.use_;
        let planned = entry.planned;
        warnings.extend(entry.warning);
        let rate = match a.get("rate") {
            Some(toml::Value::Float(f)) => *f,
            Some(toml::Value::Integer(i)) => *i as f64,
            _ => 0.0,
        };
        if savings && !(0.0..=0.25).contains(&rate) {
            return Err(format!(
                "[[banking.accounts]] {id}: rate = {rate}: use a decimal like 0.0225 for 2.25 %"
            ));
        }
        accounts.push(Account {
            id: id.to_string(),
            keep: cents(a.get("keep")),
            savings,
            rate,
            link: a.get("link").and_then(|x| x.as_str()).map(str::to_string),
            use_,
            withdraw_fee: cents(a.get("withdraw_fee")),
            transfer_days: a
                .get("transfer_days")
                .and_then(|x| x.as_integer())
                .map_or(0, |d| d.max(0) as u32),
            planned,
            product: a
                .get("product")
                .and_then(|x| x.as_str())
                .map(str::to_string),
            set: [
                a.get("rate").is_some(),
                a.get("withdraw_fee").is_some(),
                a.get("transfer_days").is_some(),
            ],
            wait_known: a.get("transfer_days").is_some(),
            rate_note: String::new(),
            moneywiz: a
                .get("moneywiz")
                .and_then(|x| x.as_str())
                .map(str::to_string),
            fee_line: if cents(a.get("monthly_fee")) > 0 {
                cents(a.get("waive_min_balance"))
            } else {
                0
            },
        });
    }
    if accounts.is_empty() {
        return Err("profile.toml has no [[banking.accounts]] with an id and keep".into());
    }
    let chequing_ids: Vec<String> = accounts
        .iter()
        .filter(|a| !a.savings)
        .map(|a| a.id.clone())
        .collect();
    if chequing_ids.is_empty() {
        return Err("profile.toml has no chequing account in [[banking.accounts]]".into());
    }
    for a in accounts.iter_mut().filter(|a| a.savings) {
        match &a.link {
            Some(l) if !chequing_ids.contains(l) => {
                return Err(format!(
                    "[[banking.accounts]] {}: link = \"{l}\" is not a chequing account in [[banking.accounts]]",
                    a.id
                ));
            }
            Some(_) => {}
            None => {
                a.link = chequing_ids
                    .iter()
                    .find(|c| word(c) == word(&a.id))
                    .cloned();
            }
        }
    }
    let mut cards = Vec::new();
    let mut unfunded = Vec::new();
    for c in list("wallet", "cards") {
        let Some(id) = c.get("id").and_then(|x| x.as_str()) else {
            continue;
        };
        let paid_from = match c.get("paid_from").and_then(|x| x.as_str()) {
            Some(p) => p.to_string(),
            None => match accounts
                .iter()
                .find(|a| !a.savings && word(&a.id) == word(id))
            {
                Some(a) => a.id.clone(),
                None => String::new(), // no bank account to fund it from
            },
        };
        if accounts.iter().any(|a| a.savings && a.id == paid_from) {
            return Err(format!(
                "[[wallet.cards]] {id}: paid_from = \"{paid_from}\" is a savings account: pay a card from a chequing account"
            ));
        }
        let funded = !paid_from.is_empty();
        let card = Card {
            id: id.to_string(),
            target: cents(c.get("target")),
            paid_from,
            pay_by: date_of(c.get("pay_by")),
        };
        if funded {
            cards.push(card);
        } else {
            unfunded.push(card);
        }
    }
    let t = v.get("transfers");
    let hub = t
        .and_then(|t| t.get("hub"))
        .and_then(|h| h.as_str())
        .map(str::to_string)
        .unwrap_or_else(|| chequing_ids[0].clone());
    match accounts.iter().find(|a| a.id == hub) {
        None => {
            return Err(format!(
                "[transfers] hub = \"{hub}\" is not in [[banking.accounts]]"
            ));
        }
        Some(a) if a.savings => {
            return Err(format!(
                "[transfers] hub = \"{hub}\" is a savings account: the hub must be a chequing account"
            ));
        }
        Some(_) => {}
    }
    let num = |k: &str, d: u32| {
        t.and_then(|t| t.get(k))
            .and_then(|x| x.as_integer())
            .map_or(d, |x| x.max(1) as u32)
    };
    let buffer = t
        .and_then(|t| t.get("buffer"))
        .and_then(|x| x.as_integer())
        .unwrap_or(i64::from(DEFAULT_BUFFER));
    if !(0..=i64::from(MAX_BUFFER)).contains(&buffer) {
        return Err(format!(
            "[transfers] buffer = {buffer}: use a percent from 0 to {MAX_BUFFER}"
        ));
    }
    let (min_sweep_gain, warning) = sweep_gain(
        t.and_then(|t| t.get("min_sweep_gain"))
            .map(crate::strategy::py::from_toml)
            .as_ref(),
    );
    warnings.extend(warning);
    let labels = {
        let ids: Vec<&str> = accounts
            .iter()
            .map(|a| a.id.as_str())
            .chain(cards.iter().chain(&unfunded).map(|c| c.id.as_str()))
            .collect();
        crate::labels::Labels::load(text).distinct(&ids)
    };
    Ok(Profile {
        hub,
        buffer: buffer as u32,
        daily_limit: num("daily_limit", DEFAULT_DAILY_LIMIT),
        min_move: num("min_move", DEFAULT_MIN_MOVE),
        min_sweep_gain,
        pay_day: date_of(t.and_then(|t| t.get("pay_day"))),
        accounts,
        cards,
        unfunded,
        warnings,
        labels,
    })
}

/// The one reader of `[transfers] min_sweep_gain`, for the plan and the
/// report: dollars a year above zero, and a warning when the value is not a
/// number (the default is used then).
pub fn sweep_gain(value: Option<&crate::core::pyjson::Json>) -> (f64, Option<String>) {
    use crate::core::pyjson::Json;
    let (dollars, warning) = match value {
        None => (DEFAULT_MIN_SWEEP_GAIN, None),
        Some(Json::Int(i)) => (*i as f64, None),
        Some(Json::Float(f)) => (*f, None),
        Some(_) => (
            DEFAULT_MIN_SWEEP_GAIN,
            Some(format!(
                "[transfers] min_sweep_gain must be a number without quotes: {DEFAULT_MIN_SWEEP_GAIN} is used."
            )),
        ),
    };
    (dollars.max(0.01), warning)
}

impl Profile {
    /// An account or card of this profile has this id.
    pub fn holds(&self, id: &str) -> bool {
        self.accounts.iter().any(|a| a.id == id)
            || self.cards.iter().chain(&self.unfunded).any(|c| c.id == id)
    }

    /// Fills a savings account's rate, withdrawal fee and wait from the
    /// catalog (`knowledge/data/savings.toml`) where the profile sets none.
    /// A live promo rate wins over the base rate, as in the reserve section.
    pub fn apply_catalog(&mut self, text: &str, today: chrono::NaiveDate) {
        let Ok(v) = toml::from_str::<toml::Value>(text) else {
            return;
        };
        let Some(list) = v.get("accounts").and_then(|l| l.as_array()) else {
            return;
        };
        let num = |v: Option<&toml::Value>| match v {
            Some(toml::Value::Float(f)) => Some(*f),
            Some(toml::Value::Integer(i)) => Some(*i as f64),
            _ => None,
        };
        let text_of = |c: &toml::Value, k: &str, d: &str| {
            c.get(k)
                .map(|x| x.as_str().map_or(x.to_string(), str::to_string))
                .unwrap_or_else(|| d.to_string())
        };
        for a in self.accounts.iter_mut().filter(|a| a.savings) {
            let want = a.product.as_deref().unwrap_or(&a.id);
            let Some(c) = list
                .iter()
                .rev()
                .find(|c| c.get("id").and_then(|x| x.as_str()) == Some(want))
            else {
                continue;
            };
            if !a.set[0] {
                let base = num(c.get("rate")).unwrap_or(a.rate);
                let promo = num(c.get("promo_rate")).unwrap_or(0.0);
                let ends = text_of(c, "promo_ends", "");
                let live = promo > 0.0
                    && chrono::NaiveDate::parse_from_str(&ends, "%Y-%m-%d")
                        .is_ok_and(|d| d >= today);
                let conf = text_of(c, "confidence", "estimate");
                if live {
                    a.rate = promo.max(base);
                    a.rate_note = format!(
                        "catalog promo to {ends}, {conf}, as of {}",
                        text_of(c, "as_of", "?")
                    );
                } else {
                    a.rate = base;
                    a.rate_note = format!("catalog, {conf}, as of {}", text_of(c, "as_of", "?"));
                }
            }
            if !a.set[1] {
                a.withdraw_fee = cents(c.get("withdraw_fee"));
            }
            if !a.set[2] {
                if let Some(d) = c.get("transfer_days").and_then(|x| x.as_integer()) {
                    a.transfer_days = d.max(0) as u32;
                    a.wait_known = true;
                }
            }
        }
    }

    /// A chequing account that pays interest in `knowledge/data/banks.toml` earns
    /// that rate, not 0 %, when the profile gives none. Same source as the reserve section.
    pub fn apply_banks(&mut self, text: &str) {
        let Ok(v) = toml::from_str::<toml::Value>(text) else {
            return;
        };
        let Some(list) = v.get("accounts").and_then(|l| l.as_array()) else {
            return;
        };
        for a in self.accounts.iter_mut().filter(|a| !a.savings) {
            let found = list
                .iter()
                .rev()
                .find(|c| c.get("id").and_then(|x| x.as_str()) == Some(a.id.as_str()));
            // A fee the bank waives above a balance: a hard line, unless it counts all assets.
            if a.fee_line == 0
                && let Some(c) = found
                && cents(c.get("monthly_fee")) > 0
                && c.get("waive_counts").and_then(|x| x.as_str()) != Some("assets")
            {
                a.fee_line = cents(c.get("waive_min_balance"));
            }
            if a.set[0] {
                continue;
            }
            let rate = match found.and_then(|c| c.get("interest_rate")) {
                Some(toml::Value::Float(f)) => *f,
                Some(toml::Value::Integer(i)) => *i as f64,
                _ => continue,
            };
            a.rate = rate;
        }
    }
}

/// Runs of the same digit: 999 → 1, 2000 → 2, 1555 → 2, 1234 → 4.
pub fn runs(n: u32) -> usize {
    let s = n.to_string();
    let b = s.as_bytes();
    1 + b.windows(2).filter(|w| w[0] != w[1]).count()
}

/// How hard an amount is to type: its digit runs, or its digits before the
/// trailing zeros, whichever is fewer. 555 → 1, 500 → 1, 1500 → 2, 522 → 2.
pub fn ease(n: u32) -> usize {
    let s = n.to_string();
    let sig = s.trim_end_matches('0').len().max(1);
    runs(n).min(sig)
}

fn slack(n: u32) -> u32 {
    (n / 10).max(50)
}

/// The quickest-to-type amount at or above `n`, at most 10 % (or $50) more.
/// The easiest to type wins (see `ease`), then the closest to `n`.
pub fn easy_up(n: u32) -> u32 {
    (n..=n + slack(n))
        .min_by_key(|a| (ease(*a), *a - n))
        .unwrap_or(n)
}

/// The quickest-to-type amount at or below `n`, at most 10 % (or $50) less.
pub fn easy_down(n: u32) -> u32 {
    (n.saturating_sub(slack(n)).max(1)..=n)
        .min_by_key(|a| (ease(*a), n - *a))
        .unwrap_or(n)
}

fn dollars_up(c: i64) -> u32 {
    ((c + 99) / 100).max(0) as u32
}

/// What a bank aims to hold before its card paydown: `keep` plus the buffer.
pub fn aim(p: &Profile, a: &Account) -> i64 {
    a.keep + a.keep * i64::from(p.buffer) / 100
}

/// What a card needs paid now: its whole balance once it owes more than
/// `target` (one tap on "current balance", and the longest time until the
/// next paydown). A card in credit or under its target needs nothing.
pub fn payment(c: &Card, balances: &BTreeMap<String, i64>) -> i64 {
    match balances.get(&c.id) {
        Some(b) if *b > c.target => *b,
        _ => 0,
    }
}

/// The savings account that funds `chequing` right now, for free: same bank,
/// open, not `never`, no wait, no withdrawal fee and money in it. The choice
/// among several is `accounts::pick_quick`, shared with the savings report.
fn quick_source<'a>(
    p: &'a Profile,
    chequing: &str,
    balances: &BTreeMap<String, i64>,
    need: u32,
) -> Option<(&'a Account, u32)> {
    let funded: Vec<(&Account, u32)> = p
        .accounts
        .iter()
        .filter_map(|s| {
            let usable = s.savings
                && !s.planned
                && s.link.as_deref() == Some(chequing)
                && s.use_ != Use::Never
                && s.wait_known
                && s.transfer_days == 0
                && s.withdraw_fee == 0;
            let have = (balances.get(&s.id)? / 100).max(0) as u32;
            (usable && have > 0).then_some((s, have))
        })
        .collect();
    let id = crate::accounts::pick_quick(
        funded.iter().map(|(s, h)| (s.id.as_str(), s.rate, *h)),
        need,
    )?;
    funded.into_iter().find(|(s, _)| s.id == id)
}

/// Draws what it can of `need` from the chequing account's own savings.
/// Returns the dollars still needed.
fn draw(
    p: &Profile,
    chequing: &str,
    balances: &BTreeMap<String, i64>,
    need: u32,
    moves: &mut Vec<Move>,
) -> u32 {
    let Some((s, have)) = quick_source(p, chequing, balances, need) else {
        return need;
    };
    let dollars = if have >= need { need } else { easy_down(have) };
    // Too little to be worth a move, unless it is all that is short.
    if dollars < p.min_move && dollars < need {
        return need;
    }
    moves.push(Move {
        day: 1,
        from: s.id.clone(),
        to: chequing.to_string(),
        dollars,
        same_bank: true,
        gain_cents: 0,
        wait: false,
    });
    if need > dollars {
        easy_up(need - dollars)
    } else {
        0
    }
}

/// A sweep of idle cash from `chequing` into its linked savings account with
/// the best rate (no fee, a day at most, so the best net rate; ties go to the
/// first id): only when that account is flagged `sweep`, pays more, and the
/// yearly gain reaches `min_sweep_gain`. `idle` is whole dollars.
fn sweep(p: &Profile, chequing: &str, idle: u32) -> Option<Move> {
    let from = p.accounts.iter().find(|a| a.id == chequing)?;
    let open: Vec<&Account> = p
        .accounts
        .iter()
        .filter(|s| {
            s.savings
                && !s.planned
                && s.link.as_deref() == Some(chequing)
                && s.use_ == Use::Sweep
                && s.wait_known
                && s.transfer_days <= 1
                && s.withdraw_fee == 0
        })
        .collect();
    let id = crate::accounts::pick_sweep(open.iter().map(|s| (s.id.as_str(), s.rate)))?;
    let to = open.into_iter().find(|s| s.id == id)?;
    let more = to.rate - from.rate;
    let dollars = easy_down(idle);
    if more <= 0.0 || dollars < p.min_move {
        return None;
    }
    let gain_cents = (f64::from(dollars) * 100.0 * more).round() as i64;
    if gain_cents < (p.min_sweep_gain * 100.0).round() as i64 {
        return None;
    }
    Some(Move {
        day: 1,
        from: chequing.to_string(),
        to: to.id.clone(),
        dollars,
        same_bank: true,
        gain_cents,
        wait: false,
    })
}

/// Spreads one transfer over days so a sender stays under the daily limit.
struct Schedule {
    limit: u32,
    used: BTreeMap<String, (u32, u32)>,
}

impl Schedule {
    fn send(&mut self, moves: &mut Vec<Move>, from: &str, to: &str, mut left: u32) {
        let limit = self.limit;
        let (day, used) = self.used.entry(from.to_string()).or_insert((1, 0));
        while left > 0 {
            let room = limit - *used;
            let part = if left <= room {
                left
            } else if *used == 0 {
                easy_down(limit)
            } else {
                *day += 1;
                *used = 0;
                continue;
            };
            moves.push(Move {
                day: *day,
                from: from.to_string(),
                to: to.to_string(),
                dollars: part,
                same_bank: false,
                gain_cents: 0,
                wait: false,
            });
            *used += part;
            // Round only a last part, and only when it gets smaller: rounding
            // a big remainder up could give the same amount again, forever.
            let rest = left.saturating_sub(part);
            let rounded = easy_up(rest);
            left = if rest > 0 && rest <= limit && rounded < left {
                rounded
            } else {
                rest
            };
            if *used >= limit {
                *day += 1;
                *used = 0;
            }
        }
    }
}

/// The moves, day by day, and the card payments. `balances` maps account
/// and card ids to cents; a card balance is what it owes (negative: credit).
///
/// A bank gets money only when its card payment would take it below `keep`;
/// then it gets enough for `keep` plus the buffer. A bank above that sends
/// its surplus to a short bank directly when it can cover the whole need
/// (one move, not two), else back to the hub.
pub fn plan(p: &Profile, balances: &BTreeMap<String, i64>) -> Result<Plan, String> {
    for id in balances.keys() {
        if !p.accounts.iter().any(|a| &a.id == id)
            && !p.cards.iter().chain(&p.unfunded).any(|c| &c.id == id)
        {
            return Err(format!(
                "{id} is not an account in [[banking.accounts]] or a card in [[wallet.cards]] of your profile"
            ));
        }
    }
    let mut out = Plan::default();
    for c in &p.cards {
        let cents = payment(c, balances);
        if cents > 0 && balances.contains_key(&c.paid_from) {
            out.payments.push(Payment {
                card: c.id.clone(),
                from: c.paid_from.clone(),
                cents,
                wait: false,
                pay_by: c.pay_by,
            });
        }
    }
    let mut short: Vec<(String, u32)> = Vec::new();
    let mut extra: Vec<(String, u32)> = Vec::new();
    for a in p.accounts.iter().filter(|a| !a.savings && a.id != p.hub) {
        let Some(bal) = balances.get(&a.id) else {
            continue;
        };
        let cards: i64 = out
            .payments
            .iter()
            .filter(|x| x.from == a.id)
            .map(|x| x.cents)
            .sum();
        let gap = aim(p, a) + cards - bal;
        out.gaps.insert(a.id.clone(), gap);
        if bal - cards < a.keep {
            let mut need = easy_up(dollars_up(gap));
            // Its own savings first: same bank, instant, free.
            need = draw(p, &a.id, balances, need, &mut out.moves);
            if need > 0 {
                short.push((a.id.clone(), need));
            }
        } else if gap < 0 && (-gap) / 100 >= i64::from(p.min_move) {
            extra.push((a.id.clone(), ((-gap) / 100) as u32));
        }
    }
    short.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
    let mut sched = Schedule {
        limit: p.daily_limit,
        used: BTreeMap::new(),
    };
    for (to, need) in short {
        match extra
            .iter_mut()
            .filter(|e| e.1 >= need && need <= p.daily_limit)
            .min_by_key(|e| e.1)
        {
            Some(e) => {
                sched.send(&mut out.moves, &e.0.clone(), &to, need);
                e.1 -= need;
            }
            None if !balances.contains_key(&p.hub) => out.not_planned.push(format!(
                "{} → {}: ${} is short, but there is no balance for {} read within {MAX_RECORD_DAYS} days, so it cannot be a source",
                p.labels.label(&p.hub),
                p.labels.label(&to),
                dollars(need),
                p.labels.label(&p.hub)
            )),
            None => sched.send(&mut out.moves, &p.hub, &to, need),
        }
    }
    // The hub gets its shortfall before any bank sweeps: first from its own
    // savings, then from the other banks' surplus.
    let mut hub_need = 0;
    if let Some(bal) = balances.get(&p.hub)
        && let Some(hub) = p.accounts.iter().find(|a| a.id == p.hub)
    {
        let cards: i64 = out
            .payments
            .iter()
            .filter(|x| x.from == p.hub)
            .map(|x| x.cents)
            .sum();
        let sent: i64 = out
            .moves
            .iter()
            .filter(|m| m.from == p.hub)
            .map(|m| i64::from(m.dollars) * 100)
            .sum();
        if bal - cards - sent < hub.keep {
            let need = easy_up(dollars_up(aim(p, hub) + cards + sent - bal));
            hub_need = draw(p, &p.hub, balances, need, &mut out.moves);
        }
    }
    // A surplus with nowhere to earn goes back to the hub whole.
    let (sweepable, back_only): (Vec<_>, Vec<_>) = extra
        .into_iter()
        .partition(|(from, left)| sweep(p, from, *left).is_some());
    // A hub with no balance gets nothing back: what it needs is unknown.
    let hub_read = balances.contains_key(&p.hub);
    for (from, left) in back_only {
        let back = easy_down(left);
        if back >= p.min_move {
            if hub_read {
                sched.send(&mut out.moves, &from, &p.hub, back);
                hub_need = hub_need.saturating_sub(back);
            } else {
                out.not_planned.push(held_back(p, &from, back));
            }
        }
    }
    for (from, left) in sweepable {
        let to_hub = if left >= hub_need {
            hub_need
        } else {
            easy_down(left)
        };
        match sweep(p, &from, left - to_hub) {
            Some(m) => {
                if to_hub > 0 {
                    sched.send(&mut out.moves, &from, &p.hub, to_hub);
                }
                out.moves.push(m);
                hub_need = hub_need.saturating_sub(to_hub);
            }
            None => {
                let back = easy_down(left);
                if back >= p.min_move {
                    if hub_read {
                        sched.send(&mut out.moves, &from, &p.hub, back);
                        hub_need = hub_need.saturating_sub(back);
                    } else {
                        out.not_planned.push(held_back(p, &from, back));
                    }
                }
            }
        }
    }
    // The hub's own idle cash: what it holds above its aim, its card payments
    // and what it sends out. Money coming back is not counted until it lands.
    if let Some(bal) = balances.get(&p.hub)
        && let Some(hub) = p.accounts.iter().find(|a| a.id == p.hub)
    {
        let cards: i64 = out
            .payments
            .iter()
            .filter(|x| x.from == p.hub)
            .map(|x| x.cents)
            .sum();
        let sent: i64 = out
            .moves
            .iter()
            .filter(|m| m.from == p.hub)
            .map(|m| i64::from(m.dollars) * 100)
            .sum();
        let idle = bal - cards - sent - aim(p, hub);
        if idle > 0
            && let Some(m) = sweep(p, &p.hub, (idle / 100) as u32)
        {
            out.moves.push(m);
        }
    }
    out.gain_cents = out.moves.iter().map(|m| m.gain_cents).sum();
    mark_waits(p, balances, &mut out);
    out.moves.sort_by(|a, b| {
        a.day
            .cmp(&b.day)
            .then(a.from.cmp(&b.from))
            .then(a.to.cmp(&b.to))
    });
    Ok(out)
}

fn held_back(p: &Profile, from: &str, back: u32) -> String {
    let hub = p.labels.label(&p.hub);
    format!(
        "{}: ${} would go back to {hub}, but {hub} has no balance, so it stays",
        p.labels.label(from),
        dollars(back)
    )
}

/// A bank that would end below its own keep does not send today: its moves
/// wait for pay. The exception is a receiver that would otherwise fall under a
/// hard fee line the config knows (`fee_line`).
fn mark_waits(p: &Profile, balances: &BTreeMap<String, i64>, out: &mut Plan) {
    let cards_of = |id: &str, plan: &Plan| -> i64 {
        plan.payments
            .iter()
            .filter(|x| x.from == id)
            .map(|x| x.cents)
            .sum()
    };
    for a in p.accounts.iter().filter(|a| !a.savings) {
        let Some(bal) = balances.get(&a.id) else {
            continue;
        };
        let instant_in: i64 = out
            .moves
            .iter()
            .filter(|m| m.same_bank && m.to == a.id)
            .map(|m| i64::from(m.dollars) * 100)
            .sum();
        let sent: i64 = out
            .moves
            .iter()
            .filter(|m| m.from == a.id)
            .map(|m| i64::from(m.dollars) * 100)
            .sum();
        if sent == 0 || bal + instant_in - cards_of(&a.id, out) - sent >= a.keep {
            continue;
        }
        // A receiver the move must reach today: under a fee line, or below zero
        // after its own card payments (an overdraft or a missed payment costs more).
        let urgent_to = |to: &str, plan: &Plan| {
            p.accounts.iter().find(|r| r.id == to).is_some_and(|r| {
                balances.get(&r.id).is_some_and(|b| {
                    let left = b - cards_of(&r.id, plan);
                    left < 0 || (r.fee_line > 0 && left < r.fee_line)
                })
            })
        };
        // What the sender can give and still hold its keep. Urgent moves go first;
        // then the largest that still fit stay for today, the rest wait.
        let mut room = bal + instant_in - cards_of(&a.id, out) - a.keep;
        let mut order: Vec<usize> = (0..out.moves.len())
            .filter(|&i| out.moves[i].from == a.id)
            .collect();
        order.sort_by_key(|&i| std::cmp::Reverse(out.moves[i].dollars));
        for pass_urgent in [true, false] {
            for &i in &order {
                let urgent = urgent_to(&out.moves[i].to.clone(), out);
                if urgent != pass_urgent {
                    continue;
                }
                let c = i64::from(out.moves[i].dollars) * 100;
                if urgent || c <= room {
                    out.moves[i].wait = false;
                    room -= c;
                } else {
                    out.moves[i].wait = true;
                }
            }
        }
    }
    // A card payment that needs a waiting move waits with it.
    for i in 0..out.payments.len() {
        let from = out.payments[i].from.clone();
        let cards = cards_of(&from, out);
        // The payment would take the account under its keep: it relies on the move.
        let keep = p.accounts.iter().find(|x| x.id == from).map_or(0, |x| x.keep);
        let short = balances.get(&from).is_some_and(|b| *b - cards < keep);
        let waiting_in = out.moves.iter().any(|m| m.to == from && m.wait);
        // A late card costs more than a low keep: the payment waits only when its
        // due date is known and falls after the pay day. Unknown means today.
        let late_ok = matches!(
            (out.payments[i].pay_by, p.pay_day),
            (Some(due), Some(pay)) if due > pay
        );
        out.payments[i].wait = short && waiting_in && late_ok;
    }
}

fn dollars(d: u32) -> String {
    let c = fmt_cents(i64::from(d) * 100);
    c.trim_end_matches(".00").to_string()
}

/// An account's balance after today's moves and card payments.
fn after_cents(plan: &Plan, id: &str, now: i64) -> i64 {
    let moves: i64 = plan
        .moves
        .iter()
        .filter(|m| !m.wait)
        .map(|m| {
            let c = i64::from(m.dollars) * 100;
            if m.to == id {
                c
            } else if m.from == id {
                -c
            } else {
                0
            }
        })
        .sum();
    let paid: i64 = plan
        .payments
        .iter()
        .filter(|x| x.from == id && !x.wait)
        .map(|x| x.cents)
        .sum();
    now + moves - paid
}

/// The plan as Markdown: moves per day, each account after them, and what
/// was not checked.
pub fn render(p: &Profile, balances: &BTreeMap<String, i64>, plan: &Plan) -> String {
    let mut s = String::from("# Transfers to balance your banks\n\n");
    s += &format!(
        "Each account sends at most ${} a day. Each bank aims for its keep plus {} % as a safety margin. \
         Amounts are whole dollars that are quick to type. A full balance is an estimate. Check the statement and autopay before paying. You send each e-Transfer; cashcast never moves money.\n\n",
        dollars(p.daily_limit),
        p.buffer
    );
    if !p.warnings.is_empty() {
        s += "## Check your profile\n\n";
        for w in &p.warnings {
            s += &format!("- {w}\n");
        }
        s += "\n";
    }
    // Every card counts, also one the plan cannot pay: an unread card may owe.
    let every_card = || p.cards.iter().chain(&p.unfunded);
    let needed: std::collections::BTreeSet<&str> = p
        .accounts
        .iter()
        .filter(|a| !a.savings)
        .map(|a| a.id.as_str())
        .chain(p.cards.iter().map(|c| c.paid_from.as_str()))
        .chain(every_card().map(|c| c.id.as_str()))
        // A savings account with a refused read leaves the plan open too.
        .chain(
            plan.unverified
                .iter()
                .map(|(id, _)| id.as_str())
                .filter(|id| p.holds(id)),
        )
        .collect();
    let missing = needed
        .iter()
        .filter(|id| !balances.contains_key(**id))
        .count();
    let unpayable: Vec<String> = p
        .unfunded
        .iter()
        .filter(|c| payment(c, balances) > 0)
        .map(|c| {
            format!(
                "- {}: ${} is due, and no account is set to pay it (paid_from)",
                p.labels.label(&c.id),
                fmt_cents(payment(c, balances))
            )
        })
        .collect();
    // One warning for everything the plan could not settle: the web view shows
    // this line, also when there are moves.
    let mut open = Vec::new();
    if missing > 0 {
        let what = if missing == 1 {
            "balance is"
        } else {
            "balances are"
        };
        open.push(format!("{missing} {what} missing"));
    }
    open.extend(p.unfunded.iter().filter(|c| payment(c, balances) > 0).map(|c| {
        format!(
            "{} owes ${} and no account is set to pay it",
            p.labels.label(&c.id),
            fmt_cents(payment(c, balances))
        )
    }));
    match plan.not_planned.len() {
        0 => {}
        1 => open.push("1 move could not be planned".into()),
        n => open.push(format!("{n} moves could not be planned")),
    }
    if !open.is_empty() {
        let mut see = Vec::new();
        if missing > 0 || !unpayable.is_empty() {
            see.push("\"Not checked\"");
        }
        if !plan.not_planned.is_empty() {
            see.push("\"Not planned\"");
        }
        s += &format!(
            "The plan is not complete: {}. See {} below.\n\n",
            open.join("; "),
            see.join(" and ")
        );
    } else if plan.moves.is_empty() {
        let short: Vec<String> = p
            .accounts
            .iter()
            .filter_map(|a| {
                let after = after_cents(plan, &a.id, *balances.get(&a.id)?);
                (after < a.keep).then(|| {
                    format!(
                        "{} ends ${} below its keep",
                        p.labels.label(&a.id),
                        fmt_cents(a.keep - after)
                    )
                })
            })
            .collect();
        if short.is_empty() {
            s += "No transfers needed: every bank is at its keep amount plus its margin (within the minimum move).\n\n";
        } else {
            s += &format!(
                "No transfer is planned, but {}. See \"Check\" below.\n\n",
                short.join(" and ")
            );
        }
    }
    if !plan.dated.is_empty() {
        s += "## Balances read earlier\n\n";
        for (id, day) in &plan.dated {
            s += &format!("- {}: recorded {day}, not read today.\n", p.labels.label(id));
        }
        s += "\n";
    }
    let mut day = 0;
    for m in plan.moves.iter().filter(|m| !m.wait) {
        if m.day != day {
            day = m.day;
            s += &format!("## Day {day}{}\n\n", if day == 1 { " (today)" } else { "" });
        }
        let to_savings = p.accounts.iter().any(|a| a.savings && a.id == m.to);
        let why = if m.same_bank && to_savings {
            let rate = |id: &str| {
                p.accounts
                    .iter()
                    .find(|a| a.id == id)
                    .map_or(0.0, |a| a.rate)
            };
            format!(
                "idle cash above keep: earns {:.2} % instead of {:.2} %, about ${} a year; same bank, instant, free",
                rate(&m.to) * 100.0,
                rate(&m.from) * 100.0,
                fmt_cents(m.gain_cents)
            )
        } else if m.same_bank {
            let mut w = "from its own savings: same bank, instant, free".to_string();
            if plan.payments.iter().any(|x| x.from == m.to) {
                w += "; covers the card payment";
            }
            w
        } else if m.to == p.hub {
            "surplus back to the hub".to_string()
        } else {
            let keep = p
                .accounts
                .iter()
                .find(|a| a.id == m.to)
                .map_or(0, |a| aim(p, a));
            let mut w = format!("holds ${}", fmt_cents(keep));
            if plan.payments.iter().any(|x| x.from == m.to) {
                w += " after its card payment";
            }
            if m.from != p.hub {
                w += "; straight from the bank with the surplus";
            }
            w
        };
        s += &format!(
            "- {} → {}: **${}** ({why})\n",
            p.labels.label(&m.from),
            p.labels.label(&m.to),
            dollars(m.dollars)
        );
        if m.day == plan.moves.last().map_or(0, |l| l.day) && Some(m) == plan.moves.last() {
            s += "\n";
        }
    }
    if !plan.moves.is_empty() && !s.ends_with("\n\n") {
        s += "\n";
    }
    if plan.moves.iter().any(|m| m.wait) || plan.payments.iter().any(|x| x.wait) {
        s += "## Wait for pay\n\nWait for pay to clear. The sender would end below its keep.\n\n";
        for m in plan.moves.iter().filter(|m| m.wait) {
            s += &format!(
                "- {} → {}: ${}\n",
                p.labels.label(&m.from),
                p.labels.label(&m.to),
                dollars(m.dollars)
            );
        }
        for x in plan.payments.iter().filter(|x| x.wait) {
            s += &format!(
                "- Pay the full current balance of {} from {} once that money is in{}: ${}\n",
                p.labels.label(&x.card),
                p.labels.label(&x.from),
                x.pay_by
                    .map(|d| format!(" (pay by {})", d.format("%-d %b")))
                    .unwrap_or_default(),
                fmt_cents(x.cents)
            );
        }
        s += "\n";
    }
    if !plan.not_planned.is_empty() || !plan.record_notes.is_empty() {
        s += "## Not planned\n\n";
        for n in plan.not_planned.iter().chain(&plan.record_notes) {
            s += &format!("- {n}\n");
        }
        s += "\n";
    }
    if plan.gain_cents > 0 {
        s += &format!(
            "## Interest gained\n\nThe sweeps above earn about **${} a year** more (check each bank's current rate before you move money).\n\n",
            fmt_cents(plan.gain_cents)
        );
        let mut noted = false;
        for m in plan.moves.iter().filter(|m| m.gain_cents > 0) {
            if let Some(a) = p
                .accounts
                .iter()
                .find(|a| a.id == m.to && !a.rate_note.is_empty())
            {
                s += &format!("- Rate of {}: {}.\n", p.labels.label(&a.id), a.rate_note);
                noted = true;
            }
        }
        if noted {
            s += "\n";
        }
    }
    if plan.payments.iter().any(|x| !x.wait) {
        s += "## Card payments (once the money is in)\n\n";
        for x in plan.payments.iter().filter(|x| !x.wait) {
            // Payments from the same account share one funding limit.
            let card = p.labels.label(&x.card);
            let source = p.labels.label(&x.from);
            match balances
                .get(&x.from)
                .map(|&now| after_cents(plan, &x.from, now))
            {
                None => {
                    s += &format!(
                        "- Hold {card} from {source}. Verify the funding balance first.\n"
                    );
                    continue;
                }
                Some(after) if after < 0 => {
                    s += &format!(
                        "- Hold {card} from {source}. The account would be ${} short. Fund it first and recheck scheduled payments.\n",
                        fmt_cents(-after)
                    );
                    continue;
                }
                _ => {}
            }
            s += &format!(
                "- Pay the full current balance of {} from {}: ${}\n",
                p.labels.label(&x.card),
                p.labels.label(&x.from),
                fmt_cents(x.cents)
            );
        }
        s += "\n";
    }
    let credits: Vec<String> = p
        .cards
        .iter()
        .filter_map(|c| {
            let b = *balances.get(&c.id)?;
            (b < 0).then(|| {
                format!(
                    "- {} has a credit of ${}: leave it, new purchases use it up.",
                    p.labels.label(&c.id),
                    fmt_cents(-b)
                )
            })
        })
        .collect();
    if !credits.is_empty() {
        s += "## Cards in credit\n\n";
        s += &credits.join("\n");
        s += "\n\n";
    }
    s +=
        "## After the moves\n\n| Account | Now | After | Aim | Keep |\n|---|---:|---:|---:|---:|\n";
    let mut warn = Vec::new();
    for a in &p.accounts {
        let Some(now) = balances.get(&a.id) else {
            continue;
        };
        let after = after_cents(plan, &a.id, *now);
        s += &format!(
            "| {} | {} | {} | {} | {} |\n",
            p.labels.label(&a.id),
            fmt_cents(*now),
            fmt_cents(after),
            fmt_cents(aim(p, a)),
            fmt_cents(a.keep)
        );
        if after < a.keep {
            warn.push(format!(
                "- {} ends ${} below its keep. Send less, or wait for pay to land first.",
                p.labels.label(&a.id),
                fmt_cents(a.keep - after)
            ));
        }
    }
    if !warn.is_empty() {
        s += "\n## Check\n\n";
        s += &warn.join("\n");
        s += "\n";
    }
    // Each card with no balance, then any other id read today with no second source.
    let mut listed: std::collections::BTreeSet<&str> =
        p.accounts.iter().map(|a| a.id.as_str()).collect();
    let cards = every_card()
        .map(|c| &c.id)
        .chain(plan.unverified.iter().map(|(id, _)| id))
        .filter(|id| listed.insert(id.as_str()));
    let missing: Vec<String> = p
        .accounts
        .iter()
        .map(|a| &a.id)
        .chain(cards)
        .filter(|id| !balances.contains_key(*id))
        .map(|id| {
            match plan.unverified.iter().find(|(x, _)| x == id) {
                Some((_, why)) => format!("- {}", unverified_line(&p.labels, id, why)),
                None => format!("- {}: no balance given", p.labels.label(id)),
            }
        })
        .collect();
    let mut missing = missing;
    missing.extend(unpayable.iter().cloned());
    missing.extend(p.cards.iter().filter_map(|c| {
        let due = *balances.get(&c.id)?;
        (due > 0 && !balances.contains_key(&c.paid_from)).then(|| {
            format!(
                "- {}: ${} is due from {}, which has no balance",
                p.labels.label(&c.id),
                fmt_cents(due),
                p.labels.label(&c.paid_from)
            )
        })
    }));
    if !missing.is_empty() {
        s += "\n## Not checked\n\n";
        s += &missing.join("\n");
        s += "\n";
    }
    if !plan.read.is_empty() || !plan.typed.is_empty() {
        s += "\n## Where the balances came from\n\n";
        for (how, ids) in [("Read by the run", &plan.read), ("Typed", &plan.typed)] {
            if !ids.is_empty() {
                let names: Vec<String> = ids.iter().map(|id| p.labels.label(id)).collect();
                s += &format!("- {how}: {}\n", names.join(", "));
            }
        }
    }
    s
}

/// Why a balance read today is missing, and what to type.
pub fn unverified_line(labels: &crate::labels::Labels, id: &str, why: &str) -> String {
    format!(
        "{}: no balance given. {}, so type it: --balance {id}=AMOUNT",
        labels.label(id),
        crate::labels::readable(why)
    )
}
