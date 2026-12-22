//! `moneywiz edit --fixes`, rule 2: two plain rows that are one move between
//! the owner's accounts become one transfer when bank evidence proves it.
//!
//! Evidence, all of it: a withdrawal and a deposit in two accounts of the
//! owner, the same currency, equal amounts, at most `MOVE_DAYS` apart; each is
//! the other's only candidate (any row of any other account that could
//! equal it counts, linked legs too); both equal their own bank row, within
//! `MOVE_DAYS`; neither account is a gift or untracked account; no other fix
//! changes either row. A category the owner chose by hand holds the pair: it
//! is then a strong suggestion (both rows named for the page), never a write.
//! A category the bank file gave, cashcast guessed when it added the row, or
//! none at all does not hold it: a transfer has no category.
//!
//! A pair that differs by a small fee (the outgoing row is larger by at most
//! `FEE_CENTS`) is never written: the writer cannot add the fee row, and a
//! join would drop the gap from the totals. It is held with the reason
//! "transfer with a fee" and suggested to the owner, with the fee.
//!
//! The writer op is `to_transfers` with the withdrawal as `from_gid`: each
//! side keeps its own day, payee, notes and ids. A second run finds no plain
//! pair, so it changes nothing.

use std::collections::{BTreeMap, HashSet};

use crate::moneywiz::{ADDED_MEMO, MOVE_DAYS, MwTxn, Plan, Store, guessed_category};
use crate::moneywiz_auto_settle::Evidence;
use crate::moneywiz_edit::{ToTransfer, WriterPlan, dollars};

/// The most a transfer fee may be, in cents, for the fee suggestion.
pub const FEE_CENTS: i64 = 200;

/// What the rule needs beyond `Evidence`.
#[derive(Default)]
pub struct PairEvidence {
    /// Rows whose own bank row carries a Transfer mark.
    pub marked: HashSet<i64>,
}

impl PairEvidence {
    pub fn from_plan(bank: &[crate::export::Txn], plan: &Plan, store: &Store) -> Self {
        let mut marked = HashSet::new();
        for ap in &plan.accounts {
            for &(pk, i) in &ap.pairs {
                if bank.get(i).is_some_and(|b| !b.transfer.is_empty())
                    && store.txns.iter().any(|t| t.pk == pk)
                {
                    marked.insert(pk);
                }
            }
        }
        PairEvidence { marked }
    }
}

/// Two plain rows to join: money out, money in.
pub struct PairJoin<'a> {
    pub out: &'a MwTxn,
    pub inn: &'a MwTxn,
    /// How many of the two rows carried a category the join drops.
    pub dropped: usize,
}

/// A pair the owner decides, with both rows (by pk) for the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub out_pk: i64,
    pub inn_pk: i64,
    /// Why the rule did not write it, in plain words.
    pub reason: String,
    /// The fee in cents when the outgoing row is larger.
    pub fee_cents: Option<i64>,
}

#[derive(Default)]
pub struct Paired<'a> {
    pub joins: Vec<PairJoin<'a>>,
    pub held: BTreeMap<&'static str, usize>,
    pub suggestions: Vec<Suggestion>,
}

const R_HAND: &str = "a category you chose by hand";
const R_FEE: &str = "transfer with a fee";

