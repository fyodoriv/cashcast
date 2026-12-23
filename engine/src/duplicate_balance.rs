//! Closes a "possible duplicate group inside one file" with the MoneyWiz
//! balance, when the file itself has no running balance column.
//!
//! If one row of a group were a false copy, MoneyWiz would stand off the bank's
//! stated balance by exactly its amount. So a group closes only when all of
//! these hold (nothing is ever closed by amount or text):
//!
//! 1. The group's bank account maps to one MoneyWiz account, and every row of
//!    the group is matched there one to one.
//! 2. That account has no other unmatched, missing or changed row.
//! 3. A balance the bank stated (a file's, or `[moneywiz.balances]`) on or after
//!    the group's day equals the account's balance to the cent. A balance
//!    carried forward by later rows is no proof.
//! 4. The proof is not circular: the opening balance is 0 and no correction row
//!    set the total, or a stated balance from before the group also matched.
//!
//! An open group says which proof is missing. Counts only: no amount, payee or
//! account name beyond what the check already prints.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;

use crate::config::MoneyWiz;
use crate::inbox::Inbox;
use crate::moneywiz::{self, AccountPlan, Plan, Store};
use crate::summarize::{self, OpenDuplicate, Summary};

pub const M_NO_ACCOUNT: &str = "the bank account has no MoneyWiz account";
/// The group's rows are not matched one to one in MoneyWiz, in three causes
/// (counts only): the export read holds another number of rows than the
/// summary, some rows have no MoneyWiz pair, or some rows are in a conflict.
pub const M_READ_COUNT: &str = "the export read has";
pub const M_NO_PAIR: &str = "no MoneyWiz pair";
pub const M_CONFLICT: &str = "in a conflict";
/// Why a group is settled without the balance: the export read dropped its
/// rows (the account's own bank file covers those days), and that file holds
/// the same number of rows with that day and amount, and MoneyWiz holds it too.
pub const M_SETTLED: &str = "the account's own bank file and MoneyWiz hold each row";
pub const M_OTHER_ROWS: &str = "the account has other unmatched or missing rows";
pub const M_NO_BALANCE: &str = "no stated bank balance on or after the group's day";
pub const M_OFF: &str = "the account balance is not the stated bank balance";
pub const M_FITTED: &str = "the opening balance or a correction row may have been set to fit, and no earlier stated balance matched";

/// Reads MoneyWiz and the exports, as `moneywiz sync` does, and applies the
/// proof. No MoneyWiz or no exports: the groups stay open, unchanged. Nothing
/// is read when no group is open.
pub fn close_from_moneywiz(
    summary: &mut Summary,
    inbox_dir: &std::path::Path,
    cfg: &crate::config::Config,
) {
    if summary.open_duplicates.is_empty() {
        return;
    }
    let Ok(db) = moneywiz::find_db(cfg.moneywiz.as_ref()) else {
        return;
    };
    let (Ok(store), Ok(exports)) = (
        moneywiz::open(&db),
        crate::inbox::load_exports(inbox_dir, cfg),
    ) else {
        return;
    };
    if let Ok(plan) = moneywiz::plan(&store, &exports, cfg.moneywiz.as_ref()) {
        apply(summary, &store, &exports, &plan, cfg.moneywiz.as_ref());
    }
}

/// Closes the groups the balance proves and explains the others. Run after
/// `summarize`; `exports` and `plan` come from the same MoneyWiz sync read.
pub fn apply(
    summary: &mut Summary,
    store: &Store,
    exports: &Inbox,
    plan: &Plan,
    cfg: Option<&MoneyWiz>,
) {
    let mut open: Vec<OpenDuplicate> = Vec::new();
    let mut missing: BTreeMap<String, usize> = BTreeMap::new();
    let mut closed = 0usize;
    let mut settled = 0usize;
    for g in std::mem::take(&mut summary.open_duplicates) {
        match missing_proof(store, exports, plan, cfg, &g) {
            None => closed += 1,
            // The read dropped the group's rows, so the balance cannot be
            // computed: ask the account's own bank file instead.
            Some(why) if why.starts_with(M_READ_COUNT) => match own_file_rows(store, exports, plan, cfg, &g, why) {
                Ok(()) => settled += 1,
                Err(why) => {
                    *missing.entry(why).or_default() += 1;
                    open.push(g);
                }
            },
            Some(why) => {
                *missing.entry(why).or_default() += 1;
                open.push(g);
            }
        }
    }
    if let Some(c) = summary
        .checks
        .iter_mut()
        .find(|c| c.name == summarize::DUPLICATE_CHECK)
    {
        c.count = open.len();
        let months: BTreeSet<String> = open
            .iter()
            .map(|g| g.date.format("%Y-%m").to_string())
            .collect();
        let accounts: BTreeSet<String> = open
            .iter()
            .map(|g| account_label(&g.account, store, Some(plan), cfg))
            .collect();
        let mut detail = summarize::duplicate_detail(&months, &accounts);
        for (why, n) in &missing {
            detail.push_str(&format!("; balance proof missing ({n}): {why}"));
        }
        if closed > 0 {
            detail.push_str(&format!("; closed by the MoneyWiz balance: {closed}"));
        }
        if settled > 0 {
            detail.push_str(&format!("; settled, {M_SETTLED}: {settled}"));
        }
        c.detail = detail;
    }
    summary.open_duplicates = open;
}

