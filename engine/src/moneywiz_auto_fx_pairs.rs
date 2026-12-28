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
//! One judge, three users. `Judge::reason` names the first test a pair fails
//! (the fix preview counts it for every pair the check lists); the rule joins
//! a pair exactly when that reason is `R_READY`; `Judge::suggestion` is the
//! page's one-click text for a pair that holds every structural test and lacks
//! only a bank row on one side or the transfer text. The 3 %, the one-candidate
//! rule and the hand-category rule are never loosened: a click is the owner's
//! word, not a looser rule.
//!
//! The writer keeps a and b and fills MoneyWiz's own two-currency fields
//! (`FxLayout`): each side keeps its own day, payee, notes and ids. A second
//! run finds no plain pair, so it changes nothing. `verify-edits` reads the
//! raw columns back (`moneywiz_fx_verify`), also on a `--copy-only` copy.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::fx_rates::Rates;
use crate::moneywiz::{LinkState, MOVE_DAYS, MwTxn, Store};
use crate::moneywiz_auto_pairs::{self as ap, PairEvidence};
use crate::moneywiz_edit::{FxLayout, ToTransfer, WriterPlan, dollars};

/// The converted sizes of the two sides agree within this share. The same
/// share the check uses to call two rows one move across currencies.
pub const FX_TOLERANCE: f64 = 0.03;

pub const R_RATE: &str = "no exchange rate for one of the two currencies on that day";
pub const R_SIZE: &str = "the converted sizes are more than 3 % apart";
pub const R_DAYS: &str = "more than 3 days apart";
pub const R_BARRED: &str = "an account no rule touches (gift, untracked, pension or plan)";
pub const R_LEG: &str = "a row is already a transfer leg with a partner";
pub const R_PLAIN: &str = "a row is not a plain row (another kind, pending or Employer)";
pub const R_TWO: &str = "two or more rows could be the other half";
pub const R_NO_BANK_BOTH: &str = "no equal bank row on either row";
pub const R_ONLY_OUT_CLICK: &str = "an equal bank row on the withdrawal only: one click on the page";
pub const R_ONLY_IN_CLICK: &str = "an equal bank row on the deposit only: one click on the page";
pub const R_OUT_NAMED: &str =
    "an equal bank row on the withdrawal only, and a person or shop is named: no click";
pub const R_IN_NAMED: &str =
    "an equal bank row on the deposit only, and a person or shop is named: no click";
pub const R_OUT_INCOME: &str =
    "an equal bank row on the withdrawal only, and the deposit reads like income: no click";
pub const R_IN_INCOME: &str =
    "an equal bank row on the deposit only, and the deposit reads like income: no click";
pub const R_OUT_REFUND: &str =
    "an equal bank row on the withdrawal only, and the deposit reads like a refund: no click";
pub const R_IN_REFUND: &str =
    "an equal bank row on the deposit only, and the deposit reads like a refund: no click";
pub const R_TAKEN: &str = "another fix already changes a row";
pub const R_READY: &str = "every test holds: the next fix run joins it";

/// Which text test stopped a one-bank-row click.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stop {
    Named,
    Income,
    Refund,
}

/// Everything a judgement reads. `backed`: the rows with an equal bank row,
/// with the category the bank file gave. `taken`: row ids another fix changes.
pub struct Judge<'a, 'b> {
    pub store: &'a Store,
    pub backed: &'b HashMap<i64, Vec<String>>,
    pub taken: &'b HashSet<String>,
    pub pe: &'b PairEvidence,
    pub links: &'b HashMap<i64, LinkState>,
    pub rates: &'b Rates,
    pub barred: HashSet<i64>,
}

impl<'a, 'b> Judge<'a, 'b> {
    fn cur(&self, t: &MwTxn) -> Option<String> {
        self.store
            .account(t.account)
            .map(|a| a.currency.trim().to_string())
            .filter(|c| !c.is_empty())
    }

    /// The row's size in the home currency, or None without a rate.
    fn home(&self, t: &MwTxn) -> Option<i64> {
        let c = self.cur(t)?;
        self.rates.convert(t.cents.abs(), &c, t.date).map(|(v, _)| v)
    }

