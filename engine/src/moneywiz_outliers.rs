//! Rules that settle outlier rows and accounts outside net worth for
//! `moneywiz history --check`, so the owner is asked only when a real
//! decision is left.
//!
//! A rule acts only when exactly one answer fits and bank data backs it.
//! Any doubt holds the row with a plain reason (a fixed sentence: no amount,
//! payee or account name), which the page shows as the "exception explained".
//! The rules read rows and never write: the check stays read-only.
//!
//! Two words keep apart two questions the page used to mix:
//! - **net worth** answers "what do I own". MoneyWiz's "Include in Net Worth"
//!   switch decides it.
//! - **earned and spent** answers "what did money do". Every counted row is in
//!   it, whatever its account's switch says, unless the account is in
//!   `[moneywiz.not_tracked]`.

use std::collections::{HashMap, HashSet};

use chrono::{Datelike, NaiveDate};

use crate::moneywiz::{MwTxn, Store, reads_like_transfer};

/// A payee needs at least this many other rows to be "usual" in a category.
pub const USUAL_MIN_ROWS: usize = 3;
/// ...and at least this share of them (in fifths: 4 of 5) in that category.
const USUAL_SHARE_FIFTHS: usize = 4;
/// A yearly bill has this many earlier years, each near the same day.
pub const YEARLY_MIN_YEARS: usize = 2;
/// A yearly bill's earlier rows are within this many days of the same day.
const YEARLY_DAY_WINDOW: i64 = 31;
/// Two rows with the same amount in one account this close are a possible duplicate.
pub const DUPLICATE_DAYS: i64 = 3;
/// An equal and opposite row in another account this close is a possible own move.
pub const OWN_MOVE_DAYS: i64 = 5;
/// An account with a row this recently is in use.
pub const RECENT_DAYS: i64 = 180;

/// An equal and opposite row is a possible own move when the amounts differ
/// by at most this many cents or this share (the larger): a transfer fee.
pub const FEE_CENTS: i64 = 500;
/// ...or this share of the amount, in thousandths (0.5 %).
pub const FEE_PER_MILLE: i64 = 5;

/// A month is an outlier at this many times the median month: the limit that
/// FLAGS a row. It never moves, so no row leaves the list without evidence.
pub const MONTH_TIMES: f64 = 8.0;
/// The stricter limit for a lumpy category (travel, tax), which is big by
/// nature: 16 times. A flagged row under the strict limits may be explained
/// when a bank row and a payee with history back it (`R_BELOW_LIMIT`).
pub const MONTH_TIMES_LUMPY: f64 = 16.0;
/// ...and at least this big (home cents).
pub const MONTH_MIN_CENTS: i64 = 50_000;
/// The strict limit reads a median month under this as this, so a category
/// with a tiny median does not count every ordinary purchase as large.
pub const MEDIAN_FLOOR_CENTS: i64 = 10_000;
/// A single row is an outlier when it is at least this big...
pub const ROW_MIN_CENTS: i64 = 100_000;
/// ...in a category-year of at least this many rows.
pub const ROW_MIN_YEAR_ROWS: usize = 3;

/// Words in a top-level category name that mark a lumpy category.
const LUMPY_WORDS: &[&str] = &[
    "travel", "trip", "vacation", "holiday", "flight", "tax", "taxes",
];

pub const R_USUAL: &str = "this payee is usually in this category (3 or more other rows, at least 4 in 5 here) and a bank row backs it";
pub const R_YEARLY: &str = "a yearly bill: this payee has the same category near the same day in 2 or more earlier years, and a bank row backs it";
pub const R_NO_BANK: &str = "no bank row backs it: it is a hand entry";
pub const R_NO_PAYEE: &str =
    "the row text names no payee (only generic bank words), so there is nothing to compare";
pub const R_BELOW_LIMIT: &str = "under the stricter limit for this kind of category (travel, tax or a small median month), the payee has other rows here, and a bank row backs it";
pub const R_DUPLICATE: &str =
    "possible duplicate: the same amount in the same account within 3 days";
