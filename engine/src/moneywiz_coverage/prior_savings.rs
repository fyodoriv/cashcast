//! Verify old transfers without linking an earlier export to the sync plan.
//! Only the set of covered transaction IDs for this coverage run can change.
use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::NaiveDate;

use crate::config::{MoneyWiz, PriorSavings};
use crate::inbox::Inbox;
use crate::moneywiz::{self, Account, AccountPlan, LinkState, MwTxn, Plan, Store};

fn only<T>(mut rows: impl Iterator<Item = T>) -> Option<T> {
    let row = rows.next()?;
    rows.next().is_none().then_some(row)
}

struct Evidence<'a> {
    store: &'a Store,
    inbox: &'a Inbox,
    plan: &'a Plan,
    links: HashMap<i64, LinkState>,
    amounts: HashMap<i64, i64>,
}

impl Evidence<'_> {
    fn linked(&self, account: &Account) -> Option<&AccountPlan> {
        let plan = only(self.plan.accounts.iter().filter(|p| p.mw == account.pk))?;
        (plan.from.is_some()
            && !plan
                .note
                .as_deref()
                .is_some_and(|s| s.starts_with("skipped")))
        .then_some(plan)
    }

    /// A statement gap suppresses the usual pair. Neither bank entry nor
    /// the exact withdrawal may be in use for another sync decision.
    fn claimed(&self, withdrawal: i64, rows: [usize; 2]) -> bool {
        rows.iter()
            .any(|i| self.plan.gift.contains_key(i) || self.plan.skip_repair.contains(i))
            || self.plan.accounts.iter().any(|ap| {
                ap.pairs
                    .iter()
                    .chain(&ap.fix)
                    .any(|(pk, i)| *pk == withdrawal || rows.contains(i))
                    || ap.add.iter().any(|i| rows.contains(i))
                    || ap.conflicts.iter().any(|c| {
                        c.candidates.contains(&withdrawal)
                            || c.rows.iter().any(|i| rows.contains(i))
                    })
                    || ap.matched_mw.contains(&withdrawal)
                    || ap.stand_in.contains(&withdrawal)
                    || ap.only_in_moneywiz.contains(&withdrawal)
                    || ap.reconcile.contains(&withdrawal)
            })
    }

    fn verify(
        &self,
        rule: &PriorSavings,
        account: &Account,
        today: NaiveDate,
        covered: &mut HashSet<i64>,
    ) -> Option<String> {
        let from = only(
            self.store
                .accounts
                .iter()
                .filter(|a| a.name == rule.from_account),
        )?;
        let sender = self.linked(from)?;
        let current = self.linked(account)?;
        let start = rule.start.parse::<NaiveDate>().ok()?;
        let end = rule.end.parse::<NaiveDate>().ok()?;
        let currency = &account.currency;
        if account.kind != "BankSavingAccount"
            || from.kind != "BankChequeAccount"
            || currency.len() != 3
            || !currency.bytes().all(|b| b.is_ascii_uppercase())
            || from.currency != *currency
            || sender.export_account == current.export_account
            || !self.plan.unlinked_exports.contains(&rule.prior_export)
            || start > end
            || end > today
            || end >= current.from?
            || self
                .inbox
                .txns
                .iter()
                .any(|t| t.account == current.export_account && t.date <= end)
        {
            return None;
        }
        let window = start..=end;
        let spans = if sender.stood_in.is_empty() {
            vec![]
        } else {
            let statements =
                crate::moneywiz_diagnose::statements(self.inbox, &sender.export_account);
            crate::moneywiz_diagnose::stand_in_spans(&statements, |d| {
                self.store.balance_on(from.pk, d)
            })
        };
        let near = |a: NaiveDate, b: NaiveDate| (a - b).num_days().abs() <= 2;
        let plain = |t: &MwTxn| {
            !t.is_correction()
                && !t.pending
                && !t.fixed_amount
                && !t.split
                && self.amounts.get(&t.pk) == Some(&t.cents)
        };
        let mut verified = 0;
        let mut reasons = BTreeMap::new();
        for deposit in self.store.txns.iter().filter(|t| {
            t.account == account.pk
                && t.entity == "TransferDepositTransaction"
                && t.other_account == Some(from.pk)
                && t.cents > 0
                && window.contains(&t.date)
        }) {
            if covered.contains(&deposit.pk) {
                continue;
            }
            // Require a unique candidate before checking labels or filtering out
            // pending rows. A conflicting record must never break a tie.
            let mut prove = || -> Result<(), &'static str> {
                let (credit_index, credit) =
                    only(self.inbox.txns.iter().enumerate().filter(|(_, t)| {
                        t.account == rule.prior_export
                            && t.cents == deposit.cents
                            && near(t.date, deposit.date)
                    }))
                    .ok_or("missing or ambiguous bank deposits")?;
                let destination = self.inbox.files[credit.file]
                    .ofx_transfer_ends
                    .get(&credit.fingerprint)
                    .ok_or("missing savings type or currency")?;
                if !window.contains(&credit.date) || credit.currency != *currency {
                    return Err("unconfirmed savings dates or currency");
                }
                let (index, debit) = only(self.inbox.txns.iter().enumerate().filter(|(_, t)| {
                    t.account == sender.export_account
                        && t.cents == -credit.cents
                        && t.date == credit.date
                }))
                .ok_or("missing or ambiguous bank withdrawals")?;
                let file = &self.inbox.files[debit.file];
                // The checking CSV lacks currency. Check its linked account
                // against the explicit currency of the savings statement.
                let origin = match file.format.as_str() {
                    "OFX" if debit.currency == *currency => file
                        .ofx_transfer_ends
                        .get(&debit.fingerprint)
                        .ok_or("missing checking or debit type")?
                        .tail
                        .as_str(),
                    "scotiabank-csv"
                        if debit.currency.is_empty() || debit.currency == *currency =>
                    {
                        let label = &sender.export_account;
                        label.get(label.len().saturating_sub(4)..).unwrap_or("")
                    }
                    _ => return Err("unconfirmed checking format or currency"),
                };
                // Count both problems when neither bank's label is sufficient.
                let receiving =
                    moneywiz::prior_transfer_label(credit, origin, Some(destination.name));
                let sending = moneywiz::prior_transfer_label(debit, &destination.tail, None);
                if let (Err(receiver), Err(_)) = (receiving, sending) {
                    *reasons.entry(receiver).or_insert(0) += 1;
                }
                sending?;
                receiving?;
                let leg = |id, cents| {
                    only(self.store.txns.iter().filter(|t| {
                        t.account == id && t.cents == cents && near(t.date, credit.date)
                    }))
                };
                let withdrawal =
                    leg(from.pk, debit.cents).ok_or("ambiguous MoneyWiz withdrawals")?;
                if leg(account.pk, deposit.cents).map(|t| t.pk) != Some(deposit.pk)
                    || !plain(deposit)
                    || !plain(withdrawal)
                    || !window.contains(&withdrawal.date)
                    || withdrawal.entity != "TransferWithdrawTransaction"
                    || withdrawal.other_account != Some(account.pk)
                {
                    return Err("unconfirmed MoneyWiz pairs");
                }
                if self.links.get(&deposit.pk) != Some(&LinkState::To(withdrawal.pk))
                    || self.links.get(&withdrawal.pk) != Some(&LinkState::To(deposit.pk))
                {
                    return Err("missing or conflicting MoneyWiz links");
                }
                if sender.pairs.contains(&(withdrawal.pk, index)) {
                    return Ok(());
                }
                if !sender.stood_in.contains(&withdrawal.pk) {
                    return Err("unmatched checking withdrawals");
                }
                if !spans.iter().any(|&(start, end)| {
                    let span = start..=end;
                    span.contains(&withdrawal.date) && span.contains(&debit.date)
                }) {
                    return Err("checking dates outside explained gap");
                }
                if self.claimed(withdrawal.pk, [index, credit_index]) {
                    return Err("other claims on gap transfers");
                }
                Ok(())
            };
            match prove() {
                Ok(()) => {
                    covered.insert(deposit.pk);
                    verified += 1;
                }
                Err(reason) => *reasons.entry(reason).or_insert(0) += 1,
            }
        }
        let mut summary = format!(" + {verified} transfers verified from prior savings");
        for (reason, count) in reasons {
            summary.push_str(&format!(", {reason} ({count})"));
        }
        Some(summary)
    }
}

pub(super) fn check(
    store: &Store,
    inbox: &Inbox,
    cfg: Option<&MoneyWiz>,
    today: NaiveDate,
    plan: &Plan,
    covered: &mut HashSet<i64>,
) -> BTreeMap<i64, String> {
    let mut reports = BTreeMap::new();
    let Some(cfg) = cfg.filter(|c| !c.prior_savings.is_empty()) else {
        return reports;
    };
    let evidence = Evidence {
        store,
        inbox,
        plan,
        links: moneywiz::find_db(Some(cfg))
            .and_then(|db| moneywiz::transfer_links(&db, store))
            .unwrap_or_default(),
        amounts: moneywiz::corrected(store),
    };
    for rule in &cfg.prior_savings {
        let Some(account) = only(store.accounts.iter().filter(|a| a.name == rule.account)) else {
            continue;
        };
        let unique = cfg
            .prior_savings
            .iter()
            .filter(|r| r.account == rule.account || r.prior_export == rule.prior_export)
            .count()
            == 1;
        let summary = if unique {
            evidence.verify(rule, account, today, covered)
        } else {
            None
        };
        reports.insert(
            account.pk,
            summary.unwrap_or_else(|| " + prior savings source or date range unconfirmed".into()),
        );
    }
    reports
}
