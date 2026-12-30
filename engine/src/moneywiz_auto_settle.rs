//! `moneywiz edit --fixes`: settle the transfers and card payments that bank
//! evidence proves, and say why each other one waits for the owner.
//!
//! Rule 1 (card payment): a transfer leg with no other half, and the one
//! plain deposit in the partner account that is its other half, are joined
//! into one transfer. The deposit may carry a category: a transfer has none,
//! so the join drops it, and that is allowed only when the owner did not
//! choose it (the bank file gave it, or it is a generic return category).
//! A category typed by hand holds the row.
//!
//! Evidence, all of it: the leg's link is empty or points to a row that is
//! gone; the deposit is the leg's only candidate and the leg is the deposit's
//! only candidate; both rows equal their own bank row; the two sit within
//! `MOVE_DAYS`; neither account is a gift or untracked account. Any doubt
//! holds the row with one named reason. Counts only are printed.
//!
//! The writer op is `to_transfers`, told which row is the withdrawal side
//! (`from_gid`): the leg stays, with its own date, payee, notes and ids, and
//! the plain deposit becomes the deposit side with its own. A second
//! run finds no one-sided leg, so it changes nothing.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::export::Txn;
use crate::moneywiz::{LinkState, MOVE_DAYS, MwTxn, Plan, Store, category_from_import};
use crate::moneywiz_edit::{ToTransfer, WriterPlan, dollars};

/// A top-level category that says "money came back", not a choice of the owner.
const GENERIC: [&str; 4] = ["return", "returns", "refund", "refunds"];

/// What the rules need to know about the bank and the config.
#[derive(Default, Clone)]
pub struct Evidence {
    /// MoneyWiz row pk -> the category the bank file gave its equal bank row
    /// (empty when the file gave none). A row is here only when it matches
    /// one bank row one to one with the same amount.
    pub backed: HashMap<i64, Vec<String>>,
    /// Accounts no rule touches: gift and untracked accounts.
    pub barred: HashSet<i64>,
    /// Row ids another fix already changes.
    pub taken: HashSet<String>,
}

impl Evidence {
    /// Reads the bank evidence from the sync plan.
    pub fn from_plan(
        store: &Store,
        bank: &[Txn],
        plan: &Plan,
        barred_names: &[&str],
        taken: HashSet<String>,
    ) -> Self {
        let mut backed = HashMap::new();
        for ap in &plan.accounts {
            for &(pk, i) in &ap.pairs {
                let (Some(t), Some(b)) = (store.txns.iter().find(|t| t.pk == pk), bank.get(i))
                else {
                    continue;
                };
                if t.cents == b.cents && (t.date - b.date).num_days().abs() <= MOVE_DAYS {
                    let cat = if b.category_from_file {
                        b.category.clone()
                    } else {
                        Vec::new()
                    };
                    backed.insert(pk, cat);
                }
            }
        }
        let bar = |n: &str| barred_names.iter().any(|b| b.eq_ignore_ascii_case(n));
        let barred = store
            .accounts
            .iter()
            .filter(|a| {
                bar(&a.name)
                    || plan
                        .accounts
                        .iter()
                        .any(|ap| ap.mw == a.pk && bar(&ap.export_account))
            })
            .map(|a| a.pk)
            .collect();
        Evidence {
            backed,
            barred,
            taken,
        }
    }
}

/// One join: the one-sided leg and the plain deposit that is its other half.
pub struct Join<'a> {
    pub leg: &'a MwTxn,
    pub plain: &'a MwTxn,
    /// The join drops a category the bank file gave or a generic one.
    pub dropped_category: bool,
}

/// A transfer has no category. True when the one on `p` is not the owner's
/// choice: the bank file gave it, or it is a generic return category.
pub(crate) fn category_may_go(p: &MwTxn, ev: &Evidence) -> bool {
    let ours = category_from_import(p, ev.backed.get(&p.pk).map(Vec::as_slice));
    // Only a top-level Return or Refund: "Tax > Refund" is a choice.
    let generic = matches!(p.category.as_slice(), [c] if GENERIC.contains(&c.to_lowercase().as_str()));
    p.category.is_empty() || ours || generic
}

#[derive(Default)]
pub struct Settled<'a> {
    pub joins: Vec<Join<'a>>,
    /// Why a leg waits for the owner, and how many.
    pub held: BTreeMap<&'static str, usize>,
}