pub const R_OWN_MOVE: &str =
    "possible own move: an opposite amount in another account within 5 days (a small fee allowed)";
pub const R_TRANSFER_TEXT: &str = "the row text reads like a move between accounts";
pub const R_LISTED: &str = "another check already asks about this row";
pub const R_NEW_PAYEE: &str = "new payee: no other row has it";
pub const R_FEW: &str = "few earlier rows: this payee has fewer than 3 other rows";
pub const R_OTHER_CATEGORY: &str =
    "this payee is often in another category, so one answer does not fit";

pub const A_DECLARED: &str =
    "declared not in use in [moneywiz.out_of_scope]: its past rows stay counted";
pub const A_OLD: &str =
    "no row in the last 180 days and no note: an old account, its past rows stay counted";
pub const A_DECLARED_BUT_USED: &str = "declared not in use, yet it has a row in the last 180 days";
pub const A_OLD_BALANCE: &str = "old account that still has a balance";
pub const A_RECENT: &str = "rows in the last 180 days and no note that says it is not in use";
pub const A_EXPECTED: &str =
    "a cash, loan, investment or asset account: expected outside net worth";

/// What a rule decided about one row or account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// One answer fits and bank data backs it: no question.
    Explained(&'static str),
    /// A doubt is left: ask, and say why.
    Held(&'static str),
}

impl Verdict {
    pub fn reason(&self) -> &'static str {
        match self {
            Verdict::Explained(r) | Verdict::Held(r) => r,
        }
    }
    pub fn is_explained(&self) -> bool {
        matches!(self, Verdict::Explained(_))
    }
}

/// A category is lumpy when its top-level name says travel or tax.
pub fn is_lumpy(top: &str) -> bool {
    top.to_lowercase()
        .split(|c: char| !c.is_alphabetic())
        .any(|w| LUMPY_WORDS.contains(&w))
}

/// True when a month's spending in one category is an outlier month, and the
/// row is at least a fifth of it. `median` is that category's median month.
/// This is the limit that flags a row.
pub fn month_outlier(month: i64, median: i64, row_cents: i64) -> bool {
    month >= MONTH_MIN_CENTS
        && (month as f64) >= MONTH_TIMES * (median as f64)
        && row_cents * 5 >= month
}

/// The stricter month limit: a median under the floor reads as the floor, and
/// a lumpy category needs 16 times. Used only as a reason to explain.
pub fn month_outlier_strict(top: &str, month: i64, median: i64, row_cents: i64) -> bool {
    let times = if is_lumpy(top) {
        MONTH_TIMES_LUMPY
    } else {
        MONTH_TIMES
    };
    let base = median.max(MEDIAN_FLOOR_CENTS);
    month >= MONTH_MIN_CENTS && (month as f64) >= times * (base as f64) && row_cents * 5 >= month
}

/// True when one row is an outlier of its category-year: more than half of it,
/// big, in a year of 3+ rows. This is the limit that flags a row.
pub fn row_outlier(row_cents: i64, year_total: i64, year_rows: usize) -> bool {
    year_rows >= ROW_MIN_YEAR_ROWS && row_cents >= ROW_MIN_CENTS && row_cents * 2 > year_total
}

/// The stricter row limit: over three quarters in a lumpy category.
pub fn row_outlier_strict(top: &str, row_cents: i64, year_total: i64, year_rows: usize) -> bool {
    let over = if is_lumpy(top) {
        row_cents * 4 > year_total * 3
    } else {
        row_cents * 2 > year_total
    };
    year_rows >= ROW_MIN_YEAR_ROWS && row_cents >= ROW_MIN_CENTS && over
}

/// Words that are generic alone but can be one word of a real name ("Mobile
/// Klinik", "Point Roberts Cafe"): kept in a key, yet a key of only these
/// names no payee.
const SOFT_WORDS: &[&str] = &["auto", "point", "mobile", "cash"];