/// The read dropped the group's rows because the account's own bank file
/// covers the day (`inbox::ALIAS_COVERED`). That other bank file decides:
/// the group closes only when it holds as many rows with that day and amount
/// (its text may differ between formats) and MoneyWiz holds that number too.
/// MoneyWiz alone is no proof: the sync adds each bank row it reads, so two
/// copies of one bank row make two MoneyWiz rows. Err: why it stays open.
fn own_file_rows(
    store: &Store,
    exports: &Inbox,
    plan: &Plan,
    cfg: Option<&MoneyWiz>,
    g: &OpenDuplicate,
    read_count: String,
) -> Result<(), String> {
    let account = export_account(&g.account, cfg);
    let Some(ap) = plan.accounts.iter().find(|a| a.export_account == account) else {
        return Err(M_NO_ACCOUNT.into());
    };
    let covered = exports.set_aside.iter().any(|s| {
        s.rule == crate::inbox::ALIAS_COVERED && s.account == account && s.date == g.date
    });
    if !covered {
        // No own file for the day: nothing else says how many rows the bank has.
        return Err(read_count);
    }
    let own = exports
        .txns
        .iter()
        .filter(|t| t.account == account && t.date == g.date && t.cents == g.key.cents)
        .filter(|t| t.currency == g.key.currency)
        .count();
    if own != g.rows {
        return Err(format!(
            "the account's own file has {own} {} where this file has {}",
            if own == 1 { "row" } else { "rows" },
            g.rows
        ));
    }
    let held = store
        .txns
        .iter()
        .filter(|t| {
            t.account == ap.mw && t.date == g.date && t.cents == g.key.cents && !t.is_correction()
        })
        .count();
    if held == g.rows {
        return Ok(());
    }
    Err(format!(
        "MoneyWiz holds {held} {} where the summary has {}",
        if held == 1 { "row" } else { "rows" },
        g.rows
    ))
}

/// The export account a group's name stands for: its alias target, else itself.
pub fn export_account(name: &str, cfg: Option<&MoneyWiz>) -> String {
    cfg.and_then(|c| crate::inbox::alias_target(&c.export_aliases, name))
        .unwrap_or_else(|| name.to_string())
}

