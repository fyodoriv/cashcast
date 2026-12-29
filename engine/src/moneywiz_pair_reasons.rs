//! Why the own-move rule leaves a row or a pair to the owner: one reason per
//! pair, one reason per outlier row that reads like a move. Counts and fixed
//! sentences only: never a payee, an amount, a date or an account name.
//!
//! Two reports for `moneywiz edit --fixes --dry-run`:
//! - `pair_lines`: every own-move candidate pair of the check, each in
//!   exactly one reason, so the counts add up to the check's rows.
//! - `outlier_lines`: every outlier row held as "reads like a move" or
//!   "possible own move", each in exactly one reason why no partner was
//!   found. Nothing here writes a row.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::fx_rates::Rates;
use crate::moneywiz::{LinkState, MOVE_DAYS, MwTxn, Store};
use crate::moneywiz_auto_fx_pairs as fx;
use crate::moneywiz_auto_pairs::{self as ap, PairEvidence};
use crate::moneywiz_auto_settle::Evidence;
use crate::moneywiz_outliers::{FEE_CENTS, FEE_PER_MILLE, OWN_MOVE_DAYS};

const P_BARRED: &str = "an account no rule touches (gift, untracked, pension or plan)";
const P_LEG: &str = "a row is already a transfer leg with a partner";
const P_PLAIN: &str = "a row is not a plain row (another kind, pending or Employer)";
const P_DAYS: &str = "more than 3 days apart";
const P_NO_BANK: &str = "no equal bank row on either row";
const P_ONE_SUGGESTED: &str = "an equal bank row on one row only: one click on the page";
const P_ONE_HELD: &str = "an equal bank row on one row only, and the texts do not allow a click";
const P_TAKEN: &str = "another fix already changes a row";
const P_TWO: &str = "two or more rows could be the other half";
const P_READY: &str = "every test holds: the next fix run joins it";

/// Pairs by reason: (reason, pairs). Rows are twice the pairs. A pair in two
/// currencies is judged by rule 2b (`moneywiz_auto_fx_pairs::Judge`) with
/// `fx_ev`, the evidence as that rule saw it: a pair it joins reads "ready".
pub fn pair_reasons(
    store: &Store,
    ev: &Evidence,
    fx_ev: &Evidence,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
    rates: &Rates,
    pairs: &[(i64, i64, bool)],
) -> BTreeMap<&'static str, usize> {
    let mut out: BTreeMap<&'static str, usize> = BTreeMap::new();
    let by_pk: HashMap<i64, &MwTxn> = store.txns.iter().map(|t| (t.pk, t)).collect();
    let barred: HashSet<i64> = ev.barred.union(&pe.barred).copied().collect();
    for &(a, b, across) in pairs {
        let (Some(&x), Some(&y)) = (by_pk.get(&a), by_pk.get(&b)) else {
            continue;
        };
        let (o, n) = if x.cents < 0 { (x, y) } else { (y, x) };
        let why = if across {
            fx::Judge {
                store,
                backed: &fx_ev.backed,
                taken: &fx_ev.taken,
                pe,
                links,
                rates,
                barred: barred.clone(),
            }
            .reason(o, n)
        } else {
            pair_reason(store, ev, pe, links, &barred, o, n)
        };
        *out.entry(why).or_default() += 1;
    }
    out
}