/// Words every bank statement has: they name no payee.
const GENERIC_WORDS: &[&str] = &[
    "interac",
    "pymt",
    "tfr",
    "trf",
    "transfer",
    "etransfer",
    "e-transfer",
    "payment",
    "pmt",
    "thank",
    "you",
    "pre",
    "authorized",
    "preauthorized",
    "debit",
    "credit",
    "purchase",
    "online",
    "bill",
    "visa",
    "mastercard",
    "card",
    "sale",
    "pos",
    "deposit",
    "withdrawal",
    "atm",
    "fee",
    "from",
    "banking",
    "bank",
    "the",
    "and",
    "for",
    "send",
    "sent",
    "received",
    "wire",
    "misc",
    "recurring",
    "autopay",
    "cheque",
    "check",
    "refund",
    "return",
    "reversal",
];

/// The first two words (3+ letters, not generic bank words) of a payee text,
/// lowercase: the same shop with another store number or city code has the
/// same key. Empty: the text names no payee.
pub fn payee_key(text: &str) -> String {
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= 3 && !GENERIC_WORDS.contains(w))
        .take(2)
        .collect();
    if words.iter().all(|w| SOFT_WORDS.contains(w)) {
        return String::new();
    }
    words.join(" ")
}

/// The rows that tell whether a large row is usual, built once per check.
pub struct Evidence<'a> {
    /// Rows that may vote that a payee is usual in a category, by payee key.
    by_payee: HashMap<String, Vec<&'a MwTxn>>,
    /// Rows that may vouch for a yearly bill: the voters plus the large rows
    /// this check flags, since a yearly bill needs earlier large rows.
    by_payee_yearly: HashMap<String, Vec<&'a MwTxn>>,
    /// Every row by amount, for the duplicate check.
    by_cents: HashMap<i64, Vec<&'a MwTxn>>,
    /// Every row by date, for the own-move check.
    by_date: Vec<&'a MwTxn>,
}

impl<'a> Evidence<'a> {
    /// `voters`: the rows that may vote. A voter is bank-backed, counted as
    /// spending (so the same sign, not a transfer, loan, refund or a row in an
    /// untracked account), not listed in another check group and not worded
    /// like a transfer. A wrong row never makes another row look usual.
    pub fn new(store: &'a Store, voters: &HashSet<i64>) -> Self {
        Self::with_yearly(store, voters, voters)
    }

    /// Like `new`, with `yearly` (a superset of `voters`) for the yearly-bill
    /// rule only: the rows this check flags must not vouch for each other,
    /// yet an earlier large row is what makes a bill yearly.
    pub fn with_yearly(store: &'a Store, voters: &HashSet<i64>, yearly: &HashSet<i64>) -> Self {
        let mut by_payee: HashMap<String, Vec<&MwTxn>> = HashMap::new();
        let mut by_payee_yearly: HashMap<String, Vec<&MwTxn>> = HashMap::new();
        let mut by_cents: HashMap<i64, Vec<&MwTxn>> = HashMap::new();
        let mut by_date: Vec<&MwTxn> = Vec::new();
        for t in store.txns.iter().filter(|t| !t.is_correction()) {
            let key = payee_key(&t.text);
            if !key.is_empty() && !t.category.is_empty() && !reads_like_transfer(t) {
                if voters.contains(&t.pk) {
                    by_payee.entry(key.clone()).or_default().push(t);
                }
                if yearly.contains(&t.pk) {
                    by_payee_yearly.entry(key).or_default().push(t);
                }
            }
            if t.cents != 0 {
                by_cents.entry(t.cents).or_default().push(t);
                by_date.push(t);
            }
        }
        by_date.sort_by_key(|t| t.date);
        Evidence {
            by_payee,
            by_payee_yearly,
            by_cents,
            by_date,
        }
    }

