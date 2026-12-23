//! `moneywiz edit --fixes`, rule 2b: two plain rows in two currencies that are
//! one move between the owner's accounts become one two-currency transfer when
//! bank evidence proves it.
//!
//! Same evidence as rule 2 (`moneywiz_auto_pairs::verdict` is the one
//! judgement), with the amounts apart: a withdrawal of a in currency A, a
//! deposit of b in currency B, at most `MOVE_DAYS` apart. The converted sizes
//! (home currency, the day's rate) must agree within `FX_TOLERANCE`. Each row
//! is the other's only candidate, in both directions; no equal-size row of
//! the same currency competes. Both rows equal their own bank row. A row of a
//! gift, untracked, pension or plan account is never touched. A pair with a
//! category the owner chose by hand is held, as in rule 2.
//!
//! The writer keeps a and b and fills MoneyWiz's own two-currency fields
//! (`FxLayout`): each side keeps its own day, payee, notes and ids. A second
//! run finds no plain pair, so it changes nothing. `verify-edits` reads the
//! raw columns back (`moneywiz_fx_verify`), also on a `--copy-only` copy.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::fx_rates::Rates;
use crate::moneywiz::{LinkState, MOVE_DAYS, MwTxn, Store};
use crate::moneywiz_auto_pairs::{self as ap, PairEvidence};
use crate::moneywiz_auto_settle::Evidence;
use crate::moneywiz_edit::{FxLayout, ToTransfer, WriterPlan, dollars};

/// The converted sizes of the two sides agree within this share. The same
/// share the check uses to call two rows one move across currencies.
pub const FX_TOLERANCE: f64 = 0.03;

const H_TWO: &str = "two or more rows could be the other half";
const H_ROW: &str = "a row has no equal bank row, or is not a plain row";
const H_TAKEN: &str = "another fix already changes a row";

/// Two plain rows in two currencies to join: money out, money in.
pub struct FxJoin<'a> {
    pub out: &'a MwTxn,
    pub inn: &'a MwTxn,
}

#[derive(Default)]
pub struct FxPaired<'a> {
    pub joins: Vec<FxJoin<'a>>,
    pub held: BTreeMap<&'static str, usize>,
}

/// Rule 2b over a store.
pub fn fx_pairs<'a>(
    store: &'a Store,
    ev: &Evidence,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
    rates: &Rates,
) -> FxPaired<'a> {
    let mut out = FxPaired::default();
    let barred: HashSet<i64> = ev.barred.union(&pe.barred).copied().collect();
    let cur = |t: &MwTxn| {
        store
            .account(t.account)
            .map(|a| a.currency.trim().to_string())
            .filter(|c| !c.is_empty())
    };
    let home = |t: &MwTxn| {
        let c = cur(t)?;
        rates.convert(t.cents.abs(), &c, t.date).map(|(v, _)| v)
    };
    let near = |a: &MwTxn, b: &MwTxn| (a.date - b.date).num_days().abs() <= MOVE_DAYS;
    // Rows of the other sign in another account and another currency that
    // fit `t` by converted size, and rows of the same currency of equal size
    // (those make the answer ambiguous, and are rule 2's).
    let fits = |t: &MwTxn| -> Vec<&'a MwTxn> {
        let Some(a) = home(t).filter(|a| *a > 0) else {
            return Vec::new();
        };
        store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && (r.cents > 0) != (t.cents > 0)
                    && r.cents != 0
                    && !r.is_correction()
                    && near(r, t)
                    && cur(r).is_some()
                    && cur(r) != cur(t)
                    && ap::live(store, &barred, links, r)
                    && home(r).is_some_and(|b| (a - b).abs() as f64 / a as f64 <= FX_TOLERANCE)
            })
            .collect()
    };
    let rivals = |t: &MwTxn| {
        store.txns.iter().any(|r| {
            r.account != t.account
                && r.cents == -t.cents
                && !r.is_correction()
                && near(r, t)
                && cur(r) == cur(t)
                && ap::live(store, &barred, links, r)
        })
    };
    let hold = |out: &mut FxPaired, why: &'static str| *out.held.entry(why).or_default() += 1;
    // A row with a bank Transfer mark or a transfer text: only these are
    // reported when held. Spending rows that fit by chance are silent.
    let evident = |t: &MwTxn| pe.marked.contains(&t.pk) || ap::own_text(pe, t);
    let mut used: HashSet<i64> = HashSet::new();
    for w in store.txns.iter().filter(|t| {
        t.cents < 0
            && crate::moneywiz::plain_mw_row(t)
            && !t.pending
            && ap::live(store, &barred, links, t)
            && cur(t).is_some()
    }) {
        let cands = fits(w);
        if cands.is_empty() {
            continue;
        }
        let [d] = cands.as_slice() else {
            if evident(w) {
                hold(&mut out, H_TWO);
            }
            continue;
        };
        let back = fits(d);
        if back.len() != 1 || back[0].pk != w.pk || rivals(w) || rivals(d) {
            if evident(w) || evident(d) {
                hold(&mut out, H_TWO);
            }
            continue;
        }
        if used.contains(&w.pk) || used.contains(&d.pk) {
            continue;
        }
        if !(evident(w) || evident(d)) {
            continue;
        }
        if d.cents <= 0 || !ap::eligible(store, ev, w) || !ap::eligible(store, ev, d) {
            hold(&mut out, H_ROW);
        } else if w.gid.is_empty()
            || d.gid.is_empty()
            || ev.taken.contains(&w.gid)
            || ev.taken.contains(&d.gid)
        {
            hold(&mut out, H_TAKEN);
        } else if let Some(why) = ap::verdict(
            pe,
            w,
            d,
            !(ap::not_by_hand(w, &ev.backed[&w.pk]) && ap::not_by_hand(d, &ev.backed[&d.pk])),
        ) {
            hold(&mut out, why);
        } else {
            used.insert(w.pk);
            used.insert(d.pk);
            out.joins.push(FxJoin { out: w, inn: d });
        }
    }
    out
}