/// The first test the pair fails, in the order the rule runs them.
pub fn pair_reason(
    store: &Store,
    ev: &Evidence,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
    barred: &HashSet<i64>,
    o: &MwTxn,
    n: &MwTxn,
) -> &'static str {
    if barred.contains(&o.account) || barred.contains(&n.account) {
        return P_BARRED;
    }
    if !ap::live(store, barred, links, o) || !ap::live(store, barred, links, n) {
        return P_LEG;
    }
    let plain = |t: &MwTxn| {
        crate::moneywiz::plain_mw_row(t)
            && !t.pending
            && !t
                .category
                .first()
                .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
    };
    if !plain(o) || !plain(n) {
        return P_PLAIN;
    }
    if (o.date - n.date).num_days().abs() > MOVE_DAYS {
        return P_DAYS;
    }
    let (bo, bn) = (ev.backed.contains_key(&o.pk), ev.backed.contains_key(&n.pk));
    if !bo && !bn {
        return P_NO_BANK;
    }
    if !(bo && bn) {
        return if ap::strong_suggestion(store, pe, o, n).is_some() {
            P_ONE_SUGGESTED
        } else {
            P_ONE_HELD
        };
    }
    if o.gid.is_empty()
        || n.gid.is_empty()
        || ev.taken.contains(&o.gid)
        || ev.taken.contains(&n.gid)
    {
        return P_TAKEN;
    }
    let hand = !(ap::not_by_hand(o, &ev.backed[&o.pk]) && ap::not_by_hand(n, &ev.backed[&n.pk]));
    if let Some(why) = ap::verdict(pe, o, n, hand) {
        return why;
    }
    let cur = |t: &MwTxn| store.account(t.account).map(|a| a.currency.clone());
    let rivals = |t: &MwTxn| {
        store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && !r.is_correction()
                    && r.cents == -t.cents
                    && (r.date - t.date).num_days().abs() <= MOVE_DAYS
                    && cur(r) == cur(t)
                    && ap::live(store, barred, links, r)
            })
            .count()
    };
    if rivals(o) > 1 || rivals(n) > 1 {
        return P_TWO;
    }
    P_READY
}

const O_EQUAL: &str = "an equal opposite row exists in another account: ";
const O_NO_EXPORT: &str = "the other side is in an account with no bank export";
const O_CURRENCY: &str = "the other side is in another currency, and its converted amount fits";
/// The converted amounts of two sides agree within this share (the check's own
/// tolerance for a pair in two currencies).
const FX_TOLERANCE: f64 = 0.03;
const O_AMOUNT: &str = "the other side has a different amount (a fee or an edit)";
const O_MARK: &str = "no opposite row in any account within 5 days; the bank row carries a Transfer mark";
const O_OWN_TEXT: &str = "no opposite row in any account within 5 days; the text matches an account of the owner";
const O_PERSON: &str = "no opposite row in any account within 5 days; the text names a person";
const O_NONE: &str = "no opposite row in any account within 5 days";

/// Outlier rows (by pk) by the reason no partner was found. The reasons for
/// an equal opposite row are the pair's own reasons, prefixed.
pub fn outlier_reasons(
    store: &Store,
    ev: &Evidence,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
    rates: &Rates,
    rows: &[i64],
) -> BTreeMap<String, usize> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    let barred: HashSet<i64> = ev.barred.union(&pe.barred).copied().collect();
    let with_export: HashSet<i64> = store
        .txns
        .iter()
        .filter(|t| ev.backed.contains_key(&t.pk))
        .map(|t| t.account)
        .collect();
    let cur = |t: &MwTxn| store.account(t.account).map(|a| a.currency.clone());
    // Home-currency size of a row, or None without a rate.
    let home = |t: &MwTxn| {
        let c = cur(t)?;
        rates.convert(t.cents.abs(), c.trim(), t.date).map(|(v, _)| v)
    };
    for t in store.txns.iter().filter(|t| rows.contains(&t.pk)) {
        let near: Vec<&MwTxn> = store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && !r.is_correction()
                    && (r.cents > 0) != (t.cents > 0)
                    && r.cents != 0
                    && (r.date - t.date).num_days().abs() <= OWN_MOVE_DAYS
            })
            .collect();
        let slack = FEE_CENTS.max(t.cents.abs() * FEE_PER_MILLE / 1000);
        let same_cur: Vec<&&MwTxn> = near.iter().filter(|r| cur(r) == cur(t)).collect();
        let reason: String = if let Some(r) = same_cur.iter().find(|r| r.cents == -t.cents) {
            let (o, n) = if t.cents < 0 { (t, **r) } else { (**r, t) };
            format!("{O_EQUAL}{}", pair_reason(store, ev, pe, links, &barred, o, n))
        } else if same_cur
            .iter()
            .any(|r| (r.cents.abs() - t.cents.abs()).abs() <= slack && !with_export.contains(&r.account))
        {
            O_NO_EXPORT.into()
        } else if same_cur
            .iter()
            .any(|r| (r.cents.abs() - t.cents.abs()).abs() <= slack)
        {
            O_AMOUNT.into()
        } else if near.iter().any(|r| {
            cur(r) != cur(t)
                && matches!((home(t), home(r)), (Some(a), Some(b))
                    if a > 0 && (a - b).abs() as f64 / a as f64 <= FX_TOLERANCE)
        }) {
            O_CURRENCY.into()
        } else if pe.marked.contains(&t.pk) {
            O_MARK.into()
        } else if ap::own_text(pe, t) {
            O_OWN_TEXT.into()
        } else if crate::moneywiz::reads_like_person_transfer(t)
            || pe
                .text
                .get(&t.pk)
                .is_some_and(|b| crate::text::people_transfer_like(b))
        {
            O_PERSON.into()
        } else {
            O_NONE.into()
        };
        *out.entry(reason).or_default() += 1;
    }
    out
}