    /// True when another account has an opposite amount within `OWN_MOVE_DAYS`
    /// whose size differs by at most `FEE_CENTS` or `FEE_PER_MILLE` (the larger).
    fn possible_own_move(&self, t: &MwTxn) -> bool {
        let slack = FEE_CENTS.max(t.cents.abs() * FEE_PER_MILLE / 1000);
        let from = t.date - chrono::Duration::days(OWN_MOVE_DAYS);
        let start = self.by_date.partition_point(|o| o.date < from);
        self.by_date[start..]
            .iter()
            .take_while(|o| (o.date - t.date).num_days() <= OWN_MOVE_DAYS)
            .any(|o| {
                o.account != t.account
                    && (o.cents > 0) != (t.cents > 0)
                    && (o.cents.abs() - t.cents.abs()).abs() <= slack
            })
    }

    /// Decides one large spending row of top-level category `top`.
    /// `bank_backed`: the rows a bank file or statement backs (None: unknown).
    /// `listed`: another check group already lists the row.
    /// `below_strict`: the row is under the stricter limits (a lumpy category
    /// or a small median month), which may explain it, but only with a bank
    /// row and a payee that has other rows in this category.
    pub fn judge(
        &self,
        t: &MwTxn,
        top: &str,
        bank_backed: Option<&HashSet<i64>>,
        listed: bool,
        below_strict: bool,
    ) -> Verdict {
        if listed {
            return Verdict::Held(R_LISTED);
        }
        if !bank_backed.is_some_and(|b| b.contains(&t.pk)) {
            return Verdict::Held(R_NO_BANK);
        }
        if reads_like_transfer(t) {
            return Verdict::Held(R_TRANSFER_TEXT);
        }
        let key = payee_key(&t.text);
        if key.is_empty() {
            return Verdict::Held(R_NO_PAYEE);
        }
        let near = |o: &MwTxn, days: i64| (o.date - t.date).num_days().abs() <= days;
        if self.by_cents.get(&t.cents).is_some_and(|v| {
            v.iter()
                .any(|o| o.pk != t.pk && o.account == t.account && near(o, DUPLICATE_DAYS))
        }) {
            return Verdict::Held(R_DUPLICATE);
        }
        if self.possible_own_move(t) {
            return Verdict::Held(R_OWN_MOVE);
        }
        let others: Vec<&&MwTxn> = self
            .by_payee
            .get(&key)
            .map(|v| v.iter().filter(|o| o.pk != t.pk).collect())
            .unwrap_or_default();
        let same: Vec<&&&MwTxn> = others
            .iter()
            .filter(|o| o.category.first().map(String::as_str) == Some(top))
            .collect();
        if others.len() >= USUAL_MIN_ROWS && same.len() * 5 >= others.len() * USUAL_SHARE_FIFTHS {
            return Verdict::Explained(R_USUAL);
        }
        let earlier_large = self
            .by_payee_yearly
            .get(&key)
            .into_iter()
            .flatten()
            .filter(|o| o.pk != t.pk && o.category.first().map(String::as_str) == Some(top));
        if yearly(t, earlier_large.copied()) {
            return Verdict::Explained(R_YEARLY);
        }
        // Enough rows of the payee, or one of a similar size (half to double).
        let alike = same.iter().any(|o| {
            let ratio = o.cents as f64 / t.cents as f64;
            (0.5..=2.0).contains(&ratio)
        });
        if below_strict && (same.len() >= USUAL_MIN_ROWS || alike) {
            return Verdict::Explained(R_BELOW_LIMIT);
        }
        Verdict::Held(match others.len() {
            0 => R_NEW_PAYEE,
            n if n < USUAL_MIN_ROWS => R_FEW,
            _ => R_OTHER_CATEGORY,
        })
    }
}

