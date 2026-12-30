//! The two statistics checks that need an owner decision: own-account
//! transfer pairs that do not net to zero, and salary rows outside cash
//! accounts. This module settles what is certain, names the reason for the
//! rest, and reads the owner's `[statistics.accepted]` decisions.
//!
//! Output holds account names, months, row counts and gaps. Never a payee,
//! a description or the amount of one row.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use crate::detect::Class;
use crate::export::Txn;
use crate::money::fmt_cents;

/// A plain row this many days from a transfer row (at most) may be its other half.
const PLAIN_DAYS: i64 = 10;
/// A transfer row this far from its partner row (at most) may still be its other half.
const TRANSFER_DAYS: i64 = 45;
/// A group settles when all its rows fall within this many days.
const GROUP_DAYS: i64 = 10;
/// Subsets are searched only up to this many left-over rows per pair.
const GROUP_MAX_ROWS: usize = 16;

/// One left-over transfer row of a pair.
#[derive(Clone)]
pub struct Left {
    pub account: String,
    pub date: NaiveDate,
    pub cents: i64,
    /// Index into the inbox rows.
    pub idx: usize,
}

/// What is left of a pair after the certain matches.
pub struct PairLeft {
    pub rows: usize,
    /// Inbox row indexes of the rows left over.
    pub idx: Vec<usize>,
    pub months: Vec<String>,
    pub reason: String,
    /// The same reasons, one entry each (`reason` joins them).
    pub reasons: Vec<String>,
    /// Left rows whose other half is a row of a saved file that the config
    /// excludes but declares as an alias of the pair's other account. That
    /// row is proof: these rows leave the pair; the excluded rows stay
    /// counted nowhere.
    pub proved_cents: i64,
}

/// One own-account pair that does not net to zero, as the check sees it.
#[derive(Clone, Debug, serde::Serialize)]
pub struct PairItem {
    pub key: (String, String),
    pub gap_cents: i64,
    pub rows: usize,
    pub months: Vec<String>,
    /// The reason from `explain_pair`.
    pub reason: String,
    /// The same reasons, one short sentence each.
    pub reasons: Vec<String>,
    /// False when the owner's accepted entry matches the pair as it is now.
    pub open: bool,
}

impl PairItem {
    /// The key in `[statistics.accepted]`: "A / B".
    pub fn accepted_key(&self) -> String {
        format!("{} / {}", self.key.0, self.key.1)
    }

    /// The value the check reads back: day, gap, rows and months. Written
    /// from the data as it is now, so a later change reopens the pair.
    pub fn accepted_value(&self, day: NaiveDate, why: &str) -> String {
        format!(
            "{day}: gap={:.2} rows={} months={} {why}",
            self.gap_cents as f64 / 100.0,
            self.rows,
            self.months.join(","),
        )
    }
}

pub fn rows_text(n: usize) -> String {
    format!("{n} row{}", if n == 1 { "" } else { "s" })
}