/// None: the balance proves the group. Some: the proof that is missing.
pub fn missing_proof(
    store: &Store,
    exports: &Inbox,
    plan: &Plan,
    cfg: Option<&MoneyWiz>,
    g: &OpenDuplicate,
) -> Option<String> {
    // The group's export name may be an alias of the account the sync links
    // (`[moneywiz.export_aliases]`); `[moneywiz.accounts]` names the MoneyWiz
    // account of that target, as the plan's links do.
    let account = export_account(&g.account, cfg);
    let Some(ap) = plan.accounts.iter().find(|a| a.export_account == account) else {
        return Some(M_NO_ACCOUNT.into());
    };
    let rows: Vec<usize> = exports
        .txns
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            t.account == account
                && t.date == g.date
                && summarize::row_key(t) == g.key
                && moneywiz::from_bank(exports, t)
        })
        .map(|(i, _)| i)
        .collect();
    let in_conflict = |i: &usize| ap.conflicts.iter().any(|c| c.rows.contains(i));
    if rows.len() != g.rows {
        return Some(format!(
            "{M_READ_COUNT} {} {} where the summary has {}",
            rows.len(),
            if rows.len() == 1 { "row" } else { "rows" },
            g.rows
        ));
    }
    let conflicted = rows.iter().filter(|i| in_conflict(i)).count();
    let unpaired = rows
        .iter()
        .filter(|i| !in_conflict(i) && !ap.pairs.iter().any(|(_, j)| j == *i))
        .count();
    if unpaired > 0 {
        return Some(format!(
            "{unpaired} {} {M_NO_PAIR}",
            if unpaired == 1 { "row has" } else { "rows have" }
        ));
    }
    if conflicted > 0 {
        return Some(format!(
            "{conflicted} {} {M_CONFLICT}",
            if conflicted == 1 { "row is" } else { "rows are" }
        ));
    }
    if !ap.add.is_empty()
        || !ap.fix.is_empty()
        || !ap.only_in_moneywiz.is_empty()
        || !ap.conflicts.is_empty()
        || !ap.reconcile.is_empty()
        || !ap.stand_in.is_empty()
        || !ap.stood_in.is_empty()
        || !ap.span_fix.is_empty()
        || !ap.share_moves.is_empty()
        || !ap.trades.is_empty()
        || ap.note.is_some()
    {
        return Some(M_OTHER_ROWS.into());
    }
    let amounts = moneywiz::corrected(store);
    let stated = stated_balances(exports, cfg, store, ap);
    let matches = |cents: i64, day: NaiveDate| -> bool {
        if ap.from.is_some_and(|f| day < f) {
            return false;
        }
        let (diff, added) = moneywiz::sums_upto(store, exports, ap, &amounts, day);
        cents == store.balance_on(ap.mw, day) + added + diff + ap.trades_upto(Some(day))
    };
    let after: Vec<&(i64, NaiveDate)> = stated.iter().filter(|(_, d)| *d >= g.date).collect();
    if after.is_empty() {
        return Some(M_NO_BALANCE.into());
    }
    let day_hit = after.iter().find(|(c, d)| matches(*c, *d));
    let Some(&&(_, proof_day)) = day_hit else {
        return Some(M_OFF.into());
    };
    // Not circular: a hand-fitted opening balance or correction hides a false copy.
    let account = store.account(ap.mw);
    let fitted = account.is_some_and(|a| a.opening_cents != 0)
        || store
            .txns
            .iter()
            .any(|t| t.account == ap.mw && t.is_correction() && t.date <= proof_day);
    if fitted && !stated.iter().any(|(c, d)| *d < g.date && matches(*c, *d)) {
        return Some(M_FITTED.into());
    }
    None
}

/// Every balance the bank stated for the account: (cents, day). A balance with
/// no day is the day of the account's newest row. Never carried forward.
fn stated_balances(
    exports: &Inbox,
    cfg: Option<&MoneyWiz>,
    store: &Store,
    ap: &AccountPlan,
) -> Vec<(i64, NaiveDate)> {
    let mut out: Vec<(i64, NaiveDate)> = exports
        .files
        .iter()
        .filter_map(|f| f.balances.get(&ap.export_account))
        .filter_map(|b| Some((b.cents, b.as_of.or(ap.to)?)))
        .collect();
    if let (Some(c), Some(a)) = (cfg, store.account(ap.mw))
        && let Some((_, v)) = c.balances.iter().find(|(k, _)| k.trim() == a.name)
        && let Some(b) = moneywiz::read_balance(v)
    {
        out.push(b);
    }
    out
}

/// What to call the group's account on a page: its MoneyWiz account name
/// (through the alias and the plan's link), else a plain description of the
/// saved file. Never the file's id.
pub fn account_label(name: &str, store: &Store, plan: Option<&Plan>, cfg: Option<&MoneyWiz>) -> String {
    let target = export_account(name, cfg);
    if let Some(ap) = plan.and_then(|p| p.accounts.iter().find(|a| a.export_account == target))
        && let Some(a) = store.account(ap.mw)
    {
        return a.name.clone();
    }
    export_label(name, &cfg.map(|c| c.export_aliases.clone()).unwrap_or_default())
}

/// What to call a saved export on a page when no MoneyWiz account is known:
/// its alias target, else the name itself, else (a file id) a plain
/// description of the file. Never the file's id.
pub fn export_label(name: &str, aliases: &BTreeMap<String, String>) -> String {
    if let Some(target) = crate::inbox::alias_target(aliases, name) {
        return target;
    }
    if !name.contains(|c: char| c.is_ascii_digit() || c == '-') {
        return name.to_string();
    }
    file_words(name)
}

/// "td-credit-accountactivity5" -> "a saved TD Credit file with no account name".
fn file_words(id: &str) -> String {
    let words: Vec<String> = id
        .split(['-', '_', ' '])
        .take_while(|w| !w.is_empty() && !w.chars().any(|c| c.is_ascii_digit()))
        .map(|w| {
            if w.len() <= 2 {
                w.to_uppercase()
            } else {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().collect::<String>() + c.as_str())
                    .unwrap_or_default()
            }
        })
        .collect();
    if words.is_empty() {
        "a saved file with no account name".into()
    } else {
        format!("a saved {} file with no account name", words.join(" "))
    }
}