/// True when `same` holds a row in each of `YEARLY_MIN_YEARS` other years,
/// within a month of this row's day of the year and within half to double its
/// amount.
fn yearly<'a>(t: &MwTxn, same: impl Iterator<Item = &'a MwTxn>) -> bool {
    let mut years: HashSet<i32> = HashSet::new();
    for o in same {
        if o.date.year() == t.date.year() || o.cents == 0 {
            continue;
        }
        let ratio = o.cents as f64 / t.cents as f64;
        if !(0.5..=2.0).contains(&ratio) {
            continue;
        }
        // The same day in the other row's year; Feb 29 falls back a day.
        let anchor = NaiveDate::from_ymd_opt(o.date.year(), t.date.month(), t.date.day())
            .or_else(|| NaiveDate::from_ymd_opt(o.date.year(), t.date.month(), t.date.day() - 1));
        if anchor.is_some_and(|a| (o.date - a).num_days().abs() <= YEARLY_DAY_WINDOW) {
            years.insert(o.date.year());
        }
    }
    years.len() >= YEARLY_MIN_YEARS
}

/// True when an `[moneywiz.out_of_scope]` reason declares the account not in
/// use ("not in use: MoneyWiz is the record") or closed.
pub fn declared_not_in_use(note: &str) -> bool {
    let n = note.trim().to_lowercase();
    n.starts_with("not in use") || n.starts_with("closed")
}

/// Decides one bank or card account outside net worth. `note`: its
/// `[moneywiz.out_of_scope]` reason. `last_row`: its latest row of any kind.
/// `balance`: its balance in cents. An old account with no note is explained
/// only when the balance is 0: money still in it is a real question.
pub fn judge_account(
    note: Option<&str>,
    last_row: Option<NaiveDate>,
    today: NaiveDate,
    balance: i64,
) -> Verdict {
    let recent = last_row.is_some_and(|d| (today - d).num_days() <= RECENT_DAYS);
    match (note.is_some_and(declared_not_in_use), recent) {
        (true, false) => Verdict::Explained(A_DECLARED),
        (true, true) => Verdict::Held(A_DECLARED_BUT_USED),
        (false, false) if balance == 0 => Verdict::Explained(A_OLD),
        (false, false) => Verdict::Held(A_OLD_BALANCE),
        (false, true) => Verdict::Held(A_RECENT),
    }
}

/// Counts per reason, in first-seen order of the reason's text.
#[derive(Default, Clone, Debug)]
pub struct ReasonCounts {
    counts: std::collections::BTreeMap<(&'static str, bool), usize>,
}

impl ReasonCounts {
    pub fn add(&mut self, v: Verdict, n: usize) {
        *self
            .counts
            .entry((v.reason(), v.is_explained()))
            .or_default() += n;
    }
    /// (reason, explained, count), explained first, then by reason.
    pub fn list(&self) -> Vec<(&'static str, bool, usize)> {
        let mut v: Vec<_> = self.counts.iter().map(|((r, e), n)| (*r, *e, *n)).collect();
        v.sort_by_key(|(r, e, _)| (!*e, *r));
        v
    }
}

/// The counts-only table of reasons, for `render_check`.
pub fn render_reasons(title: &str, list: &[(&'static str, bool, usize)]) -> String {
    if list.is_empty() {
        return String::new();
    }
    let mut out = format!("\n{title}\n\n| Reason | Rows | Status |\n|---|---:|---|\n");
    for (r, explained, n) in list {
        out.push_str(&format!(
            "| {r} | {n} | {} |\n",
            if *explained {
                "explained"
            } else {
                "held: needs a decision"
            }
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payee_key_ignores_numbers_and_short_words() {
        assert_eq!(
            payee_key("CANARYSHOP #1234 TORONTO ON"),
            "canaryshop toronto"
        );
        assert_eq!(payee_key("12 34"), "");
    }

    #[test]
    fn lumpy_words_are_whole_words() {
        assert!(is_lumpy("Travel"));
        assert!(is_lumpy("Income Tax"));
        assert!(!is_lumpy("Taxi"));
    }
}