/// Rule 1: card payments and other one-sided legs with one proven partner.
pub fn card_payments<'a>(
    store: &'a Store,
    links: &HashMap<i64, LinkState>,
    ev: &Evidence,
) -> Settled<'a> {
    card_payments_with_exports(store, links, ev, None)
}

/// Only the edit check can use issuer evidence from a skipped statement span.
/// Other rules keep their original one-to-one matches.
pub fn card_payments_with_exports<'a>(
    store: &'a Store,
    links: &HashMap<i64, LinkState>,
    ev: &Evidence,
    source: Option<(&crate::inbox::Inbox, &Plan)>,
) -> Settled<'a> {
    let mut out = Settled::default();
    let one_sided = |t: &MwTxn| {
        t.entity.starts_with("Transfer")
            && matches!(links.get(&t.pk), Some(LinkState::Empty))
    };
    // Plain rows that could be the other half of a leg.
    let candidates = |m: &MwTxn| -> Vec<&'a MwTxn> {
        let Some(other) = m.other_account else {
            return Vec::new();
        };
        store
            .txns
            .iter()
            .filter(|p| {
                crate::moneywiz::plain_mw_row(p)
                    && p.account == other
                    && p.cents == -m.cents
                    && (p.date - m.date).num_days().abs() <= MOVE_DAYS
            })
            .collect()
    };
    // Every row of any kind in `account` that equals `cents` within the
    // window of `day`: linked legs and plain rows too.
    let rivals = |account: i64, cents: i64, day: chrono::NaiveDate| -> usize {
        store
            .txns
            .iter()
            .filter(|r| {
                r.account == account
                    && r.cents == cents
                    && !r.is_correction()
                    && (r.date - day).num_days().abs() <= MOVE_DAYS
            })
            .count()
    };
    let legs: Vec<&MwTxn> = store.txns.iter().filter(|t| one_sided(t)).collect();
    // A plain row two legs both want is not certain for either.
    let mut wanted: HashMap<i64, usize> = HashMap::new();
    for m in &legs {
        for p in candidates(m) {
            *wanted.entry(p.pk).or_default() += 1;
        }
    }
    for m in legs {
        if m.other_account.is_none() {
            continue;
        }
        let mut hold = |why: &'static str| *out.held.entry(why).or_default() += 1;
        let cands = candidates(m);
        let [p] = cands.as_slice() else {
            // No partner row is rule 2/3 or an owner question; two are
            // never chosen between.
            if cands.len() > 1 {
                hold("two or more equal rows could be the other half");
            }
            continue;
        };
        let (a, b) = (m.account, p.account);
        let proof = || {
            if !ev.backed.contains_key(&p.pk) {
                return Err("a row has no equal bank row");
            }
            if ev.backed.contains_key(&m.pk) {
                return Ok(());
            }
            let (inbox, plan) = source.ok_or("a row has no equal bank row")?;
            if links.values().any(|v| matches!(v, LinkState::To(id) if *id == m.pk || *id == p.pk)) {
                return Err("an existing transfer points to a proposed row");
            }
            crate::moneywiz::verify_gap_card(store, inbox, plan, m, p)
        };
        if rivals(b, -m.cents, m.date) != 1 || rivals(a, -p.cents, p.date) != 1 {
            hold("another equal row, of any kind, could be the other half");
        } else if ev.barred.contains(&a) || ev.barred.contains(&b) {
            hold("an account is a gift or untracked account");
        } else if wanted[&p.pk] != 1 {
            hold("two legs want the same row");
        } else if m.cents >= 0 {
            hold("the join needs the leg to send money and the plain row to receive it");
        } else if let Err(reason) = proof() {
            hold(reason);
        } else if !m.category.is_empty() {
            hold("the leg has a category the join would drop");
        } else if !m.memo.is_empty() && m.memo != p.memo {
            hold("the leg has a memo the join would drop");
        } else if m.gid.is_empty()
            || p.gid.is_empty()
            || ev.taken.contains(&m.gid)
            || ev.taken.contains(&p.gid)
        {
            hold("another fix already changes a row");
        } else if p.pending || m.pending {
            hold("a row is still pending");
        } else if store.account(a).map(|x| &x.currency) != store.account(b).map(|x| &x.currency) {
            hold("the accounts hold different currencies");
        } else {
            let dropped = !p.category.is_empty();
            if dropped {
                if !category_may_go(p, ev) {
                    hold("the plain row has a category the owner chose");
                    continue;
                }
            }
            out.joins.push(Join {
                leg: m,
                plain: p,
                dropped_category: dropped,
            });
        }
    }
    out
}