/// Adds each join to the writer plan (`to_transfers` with `fx`, the withdrawal
/// as `from_gid`) and returns the preview line: counts and reasons only.
pub fn apply(store: &Store, paired: &FxPaired, plan: &mut WriterPlan) -> Vec<String> {
    for j in &paired.joins {
        let (Some(from), Some(to)) = (store.account(j.out.account), store.account(j.inn.account))
        else {
            continue;
        };
        let (a, b) = (-dollars(j.out.cents), dollars(j.inn.cents));
        plan.to_transfers.push(ToTransfer {
            gid: j.inn.gid.clone(),
            expect_amount: b,
            expect_date: j.inn.date.to_string(),
            from_name: from.name.clone(),
            account_name: to.name.clone(),
            from_gid: Some(j.out.gid.clone()),
            from_expect_amount: Some(dollars(j.out.cents)),
            from_expect_date: Some(j.out.date.to_string()),
            fx: Some(FxLayout {
                from_currency: from.currency.trim().to_string(),
                to_currency: to.currency.trim().to_string(),
                from_amount: a,
                to_amount: b,
                rate: b / a,
            }),
        });
    }
    report(paired)
}

pub fn report(paired: &FxPaired) -> Vec<String> {
    let n = paired.joins.len();
    if n == 0 && paired.held.is_empty() {
        return Vec::new();
    }
    let mut line = format!(
        "Auto-settle, own moves in two currencies: {n} pair{} joined ({} rows)",
        if n == 1 { "" } else { "s" },
        n * 2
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

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, d).unwrap()
    }

    fn acct(pk: i64, name: &str, cur: &str) -> crate::moneywiz::Account {
        crate::moneywiz::Account {
            pk,
            name: name.into(),
            kind: "BankChequeAccount".into(),
            currency: cur.into(),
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
            entity: if cents < 0 { "WithdrawTransaction" } else { "DepositTransaction" }.into(),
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
            accounts: vec![acct(1, "CANARY Chequing", "CAD"), acct(2, "CANARY Savings", "CAD"), acct(3, "CANARY Dollars", "USD")],
            txns: rows,
            categories: Vec::new(),
            category_types: HashMap::new(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            trades: HashMap::new(),
            holdings: Vec::new(),
        }
    }

    /// One US dollar is 1.38 Canadian dollars on every day.
    fn rates() -> Rates {
        let mut r = Rates::default();
        r.daily.insert("USD".into(), vec![(day(1), 1.38)]);
        r
    }

    fn ev(pks: &[i64]) -> Evidence {
        Evidence { backed: pks.iter().map(|&p| (p, Vec::new())).collect(), ..Default::default() }
    }

    fn marked(pks: &[i64]) -> PairEvidence {
        PairEvidence {
            marked: pks.iter().copied().collect(),
            proven: pks.iter().map(|p| (*p, Vec::new())).collect(),
            ..Default::default()
        }
    }

    /// 138.00 CAD out, 100.00 USD in.
    fn pair() -> Vec<MwTxn> {
        vec![row(10, 1, -13800, 5), row(11, 3, 10000, 6)]
    }

    fn run<'a>(s: &'a Store, e: &Evidence, pe: &PairEvidence) -> FxPaired<'a> {
        fx_pairs(s, e, pe, &HashMap::new(), &rates())
    }

    #[test]
    fn a_proven_pair_in_two_currencies_joins_and_keeps_both_amounts() {
        let s = world(pair());
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert_eq!(p.joins.len(), 1);
        let mut plan = WriterPlan::default();
        let lines = apply(&s, &p, &mut plan);
        assert_eq!(lines.len(), 1);
        let t = &plan.to_transfers[0];
        assert_eq!((t.gid.as_str(), t.from_gid.as_deref()), ("g11", Some("g10")));
        assert_eq!((t.expect_amount, t.from_expect_amount), (100.0, Some(-138.0)));
        let fx = t.fx.as_ref().unwrap();
        assert_eq!((fx.from_currency.as_str(), fx.to_currency.as_str()), ("CAD", "USD"));
        assert_eq!((fx.from_amount, fx.to_amount), (138.0, 100.0));
        assert!((fx.rate - 100.0 / 138.0).abs() < 1e-12);
    }

    #[test]
    fn a_rate_far_from_the_market_is_not_joined() {
        // 138.00 CAD for 80.00 USD: 20 % off the day's rate.
        let s = world(vec![row(10, 1, -13800, 5), row(11, 3, 8000, 6)]);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty() && p.held.is_empty());
    }

    #[test]
    fn a_missing_rate_never_joins() {
        let s = world(pair());
        let p = fx_pairs(&s, &ev(&[10, 11]), &marked(&[10, 11]), &HashMap::new(), &Rates::default());
        assert!(p.joins.is_empty());
    }

    #[test]
    fn two_rows_of_one_currency_are_rule_two_not_this_rule() {
        let s = world(vec![row(10, 1, -13800, 5), row(11, 2, 13800, 6)]);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty() && p.held.is_empty());
    }

    #[test]
    fn a_row_without_a_bank_row_is_held() {
        let s = world(pair());
        let p = run(&s, &ev(&[11]), &marked(&[11]));
        assert!(p.joins.is_empty());
        assert_eq!(p.held.get(H_ROW), Some(&1));
    }

    #[test]
    fn a_second_deposit_that_fits_leaves_two_answers() {
        let mut rows = pair();
        rows.push(row(12, 3, 10100, 5));
        let s = world(rows);
        let p = run(&s, &ev(&[10, 11, 12]), &marked(&[10, 11, 12]));
        assert!(p.joins.is_empty());
        assert_eq!(p.held.get(H_TWO), Some(&1));
    }

    #[test]
    fn an_equal_row_in_the_same_currency_leaves_two_answers() {
        let mut rows = pair();
        rows.push(row(12, 2, 13800, 5));
        let s = world(rows);
        let p = run(&s, &ev(&[10, 11, 12]), &marked(&[10, 11, 12]));
        assert!(p.joins.is_empty());
    }

    #[test]
    fn more_than_three_days_apart_is_not_a_pair() {
        let s = world(vec![row(10, 1, -13800, 1), row(11, 3, 10000, 9)]);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty() && p.held.is_empty());
    }

    #[test]
    fn a_barred_account_is_never_touched() {
        let s = world(pair());
        let mut pe = marked(&[10, 11]);
        pe.barred.insert(3);
        let p = run(&s, &ev(&[10, 11]), &pe);
        assert!(p.joins.is_empty());
    }

    #[test]
    fn a_row_another_fix_takes_is_held() {
        let s = world(pair());
        let mut e = ev(&[10, 11]);
        e.taken.insert("g11".into());
        let p = run(&s, &e, &marked(&[10, 11]));
        assert!(p.joins.is_empty());
        assert_eq!(p.held.get(H_TAKEN), Some(&1));
    }

    #[test]
    fn a_category_chosen_by_hand_holds_the_pair() {
        let mut rows = pair();
        rows[1].category = vec!["Gifts".into()];
        let s = world(rows);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty());
        assert_eq!(p.held.get(ap::R_HAND), Some(&1));
    }

    #[test]
    fn without_a_transfer_mark_or_text_the_pair_is_silent_chance() {
        let s = world(pair());
        let pe = PairEvidence {
            proven: [(10, Vec::new()), (11, Vec::new())].into_iter().collect(),
            ..Default::default()
        };
        let p = run(&s, &ev(&[10, 11]), &pe);
        assert!(p.joins.is_empty() && p.held.is_empty());
    }

    #[test]
    fn a_pair_with_a_zero_row_is_never_a_candidate() {
        let s = world(vec![row(10, 1, -13800, 5), row(11, 3, 0, 6)]);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty());
    }

    #[test]
    fn a_pair_already_joined_is_not_found_again() {
        let mut rows = pair();
        rows[0].entity = "TransferWithdrawTransaction".into();
        rows[1].entity = "TransferDepositTransaction".into();
        let s = world(rows);
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty() && p.held.is_empty());
    }

    #[test]
    fn the_plan_json_carries_fx_only_for_a_two_currency_join() {
        let s = world(pair());
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        let mut plan = WriterPlan::default();
        apply(&s, &p, &mut plan);
        let json = serde_json::to_string(&plan).unwrap();
        assert!(json.contains("\"fx\""), "{json}");
        let back: WriterPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back.to_transfers, plan.to_transfers);
        // A plan from before has no `fx`, and a one-currency join writes none.
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["to_transfers"][0].as_object_mut().unwrap().remove("fx");
        let old: WriterPlan = serde_json::from_value(value).unwrap();
        assert!(old.to_transfers[0].fx.is_none());
        assert!(!serde_json::to_string(&old).unwrap().contains("fx"));
    }

    #[test]
    fn the_preview_line_holds_counts_only() {
        let s = world(pair());
        let p = run(&s, &ev(&[10, 11]), &marked(&[10, 11]));
        let line = report(&p).join("");
        assert!(line.contains("1 pair joined (2 rows)"));
        assert!(!line.contains("CANARY") && !line.contains("138"));
    }
}