    fn near(a: &MwTxn, b: &MwTxn) -> bool {
        (a.date - b.date).num_days().abs() <= MOVE_DAYS
    }

    fn plain(t: &MwTxn) -> bool {
        crate::moneywiz::plain_mw_row(t)
            && !t.pending
            && !t
                .category
                .first()
                .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
    }

    fn evident(&self, t: &MwTxn) -> bool {
        self.pe.marked.contains(&t.pk) || ap::own_text(self.pe, t)
    }

    /// Whether the converted sizes agree within `FX_TOLERANCE`.
    fn sizes_fit(&self, a: &MwTxn, b: &MwTxn) -> Option<bool> {
        let (x, y) = (self.home(a)?, self.home(b)?);
        Some(x > 0 && (x - y).abs() as f64 / x as f64 <= FX_TOLERANCE)
    }

    /// Rows of the other sign in another account and another currency that
    /// fit `t` by converted size, close in time and still free to join.
    pub fn fits(&self, t: &MwTxn) -> Vec<&'a MwTxn> {
        self.store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && (r.cents > 0) != (t.cents > 0)
                    && r.cents != 0
                    && !r.is_correction()
                    && Self::near(r, t)
                    && self.cur(r).is_some()
                    && self.cur(r) != self.cur(t)
                    && ap::live(self.store, &self.barred, self.links, r)
                    && self.sizes_fit(t, r) == Some(true)
            })
            .collect()
    }

    /// An equal row of the same currency competes: it is rule 2's pair.
    fn rival(&self, t: &MwTxn) -> bool {
        self.store.txns.iter().any(|r| {
            r.account != t.account
                && r.cents == -t.cents
                && !r.is_correction()
                && Self::near(r, t)
                && self.cur(r) == self.cur(t)
                && ap::live(self.store, &self.barred, self.links, r)
        })
    }

    /// The first structural test the pair fails (rate, sizes, days, account,
    /// leg, plain row, one candidate each way), or None.
    fn structure(&self, o: &MwTxn, n: &MwTxn) -> Option<&'static str> {
        match self.sizes_fit(o, n) {
            None => return Some(R_RATE),
            Some(false) => return Some(R_SIZE),
            Some(true) => {}
        }
        if !Self::near(o, n) {
            Some(R_DAYS)
        } else if self.barred.contains(&o.account) || self.barred.contains(&n.account) {
            Some(R_BARRED)
        } else if !ap::live(self.store, &self.barred, self.links, o)
            || !ap::live(self.store, &self.barred, self.links, n)
        {
            Some(R_LEG)
        } else if !Self::plain(o) || !Self::plain(n) {
            Some(R_PLAIN)
        } else if !matches!(self.fits(o).as_slice(), [x] if x.pk == n.pk)
            || !matches!(self.fits(n).as_slice(), [x] if x.pk == o.pk)
            || self.rival(o)
            || self.rival(n)
        {
            Some(R_TWO)
        } else {
            None
        }
    }

    /// With one bank row only, the text test that stops a click: a person or
    /// shop is named, the deposit reads like income, or like a refund.
    fn text_stop(&self, o: &MwTxn, n: &MwTxn) -> Option<Stop> {
        if ap::names_other(self.pe, o) || ap::names_other(self.pe, n) {
            Some(Stop::Named)
        } else if ap::income_like(n) {
            Some(Stop::Income)
        } else if ap::refund_like(n) {
            Some(Stop::Refund)
        } else {
            None
        }
    }

    /// The first test the pair (`o` the withdrawal, `n` the deposit, two
    /// currencies) fails, in the order the rule runs them, or `R_READY`.
    pub fn reason(&self, o: &MwTxn, n: &MwTxn) -> &'static str {
        if let Some(why) = self.structure(o, n) {
            return why;
        }
        let (bo, bn) = (self.backed.contains_key(&o.pk), self.backed.contains_key(&n.pk));
        if !bo && !bn {
            return R_NO_BANK_BOTH;
        }
        if bo != bn {
            return match (bo, self.text_stop(o, n)) {
                (true, None) => R_ONLY_OUT_CLICK,
                (true, Some(Stop::Named)) => R_OUT_NAMED,
                (true, Some(Stop::Income)) => R_OUT_INCOME,
                (true, Some(Stop::Refund)) => R_OUT_REFUND,
                (false, None) => R_ONLY_IN_CLICK,
                (false, Some(Stop::Named)) => R_IN_NAMED,
                (false, Some(Stop::Income)) => R_IN_INCOME,
                (false, Some(Stop::Refund)) => R_IN_REFUND,
            };
        }
        if o.gid.is_empty()
            || n.gid.is_empty()
            || self.taken.contains(&o.gid)
            || self.taken.contains(&n.gid)
        {
            return R_TAKEN;
        }
        let hand = !(ap::not_by_hand(o, &self.backed[&o.pk]) && ap::not_by_hand(n, &self.backed[&n.pk]));
        ap::verdict(self.pe, o, n, hand).unwrap_or(R_READY)
    }

    /// For the page: why a pair in two currencies is a one-click suggestion,
    /// or None. Every structural test holds and at least one row has an equal
    /// bank row. With both rows backed, the click decides what the rule
    /// would not write (the transfer text, a category you chose). With one
    /// row backed, no shop, person, income or refund is named. Nothing is
    /// written without the owner's pick. The text is private page text.
    pub fn suggestion(&self, o: &MwTxn, n: &MwTxn) -> Option<String> {
        if o.cents >= 0
            || n.cents <= 0
            || ap::purchase(self.pe, o)
            || self.structure(o, n).is_some()
        {
            return None;
        }
        let (bo, bn) = (self.backed.contains_key(&o.pk), self.backed.contains_key(&n.pk));
        if !bo && !bn {
            return None;
        }
        let side = |t: &MwTxn, known: bool| {
            let a = self.store.account(t.account);
            format!(
                "{:.2} {} {} {} on {}{}",
                dollars(t.cents.abs()),
                a.map_or("", |a| a.currency.trim()),
                if t.cents < 0 { "left" } else { "came in to" },
                a.map_or("an account", |a| a.name.as_str()),
                t.date,
                if known {
                    ", and the bank file shows it"
                } else {
                    ", but no bank file shows that side"
                }
            )
        };
        let tail = if bo && bn {
            let hand = !(ap::not_by_hand(o, &self.backed[&o.pk])
                && ap::not_by_hand(n, &self.backed[&n.pk]));
            match ap::verdict(self.pe, o, n, hand) {
                Some(w) => format!("The rule does not write it ({w}), so your click decides."),
                None => "Every test of the rule holds: the next fix run joins it unless another edit takes a row first. One click does it now.".to_string(),
            }
        } else {
            if self.text_stop(o, n).is_some() {
                return None;
            }
            "The bank cannot confirm both sides, so your click decides.".to_string()
        };
        Some(format!(
            "{}. {}. The converted sizes agree within 3 % and each row is the only candidate of the other within {MOVE_DAYS} days. {tail}",
            side(o, bo),
            side(n, bn)
        ))
    }
}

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