/// Restrict Rule 1 to issuer-confirmed chequing payments to credit cards.
/// Even a normal sync match needs two independent records in this mode.
pub fn issuer_card_payments<'a>(
    store: &'a Store,
    links: &HashMap<i64, LinkState>,
    ev: &Evidence,
    exports: &crate::inbox::Inbox,
    plan: &Plan,
) -> Settled<'a> {
    let mut result = card_payments_with_exports(store, links, ev, Some((exports, plan)));
    result.joins.retain(|j| {
        !links
            .values()
            .any(|v| matches!(v, LinkState::To(id) if *id == j.leg.pk || *id == j.plain.pk))
            && crate::moneywiz::verify_issuer_card(store, exports, plan, j.leg, j.plain, true)
                .is_ok()
    });
    result
}

/// Adds the joins to the writer plan: delete the leg, then turn the plain
/// deposit into a transfer from the leg's account. Returns the preview lines
/// (counts and reasons only).
pub fn apply(store: &Store, settled: &Settled, plan: &mut WriterPlan) -> Vec<String> {
    for j in &settled.joins {
        let (Some(from), Some(to)) = (store.account(j.leg.account), store.account(j.plain.account))
        else {
            continue;
        };
        plan.to_transfers.push(ToTransfer {
            gid: j.plain.gid.clone(),
            expect_amount: dollars(j.plain.cents),
            expect_date: j.plain.date.to_string(),
            from_name: from.name.clone(),
            account_name: to.name.clone(),
            // The leg stays: it keeps its own date, payee, notes and ids.
            from_gid: Some(j.leg.gid.clone()),
            from_expect_amount: Some(dollars(j.leg.cents)),
            from_expect_date: Some(j.leg.date.to_string()),
            fx: None,
        });
    }
    report(settled)
}