/// "a", "a and b", "a, b and c".
pub fn join_and(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

fn months_of<'a>(dates: impl Iterator<Item = &'a NaiveDate>) -> Vec<String> {
    dates
        .map(|d| d.format("%Y-%m").to_string())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

impl PairLeft {
    /// Restore these withdrawals after all matching, even when the group nets to zero.
    pub(super) fn keep_gift_withdrawals(&mut self, debits: &[usize], txns: &[Txn]) {
        self.idx.extend_from_slice(debits);
        self.rows = self.idx.len();
        self.months = months_of(self.idx.iter().map(|&i| &txns[i].date));
        self.reasons.push("a withdrawal linked to a gift has an unknown destination".into());
        self.reason = self.reasons.join(" and ");
    }
}

fn days(a: NaiveDate, b: NaiveDate) -> i64 {
    (a - b).num_days().abs()
}

/// Settles what is certain, then names the reason for what is left.
/// `plain[i]` is true when row `i` is not marked as a transfer.
pub fn explain_pair(
    key: &(String, String),
    mut left: Vec<Left>,
    txns: &[Txn],
    plain: &[bool],
    classes: &std::collections::BTreeMap<String, Class>,
    aliases: &BTreeMap<String, String>,
    names: &BTreeMap<String, String>,
    former: &[crate::config::PriorSavings],
) -> PairLeft {
    settle_transfer_pairs(&mut left);
    settle_groups(&mut left);

    let mut reasons: Vec<String> = Vec::new();
    let mut add = |r: String| {
        if !reasons.contains(&r) {
            reasons.push(r);
        }
    };
    let mut unmatched = false;
    let mut proved: Vec<usize> = Vec::new();
    for r in &left {
        // 1. A plain row of equal and opposite amount: the partner account
        //    first, then any counted account, then an excluded one.
        let hits: Vec<usize> = (0..txns.len())
            .filter(|&i| {
                let t = &txns[i];
                i != r.idx
                    && t.account != r.account
                    && t.cents == -r.cents
                    && days(t.date, r.date) <= PLAIN_DAYS
                    && (plain[i] || classes.get(&t.account) == Some(&Class::Excluded))
            })
            .collect();
        let rank = |i: usize| {
            if classes.get(&txns[i].account) == Some(&Class::Excluded) {
                2
            } else if txns[i].account == other_of(key, &r.account) {
                0
            } else {
                1
            }
        };
        let best = hits.iter().map(|&i| rank(i)).min();
        let hits: Vec<usize> = hits
            .into_iter()
            .filter(|&i| Some(rank(i)) == best)
            .collect();
        // Another left-over row that wants the same plain row makes it doubtful.
        let shared = |i: usize| {
            left.iter().any(|o| {
                o.idx != r.idx
                    && o.cents == r.cents
                    && days(txns[i].date, o.date) <= PLAIN_DAYS
                    && o.account == r.account
            })
        };
        match hits.as_slice() {
            [i] if !shared(*i) => {
                let t = &txns[*i];
                let excluded = classes.get(&t.account) == Some(&Class::Excluded);
                let target = crate::inbox::alias_target(aliases, &t.account);
                if excluded
                    && target
                        .as_deref()
                        .is_some_and(|t| same_account(t, other_of(key, &r.account), names))
                {
                    proved.push(r.idx);
                    continue;
                }
                // The other half left the owner's declared former savings
                // account: a move between own accounts, proved on both sides.
                // It must be the only row it could belong to, in any account.
                // A saved bank file of this account holds a copy of the row,
                // not a rival. Two such rows in one file, or copies on two
                // days, may be two deposits: leave it open.
                let one = || {
                    let mut rivals = 0;
                    let mut copies: BTreeMap<&str, usize> = BTreeMap::new();
                    let mut copy_days = std::collections::BTreeSet::new();
                    for o in txns
                        .iter()
                        .filter(|o| o.cents == r.cents && days(o.date, t.date) <= PLAIN_DAYS)
                    {
                        let bank = crate::inbox::alias_target(aliases, &o.account)
                            .unwrap_or_else(|| o.account.clone());
                        if o.account != r.account
                            && classes.get(&o.account) == Some(&Class::Excluded)
                            && same_account(&bank, &r.account, names)
                        {
                            *copies.entry(&o.account).or_default() += 1;
                            copy_days.insert(o.date);
                        } else {
                            rivals += 1;
                        }
                    }
                    rivals == 1 && copy_days.len() <= 1 && copies.values().all(|n| *n == 1)
                };
                if excluded
                    && former.iter().any(|f| {
                        f.sent(&t.account, t.date, t.cents)
                            && same_account(&f.from_account, &r.account, names)
                    })
                    && one()
                {
                    proved.push(r.idx);
                    continue;
                }
                add(if excluded {
                    format!(
                        "the other half is a row in {} (an excluded account, counted nowhere){}",
                        crate::duplicate_balance::export_label(&t.account, aliases),
                        alias_hint(&t.account, target.is_some(), key, &r.account)
                    )
                } else {
                    format!(
                        "the other half is a plain row in {} (counted as {})",
                        t.account,
                        if t.cents < 0 { "spending" } else { "income" }
                    )
                });
                continue;
            }
            [] => {}
            _ => {
                add("two possible partners".to_string());
                continue;
            }
        }
        // 2. A transfer row of the other side within 45 days that was not
        //    certain enough to settle.
        let cands = left
            .iter()
            .filter(|o| {
                o.account != r.account
                    && o.cents == -r.cents
                    && days(o.date, r.date) <= TRANSFER_DAYS
            })
            .count();
        if cands > 0 {
            add("two possible partners".to_string());
        } else {
            unmatched = true;
        }
    }
    let proved_cents: i64 = left
        .iter()
        .filter(|r| proved.contains(&r.idx))
        .map(|r| r.cents)
        .sum();
    left.retain(|r| !proved.contains(&r.idx));
    if unmatched {
        let sum: i64 = left.iter().map(|r| r.cents).sum();
        let both =
            left.iter().any(|r| r.account == key.0) && left.iter().any(|r| r.account == key.1);
        add(if both && sum != 0 {
            format!("amounts differ by {}", fmt_cents(sum.abs()))
        } else {
            "no other half in any account".to_string()
        });
    }
    PairLeft {
        rows: left.len(),
        idx: left.iter().map(|r| r.idx).collect(),
        months: months_of(left.iter().map(|r| &r.date)),
        reason: reasons.join(" and "),
        reasons,
        proved_cents,
    }
}

/// When a saved file has no declared alias, the one config line that would
/// make its rows the pair's other account's own: the pair's side whose name
/// holds every word of the file's name. Nothing when no side fits.
fn alias_hint(file: &str, declared: bool, key: &(String, String), account: &str) -> String {
    if declared {
        return String::new();
    }
    let words: Vec<String> = file
        .split(['-', '_', ' '])
        .take_while(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .map(str::to_lowercase)
        .collect();
    let side = other_of(key, account);
    let side_words: Vec<String> = side.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() || !words.iter().all(|w| side_words.contains(w)) {
        return String::new();
    }
    let pattern = format!("{}*", file.trim_end_matches(|c: char| c.is_ascii_digit()));
    format!("; add \"{pattern}\" = \"{side}\" under [moneywiz.export_aliases]")
}

/// Whether an alias target (the bank's name of an account) and a pair side
/// (the pair may use the MoneyWiz name) are one account: equal, or joined by
/// `[moneywiz.accounts]` (MoneyWiz name to export name), either way round.
fn same_account(target: &str, side: &str, names: &BTreeMap<String, String>) -> bool {
    target == side
        || names.get(side).is_some_and(|e| e == target)
        || names.get(target).is_some_and(|e| e == side)
}

fn other_of<'a>(key: &'a (String, String), account: &str) -> &'a str {
    if key.0 == account { &key.1 } else { &key.0 }
}