/// Rule 2b over a store: each withdrawal with exactly one candidate goes to
/// the judge; a pair is joined exactly when the judge says `R_READY`.
pub fn fx_pairs<'a>(
    store: &'a Store,
    backed: &HashMap<i64, Vec<String>>,
    taken: &HashSet<String>,
    barred: &HashSet<i64>,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
    rates: &Rates,
) -> FxPaired<'a> {
    let mut out = FxPaired::default();
    let judge = Judge {
        store,
        backed,
        taken,
        pe,
        links,
        rates,
        barred: barred.union(&pe.barred).copied().collect(),
    };
    let hold = |out: &mut FxPaired, why: &'static str| *out.held.entry(why).or_default() += 1;
    let mut used: HashSet<i64> = HashSet::new();
    for w in store.txns.iter().filter(|t| {
        t.cents < 0
            && Judge::plain(t)
            && ap::live(store, &judge.barred, links, t)
            && judge.cur(t).is_some()
    }) {
        let cands = judge.fits(w);
        if cands.is_empty() {
            continue;
        }
        let [d] = cands.as_slice() else {
            // Spending rows that fit by chance are silent; a move is reported.
            if judge.evident(w) {
                hold(&mut out, R_TWO);
            }
            continue;
        };
        if used.contains(&w.pk) || used.contains(&d.pk) {
            continue;
        }
        if !(judge.evident(w) || judge.evident(d)) {
            continue;
        }
        match judge.reason(w, d) {
            R_READY => {
                used.insert(w.pk);
                used.insert(d.pk);
                out.joins.push(FxJoin { out: w, inn: d });
            }
            why => hold(&mut out, why),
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
    use crate::moneywiz_auto_settle::Evidence;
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
            category_nodes: Default::default(),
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
        fx_pairs(s, &e.backed, &e.taken, &e.barred, pe, &HashMap::new(), &rates())
    }

    /// The judge's reason for the pair of rows 10 (out) and 11 (in).
    fn why_with(s: &Store, e: &Evidence, pe: &PairEvidence, r: &Rates) -> &'static str {
        let links = HashMap::new();
        let judge = Judge {
            store: s,
            backed: &e.backed,
            taken: &e.taken,
            pe,
            links: &links,
            rates: r,
            barred: e.barred.union(&pe.barred).copied().collect(),
        };
        let by = |pk: i64| s.txns.iter().find(|t| t.pk == pk).unwrap();
        judge.reason(by(10), by(11))
    }

    fn why(s: &Store, e: &Evidence, pe: &PairEvidence) -> &'static str {
        why_with(s, e, pe, &rates())
    }

    fn click(s: &Store, e: &Evidence, pe: &PairEvidence) -> Option<String> {
        let links = HashMap::new();
        let r = rates();
        let judge = Judge {
            store: s,
            backed: &e.backed,
            taken: &e.taken,
            pe,
            links: &links,
            rates: &r,
            barred: e.barred.union(&pe.barred).copied().collect(),
        };
        let by = |pk: i64| s.txns.iter().find(|t| t.pk == pk).unwrap();
        judge.suggestion(by(10), by(11))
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
        let e = ev(&[10, 11]);
        let p = fx_pairs(&s, &e.backed, &e.taken, &e.barred, &marked(&[10, 11]), &HashMap::new(), &Rates::default());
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
        assert_eq!(p.held.get(R_ONLY_IN_CLICK), Some(&1));
    }

    #[test]
    fn a_second_deposit_that_fits_leaves_two_answers() {
        let mut rows = pair();
        rows.push(row(12, 3, 10100, 5));
        let s = world(rows);
        let p = run(&s, &ev(&[10, 11, 12]), &marked(&[10, 11, 12]));
        assert!(p.joins.is_empty());
        assert_eq!(p.held.get(R_TWO), Some(&1));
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
        assert_eq!(p.held.get(R_TAKEN), Some(&1));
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
    fn each_reason_is_named_for_the_pair_the_check_lists() {
        let e = ev(&[10, 11]);
        let m = marked(&[10, 11]);
        // Ready.
        assert_eq!(why(&world(pair()), &e, &m), R_READY);
        // No rate for the currency.
        assert_eq!(why_with(&world(pair()), &e, &m, &Rates::default()), R_RATE);
        // Sizes more than 3 % apart.
        let far = world(vec![row(10, 1, -13800, 5), row(11, 3, 9500, 6)]);
        assert_eq!(why(&far, &e, &m), R_SIZE);
        // More than 3 days apart.
        let late = world(vec![row(10, 1, -13800, 1), row(11, 3, 10000, 9)]);
        assert_eq!(why(&late, &e, &m), R_DAYS);
        // A barred account.
        let mut barred = marked(&[10, 11]);
        barred.barred.insert(3);
        assert_eq!(why(&world(pair()), &e, &barred), R_BARRED);
        // A row that is not plain.
        let mut pending = pair();
        pending[1].pending = true;
        assert_eq!(why(&world(pending), &e, &m), R_PLAIN);
        // Two candidates.
        let mut two = pair();
        two.push(row(12, 3, 10100, 5));
        assert_eq!(why(&world(two), &ev(&[10, 11, 12]), &marked(&[10, 11, 12])), R_TWO);
        // No bank row on both rows, then on one (which one is named).
        assert_eq!(why(&world(pair()), &ev(&[]), &m), R_NO_BANK_BOTH);
        assert_eq!(why(&world(pair()), &ev(&[10]), &m), R_ONLY_OUT_CLICK);
        assert_eq!(why(&world(pair()), &ev(&[11]), &m), R_ONLY_IN_CLICK);
        // The one bank row is there, but the text names a shop: no click.
        let mut shop = pair();
        shop[1].text = "UBER EATS 123".into();
        assert_eq!(why(&world(shop.clone()), &ev(&[10]), &m), R_OUT_NAMED);
        assert_eq!(why(&world(shop), &ev(&[11]), &m), R_IN_NAMED);
        // The deposit reads like income, or sits in a Refund category.
        let mut pay = pair();
        pay[1].text = "PAYROLL DEPOSIT".into();
        assert_eq!(why(&world(pay.clone()), &ev(&[10]), &m), R_OUT_INCOME);
        assert_eq!(why(&world(pay), &ev(&[11]), &m), R_IN_INCOME);
        let mut back = pair();
        back[1].category = vec!["Refund".into()];
        assert_eq!(why(&world(back.clone()), &ev(&[10]), &m), R_OUT_REFUND);
        assert_eq!(why(&world(back), &ev(&[11]), &m), R_IN_REFUND);
        // Taken by another fix.
        let mut taken = ev(&[10, 11]);
        taken.taken.insert("g10".into());
        assert_eq!(why(&world(pair()), &taken, &m), R_TAKEN);
        // A category you chose, then no transfer mark or text.
        let mut hand = pair();
        hand[1].category = vec!["Gifts".into()];
        assert_eq!(why(&world(hand), &e, &m), ap::R_HAND);
        let none = PairEvidence {
            proven: [(10, Vec::new()), (11, Vec::new())].into_iter().collect(),
            ..Default::default()
        };
        assert_eq!(why(&world(pair()), &e, &none), ap::R_NO_TEXT);
    }

    #[test]
    fn a_pair_is_joined_exactly_when_the_reason_is_ready() {
        let s = world(pair());
        let e = ev(&[10, 11]);
        let m = marked(&[10, 11]);
        assert_eq!(why(&s, &e, &m), R_READY);
        assert_eq!(run(&s, &e, &m).joins.len(), 1);
        for (e, m) in [(ev(&[10]), marked(&[10, 11])), (ev(&[10, 11]), PairEvidence::default())] {
            assert_ne!(why(&s, &e, &m), R_READY);
            assert!(run(&s, &e, &m).joins.is_empty());
        }
    }

    #[test]
    fn a_pair_with_one_bank_row_or_no_transfer_text_is_a_one_click_suggestion() {
        let s = world(pair());
        let m = marked(&[10, 11]);
        // One bank row.
        let text = click(&s, &ev(&[11]), &m).expect("one bank row: a click");
        assert!(text.contains("but no bank file shows that side"), "{text}");
        assert!(text.contains("within 3 %"), "{text}");
        // Both bank rows, no transfer mark or text: the click decides.
        let none = PairEvidence {
            proven: [(10, Vec::new()), (11, Vec::new())].into_iter().collect(),
            ..Default::default()
        };
        let text = click(&s, &ev(&[10, 11]), &none).expect("no transfer text: a click");
        assert!(text.contains("your click decides"), "{text}");
        // No bank row at all: no click.
        assert!(click(&s, &ev(&[]), &m).is_none());
        // The structure still holds: sizes 20 % apart, no click.
        let far = world(vec![row(10, 1, -13800, 5), row(11, 3, 8000, 6)]);
        assert!(click(&far, &ev(&[10, 11]), &m).is_none());
        // Two candidates: no click.
        let mut two = pair();
        two.push(row(12, 3, 10100, 5));
        assert!(click(&world(two), &ev(&[10, 11, 12]), &marked(&[10, 11, 12])).is_none());
        // A hand category, both rows backed: the click decides, the rule does not write.
        let mut hand = pair();
        hand[1].category = vec!["Gifts".into()];
        assert!(click(&world(hand), &ev(&[10, 11]), &m).is_some_and(|t| t.contains("a category you chose")));
    }

    #[test]
    fn the_suggestion_never_loosens_the_rule_it_only_asks() {
        // A held pair stays held: the suggestion changes no plan.
        let s = world(pair());
        let p = run(&s, &ev(&[11]), &marked(&[10, 11]));
        assert!(p.joins.is_empty());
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
