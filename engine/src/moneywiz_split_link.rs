//! `moneywiz edit --fixes`: separate a transfer whose two linked sides are
//! two different moves.
//!
//! MoneyWiz can link a withdrawal to a deposit of another amount. When the
//! bank files show both rows are real, no side is a copy: the withdrawal's
//! own other side is a plain deposit somewhere else, and the linked deposit
//! came from another account. The rule links the withdrawal to its own plain
//! deposit. The other deposit stays as it is and only loses the link.
//!
//! Evidence, all of it: the two legs name each other, hold one currency and
//! different amounts; both legs and the plain deposit equal their own bank
//! row (for the deposit that stays, the bank file itself may show it, see
//! `in_the_bank_file`); the plain deposit is the only row of any kind that could be the
//! withdrawal's other side, and the withdrawal is the only one of its amount;
//! the deposit that stays has exactly one equal and opposite bank row, in an
//! export declared as a former savings account (`[[moneywiz.prior_savings]]`).
//! Any doubt holds the link with one named reason. Counts only are printed.
//!
//! The writer op is `relinks` with `kept_amount`. A second run finds no such
//! pair, so it changes nothing.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::export::Txn;
use crate::moneywiz::{LinkState, MOVE_DAYS, MwTxn, Store, plain_mw_row};
use crate::moneywiz_auto_settle::{Evidence, category_may_go};
use crate::moneywiz_edit::{Relink, WriterPlan, dollars, never_moves};

#[derive(Default)]
pub struct Split {
    pub relinks: Vec<Relink>,
    /// Why a link waits for the owner, and how many.
    pub held: BTreeMap<&'static str, usize>,
}

/// Whether the bank file holds the row, read straight from the file. The sync
/// matches no row in a span with a missing statement, though another file can
/// hold it. So the proof is stricter: the same day, one bank row and one
/// MoneyWiz row of that amount within `MOVE_DAYS`.
fn in_the_bank_file(store: &Store, t: &MwTxn, bank: &[Txn], exports: &[(i64, &str)]) -> bool {
    let close = |day: chrono::NaiveDate| (day - t.date).num_days().abs() <= MOVE_DAYS;
    let rows: Vec<&Txn> = bank
        .iter()
        .filter(|b| {
            b.cents == t.cents
                && close(b.date)
                && exports.contains(&(t.account, b.account.as_str()))
        })
        .collect();
    let same = store
        .txns
        .iter()
        .filter(|o| o.account == t.account && o.cents == t.cents && close(o.date))
        .count();
    matches!(rows.as_slice(), [b] if b.date == t.date) && same == 1
}

/// Finds the links to separate. `exports` pairs each MoneyWiz account with the
/// name of its bank export; `former` names the exports of the owner's former
/// savings accounts.
pub fn find(
    store: &Store,
    links: &HashMap<i64, LinkState>,
    ev: &Evidence,
    bank: &[Txn],
    exports: &[(i64, &str)],
    former: &HashSet<&str>,
) -> Split {
    let mut out = Split::default();
    let mut used: HashSet<i64> = HashSet::new();
    for w in &store.txns {
        if w.entity != "TransferWithdrawTransaction" || w.cents >= 0 {
            continue;
        }
        let Some(LinkState::To(id)) = links.get(&w.pk) else {
            continue;
        };
        let Some(d) = store.txns.iter().find(|d| {
            d.pk == *id
                && d.entity == "TransferDepositTransaction"
                && d.cents > 0
                && links.get(&d.pk) == Some(&LinkState::To(w.pk))
        }) else {
            continue;
        };
        if d.cents == -w.cents {
            continue;
        }
        let near = |t: &MwTxn, o: &MwTxn| (t.date - o.date).num_days().abs() <= MOVE_DAYS;
        // Every row of any kind that could be the withdrawal's other side.
        let sides: Vec<&MwTxn> = store
            .txns
            .iter()
            .filter(|p| {
                p.account != w.account && p.cents == -w.cents && !p.is_correction() && near(p, w)
            })
            .collect();
        if sides.is_empty() {
            continue;
        }
        let mut hold = |why: &'static str| *out.held.entry(why).or_default() += 1;
        let [p] = sides.as_slice() else {
            hold("two or more equal rows could be the withdrawal's other side");
            continue;
        };
        let senders = store
            .txns
            .iter()
            .filter(|t| t.account != p.account && t.cents == w.cents && near(t, p))
            .count();
        let source: Vec<&Txn> = bank
            .iter()
            .filter(|b| b.cents == -d.cents && (b.date - d.date).num_days().abs() <= MOVE_DAYS)
            .collect();
        let rows = [w, d, *p];
        let currency = |t: &MwTxn| store.account(t.account).map(|a| a.currency.as_str());
        if !plain_mw_row(p) || p.other_account.is_some() || p.account == d.account {
            hold("the withdrawal's other side is not a plain deposit in a third account");
        } else if senders != 1 {
            hold("another withdrawal could belong to the plain deposit");
        } else if [w, *p].iter().any(|t| !ev.backed.contains_key(&t.pk))
            || !(ev.backed.contains_key(&d.pk) || in_the_bank_file(store, d, bank, exports))
        {
            hold("a row has no equal bank row");
        } else if !matches!(source.as_slice(), [b] if former.contains(b.account.as_str())) {
            hold("the other deposit has no single source in a declared former savings account");
        } else if rows.iter().any(|t| ev.barred.contains(&t.account)) {
            hold("an account is a gift or untracked account");
        } else if never_moves(store, &rows).is_some() {
            hold("an investment account or a holding is never moved");
        } else if currency(w) != currency(p) || currency(w) != currency(d) {
            hold("the accounts hold different currencies");
        } else if rows.iter().any(|t| t.pending) {
            hold("a row is still pending");
        } else if rows
            .iter()
            .any(|t| t.gid.is_empty() || ev.taken.contains(&t.gid))
            || !used.insert(p.pk)
        {
            hold("another fix already changes a row");
        } else if !category_may_go(p, ev) {
            hold("the plain deposit has a category the owner chose");
        } else {
            out.relinks.push(Relink {
                gid: p.gid.clone(),
                expect_amount: dollars(p.cents),
                expect_date: p.date.to_string(),
                sender_gid: w.gid.clone(),
                sender_expect_amount: dollars(w.cents),
                sender_expect_date: w.date.to_string(),
                false_gid: d.gid.clone(),
                false_expect_date: d.date.to_string(),
                kept_amount: Some(dollars(d.cents)),
            });
        }
    }
    out
}