fn same_category(a: &[String], b: &[String]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// The row's category is the bank file's, cashcast's guess at the time it
/// added the row, a top-level Return or Refund, or none.
fn not_by_hand(t: &MwTxn, bank_category: &[String]) -> bool {
    if t.category.is_empty() || same_category(&t.category, bank_category) {
        return true;
    }
    if let [c] = t.category.as_slice()
        && ["return", "refund"].contains(&c.to_lowercase().as_str())
    {
        return true;
    }
    t.memo.starts_with(ADDED_MEMO)
        && guessed_category(t).is_some_and(|g| {
            t.category
                .first()
                .is_some_and(|c| c.eq_ignore_ascii_case(g))
        })
}

fn eligible(store: &Store, ev: &Evidence, t: &MwTxn) -> bool {
    crate::moneywiz::plain_mw_row(t)
        && !t.pending
        && ev.backed.contains_key(&t.pk)
        && store.account(t.account).is_some()
        && !t
            .category
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
}

/// Rule 2 over a store.
pub fn pairs<'a>(store: &'a Store, ev: &Evidence, pe: &PairEvidence) -> Paired<'a> {
    let mut out = Paired::default();
    let near = |a: &MwTxn, b: &MwTxn| (a.date - b.date).num_days().abs() <= MOVE_DAYS;
    // Rows of any kind in another account within `range` cents of `base`.
    let others = |t: &MwTxn, lo: i64, hi: i64| -> Vec<&'a MwTxn> {
        store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && (lo..=hi).contains(&r.cents)
                    && !r.is_correction()
                    && near(r, t)
            })
            .collect()
    };
    let mut used: HashSet<i64> = HashSet::new();
    for w in store.txns.iter().filter(|t| t.cents < 0 && eligible(store, ev, t)) {
        let equal = others(w, -w.cents, -w.cents);
        let fee = others(w, -w.cents - FEE_CENTS, -w.cents - 1);
        let mut hold = |why: &'static str| *out.held.entry(why).or_default() += 1;
        match (equal.as_slice(), fee.as_slice()) {
            ([], []) => continue,
            ([], _) if !w.gid.is_empty() => {
                // A gap: only a plain deposit that has the same single answer.
                let [d] = fee.as_slice() else {
                    hold("two or more rows could be the other half");
                    continue;
                };
                let back = others(d, -d.cents - FEE_CENTS, -d.cents - 1)
                    .into_iter()
                    .filter(|r| r.cents < 0 && r.cents < -d.cents)
                    .collect::<Vec<_>>();
                let same_cur = store.account(w.account).map(|a| &a.currency)
                    == store.account(d.account).map(|a| &a.currency);
                let backed = eligible(store, ev, d) && !ev.barred.contains(&d.account);
                let supports = ev.backed.contains_key(&w.pk)
                    && (crate::moneywiz::reads_like_transfer(w)
                        || crate::moneywiz::reads_like_transfer(d)
                        || pe.marked.contains(&w.pk)
                        || pe.marked.contains(&d.pk));
                if d.cents > 0
                    && back.len() == 1
                    && back[0].pk == w.pk
                    && same_cur
                    && backed
                    && supports
                    && !ev.barred.contains(&w.account)
                {
                    hold(R_FEE);
                    out.suggestions.push(Suggestion {
                        out_pk: w.pk,
                        inn_pk: d.pk,
                        reason: R_FEE.into(),
                        fee_cents: Some(-w.cents - d.cents),
                    });
                }
                continue;
            }
            ([d], _) => {
                let d = *d;
                if d.cents < 0 || used.contains(&w.pk) || used.contains(&d.pk) {
                    continue;
                }
                let back = others(d, -d.cents, -d.cents);
                if back.len() != 1 || back[0].pk != w.pk || !fee.is_empty() {
                    hold("two or more rows could be the other half");
                } else if ev.barred.contains(&w.account) || ev.barred.contains(&d.account) {
                    hold("an account is a gift or untracked account");
                } else if !eligible(store, ev, d) || !ev.backed.contains_key(&w.pk) {
                    hold("a row has no equal bank row, or is not a plain row");
                } else if w.gid.is_empty()
                    || d.gid.is_empty()
                    || ev.taken.contains(&w.gid)
                    || ev.taken.contains(&d.gid)
                {
                    hold("another fix already changes a row");
                } else if store.account(w.account).map(|a| &a.currency)
                    != store.account(d.account).map(|a| &a.currency)
                {
                    hold("the accounts hold different currencies");
                } else if !(not_by_hand(w, &ev.backed[&w.pk]) && not_by_hand(d, &ev.backed[&d.pk]))
                {
                    hold(R_HAND);
                    out.suggestions.push(Suggestion {
                        out_pk: w.pk,
                        inn_pk: d.pk,
                        reason: format!(
                            "equal rows in two of your accounts, each backed by its bank row, one candidate each way; {R_HAND}: your click decides"
                        ),
                        fee_cents: None,
                    });
                } else {
                    used.insert(w.pk);
                    used.insert(d.pk);
                    let dropped = usize::from(!w.category.is_empty())
                        + usize::from(!d.category.is_empty());
                    out.joins.push(PairJoin {
                        out: w,
                        inn: d,
                        dropped,
                    });
                }
            }
            _ => hold("two or more rows could be the other half"),
        }
    }
    out
}

