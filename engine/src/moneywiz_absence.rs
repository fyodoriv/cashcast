//! "The bank has no such row": true only when the account's own files cover the
//! day and hold no bank row that could be this one.
//!
//! No file for a day is no proof of anything, so a recommendation that deletes
//! a row or moves a link rests on this set and never on a missing match alone.

use std::collections::{HashMap, HashSet};

use chrono::{Duration, NaiveDate};

use crate::export::Statement;
use crate::inbox::Inbox;
use crate::moneywiz::{MOVE_DAYS, Plan, Store};

/// The most days between two statements that carry their balance over: a
/// weekend or a holiday. A longer break is a month no file holds.
const CARRY_DAYS: i64 = 3;

/// The spans of days the files of one export account hold, merged. `rows`:
/// (file, day). A file's span runs from its first to its last row. Two
/// statements that carry their balance over join only across a short break:
/// equal balances months apart prove nothing about the months between.
fn covered_days(
    rows: impl Iterator<Item = (usize, NaiveDate)>,
    statements: &[&Statement],
) -> Vec<(NaiveDate, NaiveDate)> {
    let mut files: HashMap<usize, (NaiveDate, NaiveDate)> = HashMap::new();
    for (file, date) in rows {
        let span = files.entry(file).or_insert((date, date));
        *span = (span.0.min(date), span.1.max(date));
    }
    let mut spans: Vec<(NaiveDate, NaiveDate)> = files.into_values().collect();
    spans.extend(statements.iter().map(|s| (s.start, s.end)));
    let mut ordered = statements.to_vec();
    ordered.sort_by_key(|s| (s.start, s.end));
    spans.extend(
        ordered
            .windows(2)
            .filter(|w| {
                w[1].opening == w[0].closing && (w[1].start - w[0].end).num_days() <= CARRY_DAYS
            })
            .map(|w| (w[0].end, w[1].start)),
    );
    spans.sort();
    let mut merged: Vec<(NaiveDate, NaiveDate)> = Vec::new();
    for (from, to) in spans {
        match merged.last_mut() {
            Some(last) if from <= last.1 + Duration::days(1) => last.1 = last.1.max(to),
            _ => merged.push((from, to)),
        }
    }
    merged
}

/// A bank row of one amount: its day and the MoneyWiz row it went to.
type BankRow = (NaiveDate, Option<i64>);

/// True when the files cover every day the bank could have posted the row
/// `pk`, and each bank row of its amount there went to another MoneyWiz row.
fn absent(spans: &[(NaiveDate, NaiveDate)], bank: &[BankRow], pk: i64, date: NaiveDate) -> bool {
    let slack = Duration::days(MOVE_DAYS);
    spans
        .iter()
        .any(|(from, to)| *from <= date - slack && date + slack <= *to)
        && !bank.iter().any(|(day, taken)| {
            (*day - date).num_days().abs() <= MOVE_DAYS && taken.is_none_or(|t| t == pk)
        })
}

/// MoneyWiz rows that the bank files show to be missing from their account.
pub fn absent_rows(store: &Store, inbox: &Inbox, plan: &Plan) -> HashSet<i64> {
    let mut out = HashSet::new();
    // A row the sync matched is there, whatever its cents or day: another
    // amount (`fix`), a later posting, or a statement standing in for a month.
    let present: HashSet<i64> = plan
        .accounts
        .iter()
        .flat_map(|ap| {
            let paired = ap.pairs.iter().chain(&ap.fix).map(|&(pk, _)| pk);
            paired
                .chain(ap.matched_mw.iter().copied())
                .chain(ap.stood_in.iter().copied())
        })
        .collect();
    for ap in &plan.accounts {
        if ap.note.as_deref().is_some_and(|n| n.starts_with("skipped")) {
            continue;
        }
        let account = &ap.export_account;
        let theirs = || {
            inbox
                .txns
                .iter()
                .enumerate()
                .filter(|(_, b)| b.account == *account)
        };
        let spans = covered_days(
            theirs().map(|(_, b)| (b.file, b.date)),
            &crate::moneywiz_diagnose::statements(inbox, account),
        );
        // Which MoneyWiz row each bank row went to.
        let taken: HashMap<usize, i64> = ap
            .pairs
            .iter()
            .chain(&ap.fix)
            .map(|&(pk, i)| (i, pk))
            .collect();
        let mut bank: HashMap<i64, Vec<BankRow>> = HashMap::new();
        for (i, b) in theirs() {
            bank.entry(b.cents)
                .or_default()
                .push((b.date, taken.get(&i).copied()));
        }
        out.extend(
            store
                .txns
                .iter()
                .filter(|t| t.account == ap.mw && !present.contains(&t.pk))
                .filter(|t| {
                    let same = bank.get(&t.cents).map_or(&[][..], Vec::as_slice);
                    absent(&spans, same, t.pk, t.date)
                })
                .map(|t| t.pk),
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(d: &str) -> NaiveDate {
        d.parse().unwrap()
    }

    fn statement(start: &str, end: &str, opening: i64, closing: i64) -> Statement {
        Statement {
            account: "CANARY".into(),
            start: day(start),
            end: day(end),
            opening,
            closing,
        }
    }

    #[test]
    fn a_day_no_file_covers_is_never_called_absent() {
        let rows = [(0, day("2026-03-01")), (0, day("2026-03-31"))];
        let spans = covered_days(rows.into_iter(), &[]);
        assert!(absent(&spans, &[], 1, day("2026-03-15")));
        // Past the file, or so close to its end that the bank may post later.
        assert!(!absent(&spans, &[], 1, day("2026-05-15")));
        assert!(!absent(&spans, &[], 1, day("2026-03-30")));
        assert!(!absent(&[], &[], 1, day("2026-03-15")));
    }

    #[test]
    fn a_bank_row_that_could_be_this_one_is_not_absence() {
        let spans = [(day("2026-03-01"), day("2026-03-31"))];
        let free = [(day("2026-03-16"), None)];
        let other = [(day("2026-03-16"), Some(2))];
        let mine = [(day("2026-03-16"), Some(1))];
        assert!(!absent(&spans, &free, 1, day("2026-03-15")));
        assert!(!absent(&spans, &mine, 1, day("2026-03-15")));
        assert!(absent(&spans, &other, 1, day("2026-03-15")));
    }

    #[test]
    fn equal_balances_months_apart_do_not_cover_the_months_between() {
        let march = statement("2026-03-01", "2026-03-31", 500, 700);
        let august = statement("2026-08-01", "2026-08-31", 700, 700);
        let spans = covered_days(std::iter::empty(), &[&march, &august]);
        assert_eq!(spans.len(), 2, "{spans:?}");
        assert!(!absent(&spans, &[], 1, day("2026-05-15")));
    }

    #[test]
    fn statements_that_carry_their_balance_over_leave_no_hole() {
        let first = statement("2026-01-01", "2026-01-30", 0, 500);
        let next = statement("2026-02-02", "2026-02-28", 500, 700);
        let gap = statement("2026-04-01", "2026-04-30", 900, 900);
        let spans = covered_days(std::iter::empty(), &[&first, &next, &gap]);
        assert_eq!(
            spans,
            [
                (day("2026-01-01"), day("2026-02-28")),
                (day("2026-04-01"), day("2026-04-30"))
            ]
        );
    }
}