/// A transfer pair within 45 days settles when each row is the only candidate
/// of the other.
fn settle_transfer_pairs(left: &mut Vec<Left>) {
    let n = left.len();
    let cands: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            (0..n)
                .filter(|&j| {
                    j != i
                        && left[j].account != left[i].account
                        && left[j].cents == -left[i].cents
                        && days(left[j].date, left[i].date) <= TRANSFER_DAYS
                })
                .collect()
        })
        .collect();
    let mut drop = vec![false; n];
    for i in 0..n {
        if let [j] = cands[i][..]
            && cands[j] == [i]
        {
            drop[i] = true;
            drop[j] = true;
        }
    }
    let mut keep = drop.iter().map(|d| !d);
    left.retain(|_| keep.next().unwrap_or(true));
}

/// 2 to 4 rows on one side that sum to 1 to 3 rows on the other, within 10
/// days, settle when no other such group shares a row with them.
fn settle_groups(left: &mut Vec<Left>) {
    let n = left.len();
    if !(3..=GROUP_MAX_ROWS).contains(&n) {
        return;
    }
    let first = left.first().map(|r| r.account.clone()).unwrap_or_default();
    let mut found: Vec<u32> = Vec::new();
    for mask in 1u32..(1 << n) {
        let rows: Vec<&Left> = (0..n)
            .filter(|i| mask >> i & 1 == 1)
            .map(|i| &left[i])
            .collect();
        if rows.len() < 3 || rows.len() > 7 || rows.iter().map(|r| r.cents).sum::<i64>() != 0 {
            continue;
        }
        let a = rows.iter().filter(|r| r.account == first).count();
        let b = rows.len() - a;
        let sized = (2..=4).contains(&a) && (1..=3).contains(&b)
            || (2..=4).contains(&b) && (1..=3).contains(&a);
        let lo = rows.iter().map(|r| r.date).min();
        let hi = rows.iter().map(|r| r.date).max();
        if sized && lo.zip(hi).is_some_and(|(l, h)| days(h, l) <= GROUP_DAYS) {
            found.push(mask);
        }
    }
    let mut drop = 0u32;
    for &m in &found {
        if found.iter().all(|&o| o == m || o & m == 0) {
            drop |= m;
        }
    }
    let mut i = 0;
    left.retain(|_| {
        let keep = drop >> i & 1 == 0;
        i += 1;
        keep
    });
}