/// For the page: why two candidate rows are a strong suggestion, or None.
/// Both rows are bank-backed, equal and opposite, in one currency, at most
/// `MOVE_DAYS` apart, and each is the other's only candidate. The page shows
/// it as `FixRow::suggested` = "transfer" with this text as `why`, and the
/// partner row in `matched`, so one click settles it. No amounts or names.
pub fn strong_suggestion(
    store: &Store,
    backed: &HashSet<i64>,
    barred: &HashSet<i64>,
    out: &MwTxn,
    inn: &MwTxn,
) -> Option<String> {
    let near = |a: &MwTxn, b: &MwTxn| (a.date - b.date).num_days().abs() <= MOVE_DAYS;
    let only = |t: &MwTxn, other: &MwTxn| {
        let mut found = store.txns.iter().filter(|r| {
            r.account != t.account && r.cents == -t.cents && !r.is_correction() && near(r, t)
        });
        found.next().is_some_and(|r| r.pk == other.pk) && found.next().is_none()
    };
    let cur = |t: &MwTxn| store.account(t.account).map(|a| a.currency.clone());
    (out.cents == -inn.cents
        && out.cents < 0
        && backed.contains(&out.pk)
        && backed.contains(&inn.pk)
        && !barred.contains(&out.account)
        && !barred.contains(&inn.account)
        && cur(out) == cur(inn)
        && near(out, inn)
        && only(out, inn)
        && only(inn, out))
    .then(|| {
        "equal rows in two of your accounts, each backed by its bank row, one candidate each way: a transfer. Your category holds it, so your click decides"
            .to_string()
    })
}

/// Adds each join to the writer plan (`to_transfers`, the withdrawal as
/// `from_gid`) and returns the preview lines: counts and reasons only.
pub fn apply(store: &Store, paired: &Paired, plan: &mut WriterPlan) -> Vec<String> {
    for j in &paired.joins {
        let (Some(from), Some(to)) = (store.account(j.out.account), store.account(j.inn.account))
        else {
            continue;
        };
        plan.to_transfers.push(ToTransfer {
            gid: j.inn.gid.clone(),
            expect_amount: dollars(j.inn.cents),
            expect_date: j.inn.date.to_string(),
            from_name: from.name.clone(),
            account_name: to.name.clone(),
            from_gid: Some(j.out.gid.clone()),
            from_expect_amount: Some(dollars(j.out.cents)),
            from_expect_date: Some(j.out.date.to_string()),
        });
    }
    report(paired)
}