/// The preview lines. No private value: fixed sentences and counts.
pub fn lines(
    pair_total: usize,
    pairs: &BTreeMap<&'static str, usize>,
    outliers: &BTreeMap<String, usize>,
) -> Vec<String> {
    let mut out = Vec::new();
    if pair_total > 0 {
        out.push(format!(
            "Own-move candidates on the Fix categories page: {pair_total} pair{} ({} rows)",
            if pair_total == 1 { "" } else { "s" },
            pair_total * 2
        ));
        for (why, c) in pairs {
            out.push(format!("  {c} pair{} ({} rows): {why}", if *c == 1 { "" } else { "s" }, c * 2));
        }
    }
    let rows: usize = outliers.values().sum();
    if rows > 0 {
        out.push(format!(
            "Outlier rows that read like a move or have an opposite amount: {rows} row{}",
            if rows == 1 { "" } else { "s" }
        ));
        for (why, c) in outliers {
            out.push(format!("  {c} row{}: {why}", if *c == 1 { "" } else { "s" }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, d).unwrap()
    }

    fn acct(pk: i64, name: &str, kind: &str, cur: &str) -> crate::moneywiz::Account {
        crate::moneywiz::Account {
            pk,
            name: name.into(),
            kind: kind.into(),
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
                acct(1, "CANARYACCOUNT Chequing", "BankChequeAccount", "CAD"),
                acct(2, "Savings", "BankSavingAccount", "CAD"),
                acct(3, "Dollars", "BankChequeAccount", "USD"),
            ],
            txns: rows,
            categories: Vec::new(),
            category_types: HashMap::new(),
            category_nodes: Default::default(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            trades: HashMap::new(),
            holdings: Vec::new(),
        }
    }

    fn ev(pks: &[i64]) -> Evidence {
        Evidence {
            backed: pks.iter().map(|&p| (p, Vec::new())).collect(),
            ..Default::default()
        }
    }

    fn marked(pks: &[i64]) -> PairEvidence {
        PairEvidence {
            marked: pks.iter().copied().collect(),
            proven: pks.iter().map(|p| (*p, Vec::new())).collect(),
            ..Default::default()
        }
    }

    fn why(s: &Store, e: &Evidence, pe: &PairEvidence, pairs: &[(i64, i64, bool)]) -> Vec<(&'static str, usize)> {
        pair_reasons(s, e, e, pe, &HashMap::new(), &rates(), pairs).into_iter().collect()
    }

    fn pair() -> Store {
        world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6)])
    }

    #[test]
    fn a_proven_pair_is_ready() {
        let r = why(&pair(), &ev(&[10, 11]), &marked(&[10, 11]), &[(10, 11, false)]);
        assert_eq!(r, [(P_READY, 1)]);
    }

    /// 138.00 CAD out, 100.00 USD in, at 1.38.
    fn fx_world() -> Store {
        world(vec![row(10, 1, -13800, 5), row(11, 3, 10000, 6)])
    }

    #[test]
    fn a_pair_in_two_currencies_gets_the_two_currency_rules_reason() {
        let pairs = [(10, 11, true)];
        let m = marked(&[10, 11]);
        assert_eq!(why(&fx_world(), &ev(&[10, 11]), &m, &pairs), [(fx::R_READY, 1)]);
        assert_eq!(why(&fx_world(), &ev(&[]), &m, &pairs), [(fx::R_NO_BANK_BOTH, 1)]);
        assert_eq!(why(&fx_world(), &ev(&[11]), &m, &pairs), [(fx::R_ONLY_IN_CLICK, 1)]);
        let far = world(vec![row(10, 1, -13800, 5), row(11, 3, 9000, 6)]);
        assert_eq!(why(&far, &ev(&[10, 11]), &m, &pairs), [(fx::R_SIZE, 1)]);
        let none = PairEvidence {
            proven: [(10, Vec::new()), (11, Vec::new())].into_iter().collect(),
            ..Default::default()
        };
        assert_eq!(why(&fx_world(), &ev(&[10, 11]), &none, &pairs), [(ap::R_NO_TEXT, 1)]);
    }

    #[test]
    fn no_rate_is_named_for_a_pair_in_two_currencies() {
        let r = pair_reasons(
            &fx_world(),
            &ev(&[10, 11]),
            &ev(&[10, 11]),
            &marked(&[10, 11]),
            &HashMap::new(),
            &Rates::default(),
            &[(10, 11, true)],
        );
        assert_eq!(r.into_iter().collect::<Vec<_>>(), [(fx::R_RATE, 1)]);
    }

    #[test]
    fn a_barred_account_is_named() {
        let mut pe = marked(&[10, 11]);
        pe.barred.insert(2);
        assert_eq!(why(&pair(), &ev(&[10, 11]), &pe, &[(10, 11, false)]), [(P_BARRED, 1)]);
    }

    #[test]
    fn a_row_that_is_not_plain_is_named() {
        let mut s = pair();
        s.txns[0].pending = true;
        assert_eq!(
            why(&s, &ev(&[10, 11]), &marked(&[10, 11]), &[(10, 11, false)]),
            [(P_PLAIN, 1)]
        );
    }

    #[test]
    fn four_days_apart_is_named() {
        let s = world(vec![row(10, 1, -90000, 1), row(11, 2, 90000, 6)]);
        assert_eq!(
            why(&s, &ev(&[10, 11]), &marked(&[10, 11]), &[(10, 11, false)]),
            [(P_DAYS, 1)]
        );
    }

    #[test]
    fn no_bank_row_and_one_bank_row_are_told_apart() {
        let s = pair();
        assert_eq!(why(&s, &ev(&[]), &PairEvidence::default(), &[(10, 11, false)]), [(P_NO_BANK, 1)]);
        // One bank row, the text says nothing about a move: no click.
        let r = why(&s, &ev(&[10]), &marked(&[10]), &[(10, 11, false)]);
        assert!(
            r == [(P_ONE_SUGGESTED, 1)] || r == [(P_ONE_HELD, 1)],
            "{r:?}"
        );
    }

    #[test]
    fn a_hand_category_and_the_rows_other_verdicts_use_the_rules_own_words() {
        let mut s = pair();
        s.txns[0].category = vec!["Gifts".into()];
        let r = why(&s, &ev(&[10, 11]), &marked(&[10, 11]), &[(10, 11, false)]);
        assert_eq!(r, [(ap::R_HAND, 1)]);
    }

    #[test]
    fn a_taken_row_is_named() {
        let mut e = ev(&[10, 11]);
        e.taken.insert("g10".into());
        assert_eq!(why(&pair(), &e, &marked(&[10, 11]), &[(10, 11, false)]), [(P_TAKEN, 1)]);
    }

    #[test]
    fn a_third_equal_row_means_two_candidates() {
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 2, 90000, 7),
        ]);
        let r = why(&s, &ev(&[10, 11, 12]), &marked(&[10, 11, 12]), &[(10, 11, false)]);
        assert_eq!(r, [(P_TWO, 1)]);
    }

    #[test]
    fn every_pair_has_exactly_one_reason_and_the_lines_add_up() {
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(20, 1, -5000, 5),
            row(21, 2, 5000, 6),
        ]);
        let pairs = [(10, 11, false), (20, 21, false)];
        let r = pair_reasons(&s, &ev(&[10, 11]), &ev(&[10, 11]), &marked(&[10, 11]), &HashMap::new(), &rates(), &pairs);
        assert_eq!(r.values().sum::<usize>(), pairs.len());
        let text = lines(pairs.len(), &r, &BTreeMap::new()).join("\n");
        assert!(text.contains("2 pairs (4 rows)"), "{text}");
    }

    #[test]
    fn the_lines_hold_no_private_value() {
        let mut s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), row(30, 1, -12345, 9)]);
        s.txns[2].text = "ZQ CANARYPAYEE e-transfer to CANARYPERSON".into();
        let (e, pe) = (ev(&[10, 11]), marked(&[10, 11]));
        let p = pair_reasons(&s, &e, &e, &pe, &HashMap::new(), &rates(), &[(10, 11, false)]);
        let o = outlier_reasons(&s, &e, &pe, &HashMap::new(), &rates(), &[30]);
        let text = lines(1, &p, &o).join("\n");
        for private in ["CANARY", "900", "123.45", "12345", "2026", "Chequing", "Savings"] {
            assert!(!text.contains(private), "{private} in {text}");
        }
    }

    /// One US dollar is 1.38 Canadian dollars on every day.
    fn rates() -> Rates {
        let mut r = Rates::default();
        r.daily.insert("USD".into(), vec![(day(1), 1.38)]);
        r
    }

    fn outliers(s: &Store, e: &Evidence, pe: &PairEvidence, pk: i64) -> Vec<String> {
        outlier_reasons(s, e, pe, &HashMap::new(), &rates(), &[pk]).into_keys().collect()
    }

    #[test]
    fn an_outlier_with_no_opposite_row_says_so() {
        let s = world(vec![row(10, 1, -90000, 5)]);
        assert_eq!(outliers(&s, &ev(&[10]), &PairEvidence::default(), 10), [O_NONE]);
    }

    #[test]
    fn an_outlier_with_a_transfer_mark_text_or_person_says_which() {
        let s = world(vec![row(10, 1, -90000, 5)]);
        assert_eq!(outliers(&s, &ev(&[10]), &marked(&[10]), 10), [O_MARK]);
        let mut t = s.clone();
        t.txns[0].text = "Transfer to savings".into();
        assert_eq!(outliers(&t, &ev(&[10]), &PairEvidence::default(), 10), [O_OWN_TEXT]);
        let mut p = s.clone();
        p.txns[0].text = "Interac e-Transfer sent to Sam".into();
        assert_eq!(outliers(&p, &ev(&[10]), &PairEvidence::default(), 10), [O_PERSON]);
    }

    #[test]
    fn an_outlier_with_a_different_amount_or_currency_or_no_export_says_which() {
        // A fee-sized gap, the other account has a bank row somewhere.
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 89800, 6),
            row(12, 2, 100, 20),
        ]);
        assert_eq!(outliers(&s, &ev(&[10, 12]), &PairEvidence::default(), 10), [O_AMOUNT]);
        // The other account has no bank row at all.
        assert_eq!(outliers(&s, &ev(&[10]), &PairEvidence::default(), 10), [O_NO_EXPORT]);
        // The other side is in another currency.
        let c = world(vec![row(10, 1, -90000, 5), row(13, 3, 65000, 6)]);
        assert_eq!(outliers(&c, &ev(&[10]), &PairEvidence::default(), 10), [O_CURRENCY]);
    }

    #[test]
    fn an_unrelated_foreign_row_nearby_is_not_named() {
        // 100.00 USD is about 138 CAD: nowhere near 900.00 CAD.
        let c = world(vec![row(10, 1, -90000, 5), row(13, 3, 10000, 6)]);
        assert_eq!(outliers(&c, &ev(&[10]), &PairEvidence::default(), 10), [O_NONE]);
        // Without a rate nothing can be said, so nothing is named either.
        let no_rate = outlier_reasons(&c, &ev(&[10]), &PairEvidence::default(), &HashMap::new(), &Rates::default(), &[10]);
        assert_eq!(no_rate.into_keys().collect::<Vec<_>>(), [O_NONE]);
    }

    #[test]
    fn an_outlier_with_an_equal_opposite_row_uses_the_pairs_reason() {
        let s = pair();
        let r = outliers(&s, &ev(&[10, 11]), &marked(&[10, 11]), 10);
        assert_eq!(r, [format!("{O_EQUAL}{P_READY}")]);
    }
}