/// The owner's decision on one item, from `[statistics.accepted]`.
pub struct Accepted {
    pub day: String,
    pub reason: String,
    pub gap_cents: Option<i64>,
    pub rows: usize,
    pub months: Vec<String>,
}

/// Parses `"YYYY-MM-DD: gap=12.50 rows=3 months=2026-03,2026-04 reason"`. A
/// pair needs the gap, rows and months; a salary item needs rows and months.
/// A value that lacks one or cannot be read is an error naming what to write.
pub fn parse_accepted(key: &str, value: &str) -> Result<Accepted, String> {
    let pair = !key.starts_with("salary ");
    let shape = if pair {
        "YYYY-MM-DD: gap=12.50 rows=3 months=2026-03,2026-04 reason"
    } else {
        "YYYY-MM-DD: rows=4 months=2026-03,2026-05 reason"
    };
    let bad = |what: &str| format!("{what}; write \"{shape}\"");
    let (day, rest) = value.split_once(':').unwrap_or((value, ""));
    let day = day.trim();
    if NaiveDate::parse_from_str(day, "%Y-%m-%d").is_err() {
        return Err(bad("the day is not YYYY-MM-DD"));
    }
    let (mut gap_cents, mut rows, mut months) = (None, None, None);
    let mut why: Vec<&str> = Vec::new();
    for word in rest.split_whitespace() {
        if let Some(g) = word.strip_prefix("gap=") {
            gap_cents = Some(
                g.replace(',', "")
                    .parse::<f64>()
                    .map(|v| (v * 100.0).round() as i64)
                    .map_err(|_| bad("gap= is not a number"))?,
            );
        } else if let Some(r) = word.strip_prefix("rows=") {
            rows = Some(r.parse().map_err(|_| bad("rows= is not a whole number"))?);
        } else if let Some(m) = word.strip_prefix("months=") {
            let list: Vec<String> = m.split(',').map(str::to_string).collect();
            let ok = list
                .iter()
                .all(|x| NaiveDate::parse_from_str(&format!("{x}-01"), "%Y-%m-%d").is_ok());
            if !ok {
                return Err(bad("months= is not a list of YYYY-MM"));
            }
            months = Some(list);
        } else {
            why.push(word);
        }
    }
    if pair && gap_cents.is_none() {
        return Err(bad("gap= is missing"));
    }
    let rows = rows.ok_or_else(|| bad("rows= is missing"))?;
    let mut months = months.ok_or_else(|| bad("months= is missing"))?;
    months.sort();
    Ok(Accepted {
        day: day.to_string(),
        reason: why.join(" "),
        gap_cents,
        rows,
        months,
    })
}

impl Accepted {
    /// Whether the stored numbers and months equal the data's.
    pub fn holds(&self, gap_cents: Option<i64>, rows: usize, months: &[String]) -> bool {
        self.rows == rows && self.gap_cents == gap_cents && self.months == months
    }

    pub fn note(&self) -> String {
        if self.reason.is_empty() {
            format!("accepted {}", self.day)
        } else {
            format!("accepted {}: {}", self.day, self.reason)
        }
    }
}

/// The accepted items of a config that matched an item in the data, so the
/// rest can be reported as stale.
pub fn stale_keys(accepted: &BTreeMap<String, String>, matched: &BTreeSet<String>) -> Vec<String> {
    accepted
        .keys()
        .filter(|k| !matched.contains(*k))
        .cloned()
        .collect()
}