/// The preview: one line for the rule, counts per reason, no names.
pub fn report(settled: &Settled) -> Vec<String> {
    let n = settled.joins.len();
    let cat = settled.joins.iter().filter(|j| j.dropped_category).count();
    if n == 0 && settled.held.is_empty() {
        return Vec::new();
    }
    let mut line = format!(
        "Auto-settle, card payments: {n} joined into one transfer ({cat} with a category the bank gave or a generic one dropped)"
    );
    for (why, c) in &settled.held {
        line.push_str(&format!("; {c} held, {why}"));
    }
    vec![line]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moneywiz::ADDED_MEMO;
    use chrono::NaiveDate;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, d).unwrap()
    }

    fn acct(pk: i64, name: &str) -> crate::moneywiz::Account {
        crate::moneywiz::Account {
            pk,
            name: name.into(),
            kind: "CashAccount".into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: format!("a{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn row(pk: i64, account: i64, entity: &str, cents: i64, d: u32) -> MwTxn {
        MwTxn {
            pk,
            account,
            entity: entity.into(),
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

    /// Chequing (1) sends 80.00 to the card (2): the leg is one-sided, the
    /// card holds a plain deposit.
    fn world(extra: Vec<MwTxn>) -> Store {
        let mut leg = row(10, 1, "TransferWithdrawTransaction", -8000, 5);
        leg.other_account = Some(2);
        let plain = row(11, 2, "DepositTransaction", 8000, 6);
        let mut txns = vec![leg, plain];
        txns.extend(extra);
        Store {
            file_name: String::new(),
            layout: String::new(),
            accounts: vec![acct(1, "Chequing"), acct(2, "Card")],
            txns,
            categories: Vec::new(),
            category_types: HashMap::new(),
            category_nodes: Default::default(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            trades: HashMap::new(),
            holdings: Vec::new(),
        }
    }

    fn links() -> HashMap<i64, LinkState> {
        HashMap::from([(10, LinkState::Empty)])
    }

    fn evidence() -> Evidence {
        Evidence {
            backed: HashMap::from([(10, vec![]), (11, vec![])]),
            ..Default::default()
        }
    }

    fn cat(store: &mut Store, name: &[&str], memo: &str) {
        let p = store.txns.iter_mut().find(|t| t.pk == 11).unwrap();
        p.category = name.iter().map(|s| s.to_string()).collect();
        p.memo = memo.into();
    }

    #[test]
    fn a_proven_card_payment_is_joined() {
        let s = world(vec![]);
        let r = card_payments(&s, &links(), &evidence());
        assert_eq!(r.joins.len(), 1);
        assert!(r.held.is_empty());
    }

    #[test]
    fn a_generic_return_category_does_not_block_the_join() {
        let mut s = world(vec![]);
        cat(&mut s, &["Return"], "");
        let r = card_payments(&s, &links(), &evidence());
        assert_eq!(r.joins.len(), 1);
        assert!(r.joins[0].dropped_category);
    }

    #[test]
    fn a_category_the_bank_gave_to_a_row_cashcast_added_does_not_block_it() {
        let mut s = world(vec![]);
        cat(&mut s, &["Transfers", "Card"], ADDED_MEMO);
        let mut ev = evidence();
        ev.backed
            .insert(11, vec!["transfers".into(), "card".into()]);
        let r = card_payments(&s, &links(), &ev);
        assert_eq!(r.joins.len(), 1);
    }

    #[test]
    fn a_category_chosen_by_hand_holds_the_row() {
        let mut s = world(vec![]);
        cat(&mut s, &["Food", "Groceries"], "");
        let r = card_payments(&s, &links(), &evidence());
        assert!(r.joins.is_empty());
        assert_eq!(r.held["the plain row has a category the owner chose"], 1);
        // Added by cashcast, but the owner changed the category since.
        let mut s = world(vec![]);
        cat(&mut s, &["Food", "Groceries"], ADDED_MEMO);
        let mut ev = evidence();
        ev.backed.insert(11, vec!["Transfers".into()]);
        assert!(card_payments(&s, &links(), &ev).joins.is_empty());
    }

    #[test]
    fn two_candidates_hold_the_row() {
        let s = world(vec![row(12, 2, "DepositTransaction", 8000, 4)]);
        let mut ev = evidence();
        ev.backed.insert(12, vec![]);
        let r = card_payments(&s, &links(), &ev);
        assert!(r.joins.is_empty());
        assert_eq!(r.held["two or more equal rows could be the other half"], 1);
    }

    #[test]
    fn a_row_with_no_bank_row_holds_the_join() {
        let s = world(vec![]);
        for gone in [10, 11] {
            let mut ev = evidence();
            ev.backed.remove(&gone);
            let r = card_payments(&s, &links(), &ev);
            assert!(r.joins.is_empty());
            assert_eq!(r.held["a row has no equal bank row"], 1);
        }
    }

    #[test]
    fn a_gift_or_untracked_account_holds_the_join() {
        let s = world(vec![]);
        for pk in [1, 2] {
            let mut ev = evidence();
            ev.barred.insert(pk);
            let r = card_payments(&s, &links(), &ev);
            assert!(r.joins.is_empty());
            assert_eq!(r.held["an account is a gift or untracked account"], 1);
        }
    }

    #[test]
    fn a_row_outside_the_day_window_or_with_another_amount_is_no_candidate() {
        let mut s = world(vec![]);
        s.txns[1].date = day(20);
        assert!(card_payments(&s, &links(), &evidence()).joins.is_empty());
        let mut s = world(vec![]);
        s.txns[1].cents = 7900;
        assert!(card_payments(&s, &links(), &evidence()).joins.is_empty());
    }

    #[test]
    fn a_leg_linked_to_a_row_holds_nothing_and_changes_nothing() {
        let s = world(vec![]);
        let l = HashMap::from([(10, LinkState::To(99))]);
        let r = card_payments(&s, &l, &evidence());
        assert!(r.joins.is_empty() && r.held.is_empty());
        let skipped = HashMap::from([(10, LinkState::Skipped)]);
        assert!(card_payments(&s, &skipped, &evidence()).joins.is_empty());
    }

    #[test]
    fn two_legs_that_want_one_row_hold_both() {
        let mut other = row(13, 3, "TransferWithdrawTransaction", -8000, 5);
        other.other_account = Some(2);
        let mut s = world(vec![other]);
        s.accounts.push(acct(3, "Savings"));
        let mut l = links();
        l.insert(13, LinkState::Empty);
        let mut ev = evidence();
        ev.backed.insert(13, vec![]);
        let r = card_payments(&s, &l, &ev);
        assert!(r.joins.is_empty());
        assert_eq!(r.held["two legs want the same row"], 2);
    }

    #[test]
    fn a_memo_the_join_would_drop_holds_the_row() {
        let mut s = world(vec![]);
        s.txns[0].memo = "rent for the flat".into();
        let r = card_payments(&s, &links(), &evidence());
        assert!(r.joins.is_empty());
        assert_eq!(r.held["the leg has a memo the join would drop"], 1);
    }

    #[test]
    fn a_row_another_fix_changes_is_left_alone() {
        let s = world(vec![]);
        let mut ev = evidence();
        ev.taken.insert("g11".into());
        assert!(card_payments(&s, &links(), &ev).joins.is_empty());
    }

    #[test]
    fn the_plan_keeps_the_leg_as_the_withdrawal_and_turns_the_deposit_into_a_transfer() {
        let s = world(vec![]);
        let r = card_payments(&s, &links(), &evidence());
        let mut plan = crate::moneywiz_edit::WriterPlan::default();
        let lines = apply(&s, &r, &mut plan);
        // No delete: the leg keeps its own date, payee, notes and ids.
        assert!(plan.rows.is_empty());
        assert_eq!(plan.to_transfers.len(), 1);
        let t = &plan.to_transfers[0];
        assert_eq!(t.gid, "g11");
        assert_eq!(t.expect_date, "2026-09-06");
        assert_eq!(t.from_gid.as_deref(), Some("g10"));
        assert_eq!(t.from_expect_date.as_deref(), Some("2026-09-05"));
        assert_eq!(t.from_expect_amount, Some(-80.0));
        assert_eq!(t.from_name, "Chequing");
        assert_eq!(t.account_name, "Card");
        let text = lines.join("\n");
        assert!(text.contains("1 joined"), "{text}");
        assert!(!text.contains("CANARY") && !text.contains("80"), "{text}");
    }

    #[test]
    fn a_category_under_another_parent_is_a_choice_even_when_it_ends_in_refund() {
        let mut s = world(vec![]);
        cat(&mut s, &["Tax", "Refund"], "");
        let r = card_payments(&s, &links(), &evidence());
        assert!(r.joins.is_empty());
        assert_eq!(r.held["the plain row has a category the owner chose"], 1);
        let mut s = world(vec![]);
        cat(&mut s, &["Refund"], "");
        assert_eq!(card_payments(&s, &links(), &evidence()).joins.len(), 1);
    }

    #[test]
    fn a_linked_leg_or_a_plain_withdrawal_that_equals_the_row_holds_the_join() {
        // Another leg in the card, already linked, equals the leg.
        let mut linked = row(14, 2, "TransferDepositTransaction", 8000, 5);
        linked.other_account = Some(3);
        let s = world(vec![linked]);
        let mut l = links();
        l.insert(14, LinkState::To(99));
        let r = card_payments(&s, &l, &evidence());
        assert!(r.joins.is_empty());
        // A plain withdrawal in the leg's account equals the deposit.
        let s = world(vec![row(15, 1, "WithdrawTransaction", -8000, 6)]);
        let r = card_payments(&s, &links(), &evidence());
        assert!(r.joins.is_empty());
        assert_eq!(
            r.held["another equal row, of any kind, could be the other half"],
            1
        );
    }

    #[test]
    fn a_leg_whose_link_points_to_a_gone_row_is_left_for_the_writer_to_refuse() {
        let s = world(vec![]);
        let l = HashMap::from([(10, LinkState::Missing)]);
        assert!(card_payments(&s, &l, &evidence()).joins.is_empty());
    }

    #[test]
    fn a_member_row_the_rules_already_convert_is_not_converted_twice() {
        // The plain deposit is also a payroll "member" row of its account.
        let mut s = world(vec![]);
        s.txns[1].text = "PAY (member)".into();
        s.accounts[1].name = "Pension".into();
        let r = card_payments(&s, &links(), &evidence());
        let mut plan = crate::moneywiz_edit::WriterPlan::default();
        apply(&s, &r, &mut plan);
        assert_eq!(plan.to_transfers.len(), 1);
        let clear = std::collections::BTreeMap::from([("Pension".to_string(), "Clearing".to_string())]);
        s.accounts.push(acct(9, "Clearing"));
        s.accounts[2].net_worth = false;
        s.txns.push(row(12, 2, "DepositTransaction", 5000, 20));
        s.txns[2].text = "PAY (employer)".into();
        s.txns[2].date = day(6);
        let (n, _) = crate::moneywiz_edit::payroll_edits(&s, &clear, &HashMap::new(), &mut plan);
        assert_eq!(plan.to_transfers.iter().filter(|t| t.gid == "g11").count(), 1);
        assert_eq!(n.converted, 0);
    }

    #[test]
    fn a_second_run_after_the_join_changes_nothing() {
        // After the writer ran: the leg is gone and the card holds a linked
        // transfer pair (no plain row, no one-sided leg).
        let mut dep = row(21, 2, "TransferDepositTransaction", 8000, 6);
        dep.other_account = Some(1);
        let mut wd = row(22, 1, "TransferWithdrawTransaction", -8000, 6);
        wd.other_account = Some(2);
        let mut s = world(vec![dep, wd]);
        s.txns.retain(|t| t.pk != 10 && t.pk != 11);
        let l = HashMap::from([(21, LinkState::To(22)), (22, LinkState::To(21))]);
        let r = card_payments(&s, &l, &evidence());
        assert!(r.joins.is_empty() && r.held.is_empty());
        let mut plan = crate::moneywiz_edit::WriterPlan::default();
        assert!(apply(&s, &r, &mut plan).is_empty());
        assert!(plan.rows.is_empty() && plan.to_transfers.is_empty());
    }

    /// The store after the writer ran on `world`: the leg (kept, or rebuilt
    /// under `leg_gid`) and a new transfer deposit, linked both ways.
    fn after(leg_gid: &str, leg_day: u32) -> (Store, HashMap<i64, LinkState>) {
        let mut leg = row(10, 1, "TransferWithdrawTransaction", -8000, leg_day);
        leg.gid = leg_gid.into();
        leg.other_account = Some(2);
        let mut dep = row(31, 2, "TransferDepositTransaction", 8000, 6);
        dep.other_account = Some(1);
        let mut s = world(vec![]);
        s.txns = vec![leg, dep];
        (s, HashMap::from([(10, LinkState::To(31)), (31, LinkState::To(10))]))
    }

    fn planned() -> crate::moneywiz_edit::WriterPlan {
        let s = world(vec![]);
        let r = card_payments(&s, &links(), &evidence());
        let mut plan = crate::moneywiz_edit::WriterPlan::default();
        apply(&s, &r, &mut plan);
        plan
    }

    #[test]
    fn verify_accepts_a_leg_in_place_linked_both_ways() {
        let (s, l) = after("g10", 5);
        let plan = planned();
        assert_eq!(crate::moneywiz_edit::verify(&s, &plan).1, 0);
        assert!(crate::moneywiz_edit::verify_links(&s, &plan, &l).is_empty());
    }

    #[test]
    fn verify_fails_a_link_in_one_direction_only() {
        let (s, mut l) = after("g10", 5);
        l.insert(31, LinkState::Empty);
        assert_eq!(crate::moneywiz_edit::verify_links(&s, &planned(), &l).len(), 1);
        let (s, mut l) = after("g10", 5);
        l.insert(10, LinkState::Empty);
        assert_eq!(crate::moneywiz_edit::verify_links(&s, &planned(), &l).len(), 1);
    }

    #[test]
    fn verify_fails_a_leg_on_the_wrong_day() {
        let (s, _) = after("g10", 4);
        assert_eq!(crate::moneywiz_edit::verify(&s, &planned()).1, 1);
    }

    #[test]
    fn a_plain_withdrawal_rebuilt_as_a_transfer_withdrawal_verifies_at_the_plan_level() {
        // The page's pick (a plain withdrawal as `from_gid`): the old row is
        // gone and a new transfer withdrawal holds its day and amount.
        let (s, l) = after("g77", 5);
        let mut plan = planned();
        plan.to_transfers[0].from_gid = Some("g99".into());
        assert_eq!(crate::moneywiz_edit::verify(&s, &plan).1, 0);
        assert!(crate::moneywiz_edit::verify_links(&s, &plan, &l).is_empty());
        // The plan survives the file the writer reads.
        let json = serde_json::to_string(&plan).unwrap();
        let back: crate::moneywiz_edit::WriterPlan = serde_json::from_str(&json).unwrap();
        assert_eq!(back.to_transfers[0].from_gid.as_deref(), Some("g99"));
        // Not rebuilt: the old plain row still stands.
        let mut kept = s.clone();
        kept.txns.push(row(98, 1, "WithdrawTransaction", -8000, 5));
        kept.txns[2].gid = "g99".into();
        assert_eq!(crate::moneywiz_edit::verify(&kept, &plan).1, 1);
    }

    #[test]
    fn a_row_another_edit_changes_is_skipped_and_counted() {
        let s = world(vec![]);
        for gid in ["g10", "g11"] {
            let mut ev = evidence();
            ev.taken.insert(gid.into());
            let r = card_payments(&s, &links(), &ev);
            assert!(r.joins.is_empty());
            assert_eq!(r.held["another fix already changes a row"], 1);
            assert!(report(&r)[0].contains("1 held, another fix already changes a row"));
        }
    }
}