/// Adds the changes to the writer plan. Returns the preview: counts and
/// reasons only.
pub fn apply(split: Split, plan: &mut WriterPlan) -> Vec<String> {
    let n = split.relinks.len();
    if n == 0 && split.held.is_empty() {
        return Vec::new();
    }
    let mut line = format!("Links between two different amounts: {n} to separate");
    for (why, c) in &split.held {
        line.push_str(&format!("; {c} held, {why}"));
    }
    plan.relinks.extend(split.relinks);
    vec![line]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moneywiz::Account;
    use chrono::NaiveDate;

    const FORMER: &str = "Savings CANARYOLD";

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 4, d).unwrap()
    }

    fn acct(pk: i64) -> Account {
        Account {
            pk,
            name: format!("CANARY{pk}"),
            kind: "CashAccount".into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: format!("a{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn row(pk: i64, account: i64, entity: &str, cents: i64, other: Option<i64>) -> MwTxn {
        MwTxn {
            pk,
            account,
            entity: entity.into(),
            date: day(8),
            cents,
            text: "ZQ CANARYPAYEE".into(),
            memo: String::new(),
            category: Vec::new(),
            category_kind: None,
            fixed_amount: false,
            split: false,
            other_account: other,
            holding: None,
            gid: format!("g{pk}"),
            pending: false,
        }
    }

    fn bank_row(account: &str, cents: i64) -> Txn {
        Txn {
            file: 0,
            account: account.into(),
            transfer: String::new(),
            category: Vec::new(),
            category_from_file: false,
            hint: crate::text::Hint::None,
            payee_key: 0,
            date: day(8),
            cents,
            currency: "CAD".into(),
            fingerprint: 0,
            proof: 0,
            text: String::new(),
        }
    }

    struct World {
        store: Store,
        links: HashMap<i64, LinkState>,
        ev: Evidence,
        bank: Vec<Txn>,
    }

    /// Account 1 sends 456.00, linked to a 123.00 deposit in account 2.
    /// Account 3 holds the plain 456.00 deposit. The 123.00 left `FORMER`.
    fn world() -> World {
        World {
            store: Store {
                file_name: String::new(),
                layout: String::new(),
                accounts: vec![acct(1), acct(2), acct(3)],
                txns: vec![
                    row(10, 1, "TransferWithdrawTransaction", -45600, Some(2)),
                    row(20, 2, "TransferDepositTransaction", 12300, Some(1)),
                    row(30, 3, "DepositTransaction", 45600, None),
                ],
                categories: Vec::new(),
                category_types: HashMap::new(),
                category_nodes: Default::default(),
                path_kinds: HashMap::new(),
                category_links: HashMap::new(),
                trades: HashMap::new(),
                holdings: Vec::new(),
            },
            links: HashMap::from([(10, LinkState::To(20)), (20, LinkState::To(10))]),
            ev: Evidence {
                backed: HashMap::from([(10, vec![]), (20, vec![]), (30, vec![])]),
                ..Default::default()
            },
            bank: vec![bank_row("CANARY2", 12300), bank_row(FORMER, -12300)],
        }
    }

    fn run(change: impl Fn(&mut World)) -> Split {
        let mut w = world();
        change(&mut w);
        let exports = [(1, "CANARY1"), (2, "CANARY2"), (3, "CANARY3")];
        find(
            &w.store,
            &w.links,
            &w.ev,
            &w.bank,
            &exports,
            &HashSet::from([FORMER]),
        )
    }

    #[test]
    fn a_proven_wrong_link_is_separated() {
        let s = run(|_| {});
        assert!(s.held.is_empty(), "{:?}", s.held);
        let [r] = s.relinks.as_slice() else {
            panic!("{} links", s.relinks.len())
        };
        assert_eq!(
            (r.gid.as_str(), r.sender_gid.as_str(), r.false_gid.as_str()),
            ("g30", "g10", "g20")
        );
        assert_eq!((r.expect_amount, r.kept_amount), (456.0, Some(123.0)));
        let mut plan = WriterPlan::default();
        let lines = apply(s, &mut plan);
        assert_eq!(plan.relinks.len(), 1);
        assert!(
            !lines[0].contains("CANARY") && !lines[0].contains("456"),
            "{lines:?}"
        );
    }

    /// The sync matched no row in a span with a missing statement.
    #[test]
    fn the_kept_deposit_may_be_proven_by_the_bank_file_itself() {
        let base = |w: &mut World| {
            w.ev.backed.remove(&20);
        };
        assert_eq!(run(base).relinks.len(), 1);
        let doubts: [fn(&mut World); 4] = [
            |w| w.bank[0].date = day(9),
            |w| w.bank[0].account = "CANARY3".into(),
            |w| w.bank.push(bank_row("CANARY2", 12300)),
            |w| {
                w.store
                    .txns
                    .push(row(21, 2, "DepositTransaction", 12300, None));
            },
        ];
        for doubt in doubts {
            let s = run(|w| {
                base(w);
                doubt(w);
            });
            assert!(s.relinks.is_empty());
            assert_eq!(s.held.len(), 1);
        }
        for pk in [10, 30] {
            let s = run(|w| {
                w.ev.backed.remove(&pk);
            });
            assert!(s.relinks.is_empty(), "row {pk}");
        }
    }

    #[test]
    fn a_true_pair_a_one_way_link_or_no_partner_is_left_alone() {
        for s in [
            run(|w| w.store.txns[1].cents = 45600),
            run(|w| {
                w.links.insert(20, LinkState::Empty);
            }),
            run(|w| {
                w.store.txns.remove(2);
            }),
            run(|w| w.store.txns[2].date = day(20)),
        ] {
            assert!(s.relinks.is_empty() && s.held.is_empty(), "{:?}", s.held);
        }
    }

    #[test]
    fn each_doubt_holds_the_link() {
        let cases: Vec<(&str, Split)> = vec![
            (
                "two or more",
                run(|w| {
                    w.store
                        .txns
                        .push(row(31, 2, "DepositTransaction", 45600, None));
                }),
            ),
            ("not a plain", run(|w| w.store.txns[2].split = true)),
            (
                "another withdrawal",
                run(|w| {
                    w.store
                        .txns
                        .push(row(11, 2, "WithdrawTransaction", -45600, None));
                }),
            ),
            (
                "no equal bank row",
                run(|w| {
                    w.ev.backed.remove(&30);
                }),
            ),
            (
                "no single source",
                run(|w| w.bank[1].account = "CANARYX".into()),
            ),
            (
                "no single source",
                run(|w| w.bank.push(bank_row("CANARY3", -12300))),
            ),
            ("no single source", run(|w| w.bank.truncate(1))),
            (
                "gift or untracked",
                run(|w| {
                    w.ev.barred.insert(3);
                }),
            ),
            (
                "investment",
                run(|w| w.store.accounts[2].kind = "InvestmentAccount".into()),
            ),
            (
                "different currencies",
                run(|w| w.store.accounts[1].currency = "USD".into()),
            ),
            ("pending", run(|w| w.store.txns[1].pending = true)),
            (
                "another fix",
                run(|w| {
                    w.ev.taken.insert("g30".into());
                }),
            ),
            (
                "the owner chose",
                run(|w| w.store.txns[2].category = vec!["Food".into(), "Groceries".into()]),
            ),
        ];
        for (why, s) in cases {
            assert!(s.relinks.is_empty(), "{why}");
            assert_eq!(s.held.len(), 1, "{why}");
            assert!(
                s.held.keys().all(|k| k.contains(why)),
                "{why}: {:?}",
                s.held
            );
        }
    }
}