pub fn report(paired: &Paired) -> Vec<String> {
    let n = paired.joins.len();
    if n == 0 && paired.held.is_empty() {
        return Vec::new();
    }
    let cats = paired.joins.iter().map(|j| j.dropped).sum::<usize>();
    let mut line = format!(
        "Auto-settle, own moves: {n} pair{} joined into one transfer ({cats} categor{} dropped)",
        if n == 1 { "" } else { "s" },
        if cats == 1 { "y" } else { "ies" }
    );
    for (why, c) in &paired.held {
        line.push_str(&format!("; {c} held, {why}"));
    }
    vec![line]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::collections::HashMap;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, d).unwrap()
    }

    fn acct(pk: i64, name: &str, kind: &str) -> crate::moneywiz::Account {
        crate::moneywiz::Account {
            pk,
            name: name.into(),
            kind: kind.into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: format!("a{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn row(pk: i64, account: i64, cents: i64, d: u32) -> MwTxn {
        MwTxn {
            pk,
            account,
            entity: if cents < 0 {
                "WithdrawTransaction"
            } else {
                "DepositTransaction"
            }
            .into(),
            date: day(d),
            cents,
            text: "ZQ CANARYPAYEE".into(),
            memo: String::new(),
            category: Vec::new(),
            category_kind: None,
            fixed_amount: false,
            split: false,
            other_account: None,
            holding: None,
            gid: format!("g{pk}"),
            pending: false,
        }
    }

    fn world(rows: Vec<MwTxn>) -> Store {
        Store {
            file_name: String::new(),
            layout: String::new(),
            accounts: vec![
                acct(1, "Chequing", "BankChequeAccount"),
                acct(2, "Savings", "BankSavingAccount"),
                acct(3, "Card", "CreditCardAccount"),
            ],
            txns: rows,
            categories: Vec::new(),
            category_types: HashMap::new(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            trades: HashMap::new(),
            holdings: Vec::new(),
        }
    }

    /// Chequing pays 900.00 out, Savings takes it in a day later.
    fn pair() -> Store {
        world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6)])
    }

    fn ev(pks: &[i64]) -> Evidence {
        Evidence {
            backed: pks.iter().map(|&p| (p, Vec::new())).collect(),
            ..Default::default()
        }
    }

    fn cat(s: &mut Store, pk: i64, path: &[&str], memo: &str) {
        let t = s.txns.iter_mut().find(|t| t.pk == pk).unwrap();
        t.category = path.iter().map(|x| x.to_string()).collect();
        t.memo = memo.into();
    }

    fn run(s: &Store, e: &Evidence) -> Paired<'static> {
        // The store outlives the test: leak it for the borrow.
        let s: &'static Store = Box::leak(Box::new(s.clone()));
        pairs(s, e, &PairEvidence::default())
    }

    #[test]
    fn a_proven_pair_is_joined() {
        let r = run(&pair(), &ev(&[10, 11]));
        assert_eq!(r.joins.len(), 1);
        assert!(r.held.is_empty());
    }

    #[test]
    fn categories_the_bank_gave_or_cashcast_guessed_do_not_hold_it() {
        // (b) a card refund to the bank: the bank's own categories on both.
        let mut s = pair();
        cat(&mut s, 10, &["Financial"], "");
        cat(&mut s, 11, &["Bank", "Other"], "");
        let mut e = ev(&[10, 11]);
        e.backed.insert(10, vec!["Financial".into()]);
        e.backed.insert(11, vec!["Bank".into(), "Other".into()]);
        let r = run(&s, &e);
        assert_eq!(r.joins.len(), 1);
        assert_eq!(r.joins[0].dropped, 2);
        // (c) cashcast added the row with its own guess.
        let mut s = pair();
        s.txns[0].text = "UBER EATS 123".into();
        assert_eq!(guessed_category(&s.txns[0]), Some("Dining"));
        cat(&mut s, 10, &["Dining"], ADDED_MEMO);
        assert_eq!(run(&s, &ev(&[10, 11])).joins.len(), 1);
        // The owner moved it to another category since: a choice.
        cat(&mut s, 10, &["Housing"], ADDED_MEMO);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_category_chosen_by_hand_is_a_strong_suggestion_not_a_write() {
        let mut s = pair();
        cat(&mut s, 10, &["Housing", "Rent"], "");
        let r = run(&s, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held[R_HAND], 1);
        assert_eq!(r.suggestions.len(), 1);
        assert_eq!((r.suggestions[0].out_pk, r.suggestions[0].inn_pk), (10, 11));
        assert!(r.suggestions[0].fee_cents.is_none());
    }

    #[test]
    fn two_candidates_hold_the_pair() {
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, 90000, 5),
        ]);
        let r = run(&s, &ev(&[10, 11, 12]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held["two or more rows could be the other half"], 1);
        // Two withdrawals for one deposit.
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, -90000, 7),
        ]);
        assert!(run(&s, &ev(&[10, 11, 12])).joins.is_empty());
    }

    #[test]
    fn a_linked_leg_that_equals_the_row_counts_as_a_candidate() {
        let mut leg = row(12, 3, 90000, 5);
        leg.entity = "TransferDepositTransaction".into();
        let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), leg]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_row_with_no_bank_row_holds_the_pair() {
        for gone in [10, 11] {
            let mut e = ev(&[10, 11]);
            e.backed.remove(&gone);
            let r = run(&pair(), &e);
            assert!(r.joins.is_empty());
        }
    }

    #[test]
    fn a_gift_or_untracked_account_holds_the_pair() {
        for pk in [1, 2] {
            let mut e = ev(&[10, 11]);
            e.barred.insert(pk);
            let r = run(&pair(), &e);
            assert!(r.joins.is_empty());
            assert_eq!(r.held["an account is a gift or untracked account"], 1);
        }
    }

    #[test]
    fn rows_too_far_apart_or_in_one_account_are_no_pair() {
        let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 12)]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
        let s = world(vec![row(10, 1, -90000, 5), row(11, 1, 90000, 6)]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_row_another_fix_changes_is_left_alone() {
        let mut e = ev(&[10, 11]);
        e.taken.insert("g11".into());
        let r = run(&pair(), &e);
        assert!(r.joins.is_empty());
        assert_eq!(r.held["another fix already changes a row"], 1);
    }

    #[test]
    fn different_currencies_hold_the_pair() {
        let mut s = pair();
        s.accounts[1].currency = "USD".into();
        let r = run(&s, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held["the accounts hold different currencies"], 1);
    }

    #[test]
    fn a_pair_with_a_small_fee_is_held_and_suggested_with_its_fee() {
        // (a) out 5,001.21, in 5,000.00.
        let s = world(vec![row(10, 1, -500_121, 5), row(11, 2, 500_000, 5)]);
        let mut s2 = s.clone();
        s2.txns[0].text = "TRANSFER TO SAVINGS".into();
        let r = run(&s2, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held[R_FEE], 1);
        assert_eq!(r.suggestions[0].fee_cents, Some(121));
        // No evidence of a transfer: nothing is suggested.
        let r = run(&s, &ev(&[10, 11]));
        assert!(r.suggestions.is_empty() && r.joins.is_empty());
        // A gap above 2.00 is no fee.
        let mut big = s2.clone();
        big.txns[0].cents = -500_300;
        assert!(run(&big, &ev(&[10, 11])).suggestions.is_empty());
        // The bank's own Transfer mark is evidence too.
        let mut pe = PairEvidence::default();
        pe.marked.insert(10);
        let st: &'static Store = Box::leak(Box::new(s));
        assert_eq!(pairs(st, &ev(&[10, 11]), &pe).suggestions.len(), 1);
    }

    #[test]
    fn the_fee_case_with_two_candidates_is_not_suggested() {
        let mut s = world(vec![
            row(10, 1, -500_121, 5),
            row(11, 2, 500_000, 5),
            row(12, 3, 500_050, 5),
        ]);
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        assert!(run(&s, &ev(&[10, 11, 12])).suggestions.is_empty());
    }

    #[test]
    fn the_plan_turns_the_deposit_into_a_transfer_with_the_withdrawal_as_its_source() {
        let s = pair();
        let r = run(&s, &ev(&[10, 11]));
        let mut plan = WriterPlan::default();
        let lines = apply(&s, &r, &mut plan);
        assert!(plan.rows.is_empty());
        let t = &plan.to_transfers[0];
        assert_eq!((t.gid.as_str(), t.from_gid.as_deref()), ("g11", Some("g10")));
        assert_eq!(t.from_name, "Chequing");
        assert_eq!(t.account_name, "Savings");
        assert_eq!(t.from_expect_amount, Some(-900.0));
        let text = lines.join("\n");
        assert!(text.contains("1 pair joined"), "{text}");
        assert!(!text.contains("CANARY") && !text.contains("900"), "{text}");
    }

    #[test]
    fn a_second_run_after_the_join_changes_nothing() {
        let mut wd = row(20, 1, -90000, 5);
        wd.entity = "TransferWithdrawTransaction".into();
        wd.other_account = Some(2);
        let mut dep = row(21, 2, 90000, 6);
        dep.entity = "TransferDepositTransaction".into();
        dep.other_account = Some(1);
        let s = world(vec![wd, dep]);
        let r = run(&s, &ev(&[20, 21]));
        assert!(r.joins.is_empty() && r.held.is_empty() && r.suggestions.is_empty());
        let mut plan = WriterPlan::default();
        assert!(apply(&s, &r, &mut plan).is_empty());
        assert!(plan.to_transfers.is_empty());
    }

    #[test]
    fn the_page_gets_a_strong_suggestion_only_for_a_proven_pair() {
        let s = pair();
        let (o, n) = (&s.txns[0], &s.txns[1]);
        let backed: HashSet<i64> = [10, 11].into();
        let none = HashSet::new();
        let why = strong_suggestion(&s, &backed, &none, o, n).unwrap();
        assert!(!why.contains("CANARY") && !why.contains("900"));
        // Not bank-backed, an untracked account, or a second candidate.
        assert!(strong_suggestion(&s, &[10].into(), &none, o, n).is_none());
        assert!(strong_suggestion(&s, &backed, &[2].into(), o, n).is_none());
        let two = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, 90000, 6),
        ]);
        assert!(strong_suggestion(&two, &[10, 11, 12].into(), &none, &two.txns[0], &two.txns[1]).is_none());
    }
}
