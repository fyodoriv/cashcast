//! The MoneyWiz connection: reads the MoneyWiz database on this Mac, matches
//! it with the bank and card exports in the inbox, and adds what is missing
//! through MoneyWiz's own URL scheme.
//!
//! Privacy boundary: this module reads raw rows (from the MoneyWiz database
//! and from `Txn::text`) like `export`, `ofx` and `ledger`. Raw text goes to
//! exactly two places: the `moneywiz://` links handed to the MoneyWiz app on
//! this Mac, and the owner-only fix list in `out/`. Reports hold account
//! names, counts, dates and sums only.
//!
//! Safety: this module never writes the database. A snapshot copy is opened
//! read only. Raw SQL writes break MoneyWiz's Core Data and iCloud sync, so
//! new transactions go through `moneywiz://expense|income|transfer?...&save=true`
//! and MoneyWiz saves them itself. In-place edits go through the Core Data
//! writer (`moneywiz_edit.rs`, `engine/moneywiz-writer`, decision 0007).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use chrono::{Datelike, Local, NaiveDate, TimeZone};
use rusqlite::{Connection, OpenFlags};

use crate::config::{Config, MoneyWiz};
use crate::export::{AccountKind, Balance, Export, OfxTransferName, Txn};
use crate::inbox::Inbox;
use crate::money::fmt_cents;
use crate::text;

/// Seconds from 1970-01-01 to 2001-01-01 (the Core Data epoch), UTC.
const CORE_DATA_EPOCH: i64 = 978_307_200;
/// The memo every transaction added by cashcast carries.
pub const ADDED_MEMO: &str = "Added by cashcast";
/// Two category paths are the same, ignoring case.
pub fn same_category(a: &[String], b: &[String]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// The one test for "this category came only from the import": cashcast added
/// the row and its category still equals what the bank file gave it. `bank` is
/// the bank file's category for the row's one bank pair, None when there is no
/// pair (the file is gone): then nothing is known, so the answer is false and
/// the category is treated as the owner's.
pub fn category_from_import(t: &MwTxn, bank: Option<&[String]>) -> bool {
    t.memo.starts_with(ADDED_MEMO) && bank.is_some_and(|b| same_category(b, &t.category))
}

/// Memo prefix of a correction; the MoneyWiz key of the fixed row follows.
pub const FIX_MEMO: &str = "cashcast fix #";
/// Memo of a correction that makes the balance match the bank.
pub const BALANCE_MEMO: &str = "cashcast balance fix";
/// Memo of the correction that sets a stock plan account's cash before its
/// first statement row to 0 (`AccountPlan::start_fix`).
pub const START_MEMO: &str = "cashcast start cash fix";
/// Memo of the correction that makes MoneyWiz move across a month the bank
/// never issued as the statements around it do (`AccountPlan::span_fix`).
pub const SPAN_MEMO: &str = "cashcast statement gap fix";
/// MoneyWiz rows that move shares; in a stock plan account their cash is
/// offset (`AccountPlan::share_moves`).
const SHARE_MOVES: &[&str] = &["InvestmentBuyTransaction", "InvestmentSellTransaction"];
/// Database files on a Mac, newest store layout first (relative to $HOME).
const CANDIDATES: &[&str] = &[
    "Library/Containers/com.moneywiz.personalfinance/Data/Library/Application Support/MoneyWiz_iCloud.sqlite",
    "Library/Containers/com.moneywiz.personalfinance-setapp/Data/Library/Application Support/MoneyWiz_iCloud.sqlite",
    "Library/Containers/com.moneywiz.personalfinance/Data/Documents/.AppData/ipadMoneyWiz.sqlite",
    "Library/Containers/com.moneywiz.personalfinance-setapp/Data/Documents/.AppData/ipadMoneyWiz.sqlite",
    "Library/Containers/com.moneywiz.mac/Data/Documents/.AppData/ipadMoneyWiz.sqlite",
];
/// Transaction entities that belong to one account and that a bank row can match.
const CASH_ENTITIES: &[&str] = &[
    "DepositTransaction",
    "WithdrawTransaction",
    "RefundTransaction",
    "TransferDepositTransaction",
    "TransferWithdrawTransaction",
];

#[derive(Clone, Debug)]
pub struct Account {
    pub pk: i64,
    pub name: String,
    /// Entity name, such as `CashAccount` or `CreditCardAccount`.
    pub kind: String,
    pub currency: String,
    pub opening_cents: i64,
    /// Core Data sync id (`GID`), for in-place edits. Empty when absent.
    pub gid: String,
    /// Archived in MoneyWiz (Preferences, Archived Accounts): MoneyWiz drops
    /// every link sent to it, so the sync cannot add rows there.
    pub archived: bool,
    /// MoneyWiz's "Include in Net Worth" (`includeInNetworth`). On when the
    /// column is missing or empty: MoneyWiz counts a new account.
    pub net_worth: bool,
}

impl Account {
    pub fn is_card(&self) -> bool {
        self.kind.contains("CreditCard")
    }
}

#[derive(Clone, Debug)]
pub struct MwTxn {
    pub pk: i64,
    pub account: i64,
    pub entity: String,
    pub date: NaiveDate,
    pub cents: i64,
    /// Payee and description. Private.
    pub text: String,
    pub memo: String,
    pub category: Vec<String>,
    /// The type of the row's category (1 expense, 2 income), when it has one.
    pub category_kind: Option<i64>,
    /// Split over two or more categories, or in another currency than its
    /// account: the writer cannot change its amount in place.
    pub fixed_amount: bool,
    /// The row is split over more than one category.
    pub split: bool,
    /// The other account of a transfer.
    pub other_account: Option<i64>,
    /// The symbol of the investment holding the row is on, upper case (empty
    /// when unknown). A forex account keeps even its own currency on a
    /// holding, so compare with the account's currency.
    pub holding: Option<String>,
    /// Core Data sync id (`GID`), for in-place edits. Empty when absent.
    pub gid: String,
    /// MoneyWiz shows the row as pending (status 1, not cleared).
    pub pending: bool,
}

impl MwTxn {
    pub(crate) fn added_by_cashcast(&self) -> bool {
        self.memo.starts_with(ADDED_MEMO)
    }


    pub fn is_cash(&self) -> bool {
        CASH_ENTITIES.contains(&self.entity.as_str())
    }
    /// The MoneyWiz row a correction belongs to.
    fn fixes(&self) -> Option<i64> {
        self.memo.strip_prefix(FIX_MEMO)?.trim().parse().ok()
    }
    /// MoneyWiz's Adjust Balance operation has its own Core Data entity.
    /// Ordinary purchases can have the same label or be marked reconciled.
    fn is_balance_adjustment(&self) -> bool {
        self.entity == "ReconcileTransaction"
    }
    pub(crate) fn is_cashcast_correction(&self) -> bool {
        self.fixes().is_some()
            || self.memo.starts_with(BALANCE_MEMO)
            || self.memo.starts_with(START_MEMO)
            || self.memo.starts_with(SPAN_MEMO)
    }
    /// Corrections affect the ledger balance but never match bank activity.
    pub fn is_correction(&self) -> bool {
        self.is_balance_adjustment() || self.is_cashcast_correction()
    }
}

/// The Categories page only. Keep transaction text out of the migration
/// summary and the CLI. Derive both names and examples from the same read.
pub(crate) fn owner_category_review(home: &Path, today: NaiveDate) -> Result<String, String> {
    let cfg = match std::fs::read_to_string(home.join("cashcast.toml")) {
        Ok(text) => crate::config::parse(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => crate::config::Config::default(),
        Err(_) => return Err("Could not read the settings for this profile.".into()),
    };
    let store = open(&find_db(cfg.moneywiz.as_ref())?)?;
    let raw = crate::moneywiz_categories::view_json(&store, home)?;
    let mut view: serde_json::Value =
        serde_json::from_str(&raw).map_err(|_| "Could not prepare category examples.")?;
    // Matching bank files can identify merchants behind generic labels.
    // A missing export must not hide the original MoneyWiz description.
    let context = || -> Option<crate::moneywiz_history::Context> {
        let connectors = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"));
        let exports = crate::shared_reads::exports(home, &cfg, today).ok()?;
        let coverage = crate::shared_reads::coverage(home, &cfg, &store, connectors, today).ok()?;
        crate::moneywiz_history::context(
            &store,
            &exports,
            cfg.moneywiz.as_ref(),
            cfg.currencies.base.as_deref(),
            &coverage,
        )
        .ok()
    };
    let matched = context();
    let mut branches = HashSet::new();
    let mut paths = HashSet::new();
    for c in view["categories"].as_array().into_iter().flatten() {
        for variant in c["variants"].as_array().into_iter().flatten() {
            if let Some(id) = variant["id"].as_str() {
                branches.insert(id);
            }
        }
        if c["shared"] == false
            && (c["cashcast"].is_null()
                || c["suggested"].as_array().is_some_and(|ops| !ops.is_empty()))
            && let Some(path) = c["path"].as_str()
        {
            paths.insert(path);
        }
    }
    let by_row: HashMap<_, _> = store
        .category_nodes
        .values()
        .flat_map(|c| c.rows.iter().map(move |pk| (*pk, c)))
        .collect();
    let mut examples = BTreeMap::<String, Vec<serde_json::Value>>::new();
    for t in store.txns.iter().rev().filter(|t| !t.is_correction()) {
        let Some(&node) = by_row.get(&t.pk) else {
            continue;
        };
        let path = node.path.join("/");
        // Follow actual parent references. A path prefix would put both
        // copies of the same subcategory under both names.
        let branch = std::iter::successors(Some(node), |n| {
            n.parent.and_then(|pk| store.category_nodes.get(&pk))
        })
        .take(node.path.len())
        .find(|n| branches.contains(n.gid.as_str()));
        let key = if let Some(parent) = branch {
            parent.gid.clone()
        } else if paths.contains(path.as_str()) {
            format!("path:{path}")
        } else {
            continue;
        };
        let Some(account) = store.accounts.iter().find(|a| a.pk == t.account) else {
            continue;
        };
        let label = matched
            .as_ref()
            .map(|ctx| ctx.review_payee(t))
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&t.text);
        examples.entry(key).or_default().push(serde_json::json!({
            "date": t.date.to_string(), "account":account.name, "currency":account.currency,
            "cents":t.cents, "description":label.trim(), "path":path, "split":t.split
        }));
    }
    view["transactions"] = serde_json::json!(examples);
    Ok(view.to_string())
}

/// Exact parent and assignment links within one read of the category tree.
/// The path alone cannot distinguish two branches with the same name.
#[derive(Clone, Default)]
pub struct CategoryNode {
    pub(crate) created_with_import: bool,
    pub(crate) gid: String,
    pub(crate) parent: Option<i64>,
    pub(crate) path: Vec<String>,
    pub(crate) kind: Option<i64>,
    pub(crate) links: usize,
    pub(crate) rows: Vec<i64>,
}

#[derive(Clone)]
pub struct Store {
    pub category_nodes: BTreeMap<i64, CategoryNode>,
    pub file_name: String,
    /// Which columns were read, for `status` (column names, no values).
    pub layout: String,
    pub accounts: Vec<Account>,
    pub txns: Vec<MwTxn>,
    /// Category paths, such as `["Food", "Groceries"]`.
    pub categories: Vec<Vec<String>>,
    /// MoneyWiz's raw category type by path: 1 expense, 2 income.
    pub category_types: HashMap<Vec<String>, i64>,
    /// Every category's type by path, one entry per category: a path that
    /// two categories share (one income, one expense) lists both.
    pub path_kinds: HashMap<Vec<String>, Vec<i64>>,
    /// Every MoneyWiz link to a category by path, also from rows not in
    /// `txns` (such as scheduled transactions or extra splits).
    pub category_links: HashMap<Vec<String>, usize>,
    /// Investment buys and sells: symbol, shares and price by row pk.
    pub trades: HashMap<i64, Trade>,
    /// Investment holdings: MoneyWiz adds the opening shares to the buy and
    /// sell rows and values the holding at its price per share.
    pub holdings: Vec<Holding>,
}

/// A holding: opening shares (`openningNumberOfShares`) and price per share.
#[derive(Clone, Debug, Default)]
pub struct Holding {
    pub gid: String,
    pub account: i64,
    pub symbol: String,
    pub shares: f64,
    pub price: f64,
}

/// What an investment row holds beyond its amount.
#[derive(Clone, Debug, Default)]
pub struct Trade {
    pub symbol: String,
    pub shares: f64,
    pub price: f64,
}

impl Store {
    pub fn balance(&self, account: i64) -> i64 {
        let opening = self
            .accounts
            .iter()
            .find(|a| a.pk == account)
            .map_or(0, |a| a.opening_cents);
        opening
            + self
                .txns
                .iter()
                .filter(|t| t.account == account)
                .map(|t| t.cents)
                .sum::<i64>()
    }
    /// The balance at the end of `day`: MoneyWiz rows dated later (recorded
    /// before the bank posts them) are not in a bank balance of that day.
    pub fn balance_on(&self, account: i64, day: NaiveDate) -> i64 {
        self.balance(account)
            - self
                .txns
                .iter()
                .filter(|t| t.account == account && t.date > day)
                .map(|t| t.cents)
                .sum::<i64>()
    }
    pub fn account(&self, pk: i64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.pk == pk)
    }
}

/// The engine's spending-category guess for a MoneyWiz row (`text::derive`),
/// so other modules never read the row text.
pub fn guessed_category(t: &MwTxn) -> Option<&'static str> {
    crate::text::derive(&t.text, t.cents).category
}

/// Whether the row's text reads like a move between the owner's accounts
/// (`text::transfer_like`), so other modules never read the row text.
pub fn reads_like_transfer(t: &MwTxn) -> bool {
    crate::text::transfer_like(&t.text)
}

/// Whether the row's text reads like an e-transfer to or from a person.
pub fn reads_like_person_transfer(t: &MwTxn) -> bool {
    crate::text::people_transfer_like(&t.text)
}

/// A chequing statement gap can exclude the withdrawal from sync matching.
/// Recheck its own payment reference and the card's independent receipt.
/// This proof belongs only to this pair in the current edit preview.
pub(crate) fn verify_gap_card(
    store: &Store,
    exports: &Inbox,
    plan: &Plan,
    debit: &MwTxn,
    credit: &MwTxn,
) -> Result<(), &'static str> {
    verify_issuer_card(store, exports, plan, debit, credit, false)
}

/// The isolated repair also accepts a matched debit. Require the same
/// issuer, independent documents and exact payment labels in both cases.
pub(crate) fn verify_issuer_card(
    store: &Store,
    exports: &Inbox,
    plan: &Plan,
    debit: &MwTxn,
    credit: &MwTxn,
    allow_matched: bool,
) -> Result<(), &'static str> {
    let account = |t: &MwTxn| {
        let mut plans = plan.accounts.iter().filter(|ap| ap.mw == t.account);
        let ap = plans.next().ok_or("an account is held or unlinked")?;
        let a = store.account(t.account).ok_or("missing account")?;
        if plans.next().is_some()
            || ap.note.is_some()
            || a.archived
            || a.currency != "CAD"
            || plan.accounts.iter().any(|other| {
                other.mw != ap.mw
                    && other
                        .export_account
                        .eq_ignore_ascii_case(&ap.export_account)
            })
        {
            return Err("account mapping is not unique and active");
        }
        if t.fixed_amount
            || t.split
            || t.pending
            || t.is_correction()
            || store.txns.iter().any(|r| r.fixes() == Some(t.pk))
        {
            return Err("a payment entry has a correction, split or hold");
        }
        Ok((a, ap))
    };
    let (sender, from) = account(debit)?;
    let (receiver, to) = account(credit)?;
    if sender.kind != "BankChequeAccount"
        || !receiver.is_card()
        || debit.entity != "TransferWithdrawTransaction"
        || credit.entity != "DepositTransaction"
        || debit.other_account != Some(credit.account)
        || debit.cents >= 0
        || debit.cents.checked_neg() != Some(credit.cents)
        || (debit.date - credit.date).num_days().abs() > MOVE_DAYS
    {
        return Err("not a one-sided card payment");
    }
    let matched = allow_matched && from.matched_mw.contains(&debit.pk);
    if !matched {
        if !from.stood_in.contains(&debit.pk) {
            return Err("the withdrawal is outside a verified statement gap");
        }
        let statements = crate::moneywiz_diagnose::statements(exports, &from.export_account);
        if !crate::moneywiz_diagnose::stand_in_spans(&statements, |day| {
            store.balance_on(sender.pk, day)
        })
        .iter()
        .any(|&(start, end)| (start..=end).contains(&debit.date))
        {
            return Err("missing surrounding statements");
        }
    }
    let unique = |ap: &AccountPlan, t: &MwTxn| {
        let mut matches = exports.txns.iter().enumerate().filter(|(_, b)| {
            b.account.eq_ignore_ascii_case(&ap.export_account)
                && b.cents == t.cents
                && (b.date - t.date).num_days().abs() <= MOVE_DAYS
        });
        let (i, b) = matches.next().ok_or("no bank record for one side")?;
        if matches.next().is_some()
            || b.date != t.date
            || b.currency != "CAD"
            || !b.transfer.is_empty()
            || !from_bank(exports, b)
        {
            return Err("missing unique same-day CAD evidence");
        }
        Ok((i, b))
    };
    let (i, bank) = unique(from, debit)?;
    let (j, card) = unique(to, credit)?;
    if !to.pairs.contains(&(credit.pk, j))
        || if matched {
            !from.pairs.contains(&(debit.pk, i)) || from.stood_in.contains(&debit.pk)
        } else {
            from.matched_mw.contains(&debit.pk)
        }
    {
        return Err("the card receipt is not independently matched");
    }
    let rows = [i, j];
    let ids = [debit.pk, credit.pk];
    if rows
        .iter()
        .any(|id| plan.gift.contains_key(id) || plan.skip_repair.contains(id))
        || plan.accounts.iter().any(|ap| {
            ap.add.iter().any(|b| rows.contains(b))
                || ap
                    .fix
                    .iter()
                    .any(|(pk, b)| ids.contains(pk) || rows.contains(b))
                || ap.pairs.iter().any(|&(pk, b)| {
                    (ids.contains(&pk) || rows.contains(&b))
                        && !(ap.mw == credit.account && pk == credit.pk && b == j)
                        && !(matched && ap.mw == debit.account && pk == debit.pk && b == i)
                })
                || ap.conflicts.iter().any(|c| {
                    c.rows.iter().any(|b| rows.contains(b))
                        || c.candidates.iter().any(|pk| ids.contains(pk))
                })
                || ap
                    .reconcile
                    .iter()
                    .chain(&ap.stand_in)
                    .chain(&ap.only_in_moneywiz)
                    .any(|pk| ids.contains(pk))
        })
    {
        return Err("a payment record is already claimed");
    }
    // When OFX overlaps a PDF, trim_pdf_overlap keeps the OFX activity.
    // Its account type and a matching issuer statement must both agree.
    let issuer = |b: &Txn, format: &str, kind: AccountKind| {
        let Some(file) = exports.files.get(b.file) else { return false };
        if file.format == format {
            return true;
        }
        if file.format != "OFX" || file.account_kinds.get(&b.account) != Some(&kind) {
            return false;
        }
        let mut issuer_found = false;
        for pdf in &exports.files {
            if pdf.statements.iter().any(|s| {
                s.account == b.account && (s.start..=s.end).contains(&b.date)
            }) {
                if pdf.format != format || !pdf.bad_lines.is_empty() {
                    return false;
                }
                issuer_found = true;
            }
        }
        issuer_found
    };
    if bank.file == card.file || !issuer(bank, crate::pdf::TD_CHEQUING, AccountKind::Bank) {
        return Err("missing issuer chequing statement proof");
    }
    if !issuer(card, crate::pdf::TD_CREDIT, AccountKind::Card) {
        return Err("missing issuer card statement proof");
    }
    let words = |b: &Txn| {
        b.text
            .to_ascii_uppercase()
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let label = words(bank);
    let Some(reference) = label.strip_prefix("TD VISA ") else {
        return Err("withdrawal does not identify the card issuer");
    };
    if reference.len() != 6
        || !reference.bytes().all(|b| b.is_ascii_alphanumeric())
        || !reference.bytes().any(|b| b.is_ascii_digit())
    {
        return Err("unexpected payment reference");
    }
    if words(card) != "PAYMENT THANK YOU" {
        return Err("card entry is not a payment acknowledgement");
    }
    Ok(())
}

/// Only the bank's directional labels qualify for prior savings evidence.
/// Numbers on their own may be reference numbers. An account after PC TO
/// or PC FROM must agree with the bank record at the other end.
pub(crate) fn prior_transfer_label(
    row: &Txn,
    other: &str,
    issuer: Option<OfxTransferName>,
) -> Result<(), &'static str> {
    let incoming = row.cents > 0;
    if incoming {
        match issuer {
            Some(OfxTransferName::ConflictingMemo) => return Err("receiver conflicting memo"),
            Some(OfxTransferName::Other) | None => return Err("receiver unsupported OFX name"),
            _ => {}
        }
    }
    let upper = row.text.to_ascii_uppercase();
    let mut words = Vec::new();
    let mut endpoint = false;
    for word in upper
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
    {
        let digits = if endpoint && incoming {
            word.trim_start_matches('X')
        } else {
            word
        };
        if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
            if endpoint && (other.len() != 4 || !digits.ends_with(other)) {
                return Err(
                    match (
                        row.cents > 0,
                        other.len() == 4
                            && other.bytes().all(|b| b.is_ascii_digit())
                            && digits.len() >= 4,
                    ) {
                        (true, true) => "receiver origin mismatch",
                        (false, true) => "sender destination mismatch",
                        (true, false) => "receiver origin unavailable",
                        (false, false) => "sender destination unavailable",
                    },
                );
            }
            endpoint = false;
        } else {
            if incoming {
                if matches!(
                    word,
                    "ACCOUNT" | "ACCT" | "CHEQUING" | "CHECKING" | "ORIGIN" | "SOURCE" | "FROM"
                ) {
                    endpoint = true;
                } else if endpoint && !digits.is_empty() {
                    // Bare PC FROM is a complete OFX name. A non-numeric
                    // memo starts a new field. Later origins still bind.
                    if !matches!(issuer, Some(OfxTransferName::PcFrom))
                        || words.as_slice() != ["PC", "FROM"]
                    {
                        return Err("receiver origin unavailable");
                    }
                    endpoint = false;
                }
            } else {
                endpoint = words.last() == Some(&"PC") && matches!(word, "TO" | "FROM");
            }
            words.push(word);
        }
    }
    let label = words.join(" ");
    let allowed = if row.cents > 0 {
        matches!(
            issuer,
            Some(OfxTransferName::CustomerCredit | OfxTransferName::PcFrom)
        )
    } else {
        matches!(
            label.as_str(),
            "CUSTOMER TRANSFER DR" | "PC TO" | "CUSTOMER TRANSFER DR PC TO"
        )
    };
    if allowed {
        return Ok(());
    }
    // Diagnostics never decide a match.
    let reason = match label.as_str() {
        "" => {
            if incoming {
                "receiver empty label"
            } else {
                "sender empty label"
            }
        }
        "CREDIT" | "DEBIT" | "TRANSFER" | "DEPOSIT" | "WITHDRAWAL" | "CUSTOMER TRANSFER" => {
            if incoming {
                "receiver generic label"
            } else {
                "sender generic label"
            }
        }
        _ if label.starts_with("CUSTOMER TRANSFER ") || label.starts_with("PC ") => {
            if incoming {
                "receiver unsupported transfer wording"
            } else {
                "sender unsupported transfer wording"
            }
        }
        _ => {
            if incoming {
                "receiver unsupported label"
            } else {
                "sender unsupported label"
            }
        }
    };
    Err(reason)
}

/// Whether the row reads like income: a payroll deposit, tax refund, or
/// cashback, interest or dividends (`text::derive`).
pub fn reads_like_income(t: &MwTxn) -> bool {
    use crate::text::Hint;
    matches!(
        crate::text::derive(&t.text, t.cents).hint,
        Hint::Payroll | Hint::TaxRefund | Hint::Cashback
    )
}

// --- Finding and reading the database ------------------------------------

fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var("HOME")) {
        (Some(rest), Ok(home)) => Path::new(&home).join(rest),
        _ => PathBuf::from(path),
    }
}

/// The MoneyWiz database: `[moneywiz] db`, else the newest one on this Mac.
/// Whether `db` is the MoneyWiz app's own database under `home`. Links go to
/// the app, which writes only that file: a sync that read any other file (a
/// test's scratch copy) must not hand its links to the real app.
pub fn app_owns(home: &Path, db: &Path) -> bool {
    CANDIDATES.iter().any(|c| home.join(c) == db)
}

/// A binary that `cargo test` built: its file name ends in "-" and the 16 hex
/// digits of its hash. The engine itself (`cashcast-engine`) has no such tail.
fn is_cargo_test_binary() -> bool {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .and_then(|n| n.rsplit_once('-').map(|(_, h)| h.to_string()))
        .is_some_and(|h| h.len() == 16 && h.chars().all(|c| c.is_ascii_hexdigit()))
}

pub fn find_db(cfg: Option<&MoneyWiz>) -> Result<PathBuf, String> {
    if let Some(db) = cfg.and_then(|c| c.db.as_deref()) {
        let path = expand_home(db);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "the MoneyWiz database in [moneywiz] db does not exist: {}",
                path.display()
            ))
        };
    }
    let home = std::env::var("HOME").map_err(|_| "HOME is not set".to_string())?;
    // A test must never find the owner's own MoneyWiz: under `cargo test` the
    // default path is searched only in a home that is a temporary folder.
    let in_test = cfg!(test) || is_cargo_test_binary();
    if in_test && !Path::new(&home).starts_with(std::env::temp_dir()) {
        return Err(
            "a test never opens the default MoneyWiz database: set [moneywiz] db to a scratch file"
                .to_string(),
        );
    }
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = CANDIDATES
        .iter()
        .map(|c| Path::new(&home).join(c))
        .filter(|p| p.is_file())
        .filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p)))
        .collect();
    found.sort();
    found.pop().map(|f| f.1).ok_or_else(|| {
        "no MoneyWiz database found on this computer. Open MoneyWiz once on this Mac, or set [moneywiz] db = \"PATH\" in cashcast.toml".to_string()
    })
}

const SNAPSHOT_PREFIX: &str = "cashcast-moneywiz-";

struct Snapshot {
    dir: PathBuf,
    copy: PathBuf,
}

impl Drop for Snapshot {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Copies the database and its WAL files into a private temporary folder,
/// so MoneyWiz can stay open and its files are never touched.
fn snapshot(db: &Path) -> Result<Snapshot, String> {
    snapshot_in(db, &std::env::temp_dir(), |from, to| {
        std::fs::copy(from, to)
    })
}

fn snapshot_in(
    db: &Path,
    root: &Path,
    copy_file: impl Fn(&Path, &Path) -> std::io::Result<u64>,
) -> Result<Snapshot, String> {
    let name = db.file_name().ok_or("the MoneyWiz path has no file name")?;
    let dir = snapshot_dir(root);
    let copy = dir.join(name);
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder
        .create(&dir)
        .map_err(|e| format!("cannot create a temporary folder: {e}"))?;
    let snapshot = Snapshot { dir, copy };
    copy_file(db, &snapshot.copy).map_err(|e| format!("cannot read the MoneyWiz database: {e}"))?;
    for suffix in ["-wal", "-shm"] {
        let mut side = db.as_os_str().to_owned();
        side.push(suffix);
        let mut to = snapshot.copy.as_os_str().to_owned();
        to.push(suffix);
        if Path::new(&side).is_file() {
            copy_file(Path::new(&side), Path::new(&to))
                .map_err(|e| format!("cannot read the MoneyWiz database: {e}"))?;
        }
    }
    Ok(snapshot)
}

/// A fresh temporary folder name: process id, clock, and a per-process counter
/// (process scope, never reset), because the clock alone repeats within one tick.
fn snapshot_dir(root: &Path) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    root.join(format!(
        "{SNAPSHOT_PREFIX}{}-{}-{n}",
        std::process::id(),
        nanos()
    ))
}

fn sweep_snapshots(root: &Path) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some((pid, suffix)) = name
            .to_str()
            .and_then(|name| name.strip_prefix(SNAPSHOT_PREFIX))
            .and_then(|name| name.split_once('-'))
        else {
            continue;
        };
        let Ok(pid) = pid.parse::<u32>() else {
            continue;
        };
        // file_type does not follow links, and remove_dir_all does not follow
        // links inside the directory. Keep any reused PID while it is live.
        if !suffix.is_empty()
            && entry.file_type().is_ok_and(|kind| kind.is_dir())
            && process_gone(pid)
        {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos())
}

/// Reads accounts, cash transactions and categories from a MoneyWiz database.
pub fn open(db: &Path) -> Result<Store, String> {
    crate::profile::timed("moneywiz open (copy + read)", || {
        open_in(db, &std::env::temp_dir())
    })
}

fn open_in(db: &Path, root: &Path) -> Result<Store, String> {
    sweep_snapshots(root);
    let snapshot = snapshot_in(db, root, |from, to| std::fs::copy(from, to))?;
    let mut store = Connection::open_with_flags(&snapshot.copy, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| format!("cannot open the MoneyWiz database: {e}"))
        .and_then(|conn| read(&conn))?;
    store.file_name = db
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    Ok(store)
}

/// Runs `f` on a read-only copy of the database (never the live file).
pub(crate) fn with_snapshot<T>(
    db: &Path,
    f: impl FnOnce(&Connection) -> Result<T, String>,
) -> Result<T, String> {
    let snapshot = snapshot(db)?;
    Connection::open_with_flags(&snapshot.copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open the MoneyWiz database: {e}"))
        .and_then(|conn| f(&conn))
}

fn sql_err(e: rusqlite::Error) -> String {
    format!(
        "the MoneyWiz database has an unexpected layout ({e}); this MoneyWiz version is not supported yet"
    )
}

struct Schema {
    columns: Vec<String>,
    /// Entity id to entity name.
    entities: HashMap<i64, String>,
}

impl Schema {
    fn ids(&self, pred: impl Fn(&str) -> bool) -> Vec<i64> {
        let mut ids: Vec<i64> = self
            .entities
            .iter()
            .filter(|(_, n)| pred(n))
            .map(|(id, _)| *id)
            .collect();
        ids.sort();
        ids
    }

    /// The first of `preferred` that holds values for these entities, else
    /// the `prefix`+digits column with the most values (column suffixes
    /// change between MoneyWiz versions).
    fn column(
        &self,
        conn: &Connection,
        ids: &[i64],
        preferred: &[&str],
        prefix: &str,
    ) -> Result<Option<String>, String> {
        if ids.is_empty() {
            return Ok(None);
        }
        let list = ids
            .iter()
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join(",");
        let count = |col: &str| -> Result<i64, String> {
            conn.query_row(
                &format!("SELECT COUNT({col}) FROM ZSYNCOBJECT WHERE Z_ENT IN ({list})"),
                [],
                |r| r.get(0),
            )
            .map_err(sql_err)
        };
        for p in preferred {
            if self.columns.iter().any(|c| c == p) && count(p)? > 0 {
                return Ok(Some(p.to_string()));
            }
        }
        let mut best: Option<(i64, String)> = None;
        for c in &self.columns {
            let rest = c.strip_prefix(prefix).unwrap_or("x");
            if !rest.chars().all(|ch| ch.is_ascii_digit()) {
                continue;
            }
            let n = count(c)?;
            if n > 0 && best.as_ref().is_none_or(|b| n > b.0) {
                best = Some((n, c.clone()));
            }
        }
        Ok(best.map(|b| b.1))
    }
}

fn schema_of(conn: &Connection) -> Result<Schema, String> {
    let mut entities = HashMap::new();
    let mut stmt = conn
        .prepare("SELECT Z_ENT, Z_NAME FROM Z_PRIMARYKEY")
        .map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(sql_err)?;
    for row in rows {
        let (id, name) = row.map_err(sql_err)?;
        entities.insert(id, name);
    }
    let mut columns = Vec::new();
    let mut stmt = conn
        .prepare("PRAGMA table_info(ZSYNCOBJECT)")
        .map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(sql_err)?;
    for row in rows {
        columns.push(row.map_err(sql_err)?);
    }
    if columns.is_empty() {
        return Err("this file is not a MoneyWiz database (no ZSYNCOBJECT table)".into());
    }
    Ok(Schema { columns, entities })
}

/// A budget the person set in MoneyWiz (Budgets tab).
#[derive(Clone, Debug, Default)]
pub struct Budget {
    pub name: String,
    /// The amount per period, in cents.
    pub cents: i64,
    /// Rollover: what is left carries into the next period.
    pub rollover: bool,
    pub start: Option<NaiveDate>,
    pub currency: String,
    /// The category paths the budget counts (each ticked category).
    pub categories: Vec<Vec<String>>,
    /// Ticked categories with no row, while a category of the same path that
    /// is not ticked holds rows: the wrong copy is ticked.
    pub empty_twins: Vec<Vec<String>>,
    /// Keys of the accounts the budget counts.
    pub accounts: Vec<i64>,
}

/// The budgets set in MoneyWiz, read from a copy. Names, amounts and links
/// only: no transaction is read here.
pub fn budgets(db: &Path) -> Result<Vec<Budget>, String> {
    let snapshot = snapshot(db)?;
    Connection::open_with_flags(&snapshot.copy, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|e| format!("cannot open the MoneyWiz database: {e}"))
        .and_then(|conn| read_budgets(&conn))
}

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        [name],
        |r| r.get::<_, i64>(0),
    )
    .is_ok_and(|n| n > 0)
}

/// Pairs of whole numbers from a two-column query; NULLs are skipped.
fn pairs(conn: &Connection, sql: &str) -> Result<Vec<(i64, i64)>, String> {
    let mut stmt = conn.prepare(sql).map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, Option<i64>>(0)?, r.get::<_, Option<i64>>(1)?))
        })
        .map_err(sql_err)?;
    let mut out = Vec::new();
    for row in rows {
        if let (Some(a), Some(b)) = row.map_err(sql_err)? {
            out.push((a, b));
        }
    }
    Ok(out)
}

pub fn read_budgets(conn: &Connection) -> Result<Vec<Budget>, String> {
    let schema = schema_of(conn)?;
    let ids = schema.ids(|n| n == "Budget");
    let Some(name) = schema.column(conn, &ids, &["ZNAME1", "ZNAME"], "ZNAME")? else {
        return Ok(Vec::new());
    };
    let col = |p: &[&str], prefix: &str| schema.column(conn, &ids, p, prefix);
    let amount = col(&["ZOPENINGBALANCE1", "ZOPENINGBALANCE"], "ZOPENINGBALANCE")?;
    let rollover = col(
        &["ZISPERIODMONEYTRANSFERENABLED"],
        "ZISPERIODMONEYTRANSFERENABLED",
    )?;
    let start = col(&["ZSTARTDATE1", "ZSTARTDATE"], "ZSTARTDATE")?;
    let currency = col(&["ZCURRENCYNAME1", "ZCURRENCYNAME"], "ZCURRENCYNAME")?;
    let null = |c: &Option<String>| c.clone().unwrap_or_else(|| "NULL".into());
    let sql = format!(
        "SELECT Z_PK, {name}, {}, {}, {}, {} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
        null(&amount),
        null(&rollover),
        null(&start),
        null(&currency),
        join_ids(&ids)
    );
    let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<f64>>(2)?,
                r.get::<_, Option<i64>>(3)?,
                r.get::<_, Option<f64>>(4)?,
                r.get::<_, Option<String>>(5)?,
            ))
        })
        .map_err(sql_err)?;
    let mut by_pk: BTreeMap<i64, Budget> = BTreeMap::new();
    for row in rows {
        let (pk, name, amount, rollover, start, currency) = row.map_err(sql_err)?;
        by_pk.insert(
            pk,
            Budget {
                name: name.unwrap_or_default(),
                cents: to_cents(amount.unwrap_or(0.0)),
                rollover: rollover == Some(1),
                start: start.and_then(core_data_date),
                currency: currency.unwrap_or_default(),
                ..Budget::default()
            },
        );
    }
    // Category names and parents, for full paths.
    let category_ids = schema.ids(|n| n == "Category");
    let mut cats: HashMap<i64, (String, Option<i64>)> = HashMap::new();
    if let Some(cname) = schema.column(conn, &category_ids, &["ZNAME2", "ZNAME"], "ZNAME")? {
        let parent = schema.column(conn, &category_ids, &["ZPARENTCATEGORY"], "ZPARENTCATEGORY")?;
        let sql = format!(
            "SELECT Z_PK, {cname}, {} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            null(&parent),
            join_ids(&category_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, name, parent) = row.map_err(sql_err)?;
            cats.insert(pk, (name.unwrap_or_default(), parent));
        }
    }
    let path_of = |pk: i64| -> Vec<String> {
        let mut path = Vec::new();
        let mut cur = Some(pk);
        while let Some(p) = cur {
            let Some((name, parent)) = cats.get(&p) else {
                break;
            };
            path.insert(0, name.clone());
            cur = *parent;
            if path.len() > 8 {
                break;
            }
        }
        path
    };
    if has_table(conn, "ZCATEGORYASSIGMENT") {
        let has_budget: bool = conn
            .prepare("SELECT ZBUDGET FROM ZCATEGORYASSIGMENT LIMIT 0")
            .is_ok();
        let used: HashMap<i64, i64> = pairs(
            conn,
            "SELECT ZCATEGORY, COUNT(*) FROM ZCATEGORYASSIGMENT \
             WHERE ZTRANSACTION IS NOT NULL GROUP BY ZCATEGORY",
        )?
        .into_iter()
        .collect();
        let ticked = if has_budget {
            pairs(
                conn,
                "SELECT ZBUDGET, ZCATEGORY FROM ZCATEGORYASSIGMENT WHERE ZBUDGET IS NOT NULL",
            )?
        } else {
            Vec::new()
        };
        for (budget, cat) in &ticked {
            let Some(b) = by_pk.get_mut(budget) else {
                continue;
            };
            let path = path_of(*cat);
            if path.is_empty() {
                continue;
            }
            let twin_has_rows = cats.keys().any(|other| {
                other != cat
                    && path_of(*other) == path
                    && used.get(other).copied().unwrap_or(0) > 0
                    && !ticked.iter().any(|(tb, tc)| tb == budget && tc == other)
            });
            if used.get(cat).copied().unwrap_or(0) == 0 && twin_has_rows {
                b.empty_twins.push(path.clone());
            }
            if !b.categories.contains(&path) {
                b.categories.push(path);
            }
        }
    }
    if has_table(conn, "ZACCOUNTBUDGETLINK") {
        for (budget, account) in pairs(conn, "SELECT ZBUDGET, ZACCOUNT FROM ZACCOUNTBUDGETLINK")? {
            if let Some(b) = by_pk.get_mut(&budget)
                && !b.accounts.contains(&account)
            {
                b.accounts.push(account);
            }
        }
    }
    let mut out: Vec<Budget> = by_pk.into_values().collect();
    for b in &mut out {
        b.categories.sort();
        b.empty_twins.sort();
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Compare the two creation events, never the date printed on the statement.
/// A close match supports an inference, not a claim of confirmed creation.
fn link_creation_times(
    conn: &Connection,
    schema: &Schema,
    cat_ids: &[i64],
    txn_ids: &[i64],
    nodes: &mut BTreeMap<i64, CategoryNode>,
    txns: &[MwTxn],
) -> Result<(), String> {
    let times = |ids: &[i64]| -> Result<HashMap<i64, f64>, String> {
        let mut result = HashMap::new();
        let Some(column) =
            schema.column(conn, ids, &["ZOBJECTCREATIONDATE"], "ZOBJECTCREATIONDATE")?
        else {
            return Ok(result);
        };
        let sql = format!(
            "SELECT Z_PK, {column} FROM ZSYNCOBJECT WHERE Z_ENT IN ({}) AND typeof({column}) IN ('real','integer') AND {column}>0",
            join_ids(ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let pairs = stmt
            .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, f64>(1)?)))
            .map_err(sql_err)?;
        for pair in pairs {
            let (pk, t) = pair.map_err(sql_err)?;
            result.insert(pk, t);
        }
        Ok(result)
    };
    let categories = times(cat_ids)?;
    if categories.is_empty() {
        return Ok(());
    }
    let rows = times(txn_ids)?;
    let imported: HashSet<_> = txns
        .iter()
        .filter(|t| t.memo.starts_with(ADDED_MEMO))
        .map(|t| t.pk)
        .collect();
    let checks = nodes
        .iter()
        .flat_map(|(&pk, n)| {
            n.rows
                .iter()
                .filter_map(|row| {
                    if imported.contains(row) {
                        rows.get(row).copied()
                    } else {
                        None
                    }
                })
                .map(move |time| (pk, time))
        })
        .collect::<Vec<_>>();
    for (pk, time) in checks {
        let mut next = Some(pk);
        for _ in 0..9 {
            let Some(i) = next else { break };
            let Some(node) = nodes.get_mut(&i) else { break };
            if categories.get(&i).is_some_and(|t| (t - time).abs() <= 2.0) {
                node.created_with_import = true;
            }
            next = node.parent;
        }
    }
    Ok(())
}

fn read(conn: &Connection) -> Result<Store, String> {
    let schema = schema_of(conn)?;

    // Accounts.
    let account_ids = schema.ids(|n| n.ends_with("Account") && n != "Account");
    let name_col = schema
        .column(conn, &account_ids, &["ZNAME"], "ZNAME")?
        .ok_or("no account names found")?;
    let cur_col = schema.column(conn, &account_ids, &["ZCURRENCYNAME"], "ZCURRENCYNAME")?;
    let open_col = schema.column(conn, &account_ids, &["ZOPENINGBALANCE"], "ZOPENINGBALANCE")?;
    let gid_col = |ids: &[i64]| schema.column(conn, ids, &["ZGID"], "ZGID");
    let account_gid = gid_col(&account_ids)?;
    let archived_col = schema.column(conn, &account_ids, &["ZARCHIVED"], "ZARCHIVED")?;
    let net_worth_col = schema.column(
        conn,
        &account_ids,
        &["ZINCLUDEINNETWORTH"],
        "ZINCLUDEINNETWORTH",
    )?;
    let mut accounts = Vec::new();
    {
        let sql = format!(
            "SELECT Z_PK, Z_ENT, {name_col}, {}, {}, {}, {}, {} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            cur_col.as_deref().unwrap_or("NULL"),
            open_col.as_deref().unwrap_or("NULL"),
            account_gid.as_deref().unwrap_or("NULL"),
            archived_col.as_deref().unwrap_or("NULL"),
            net_worth_col.as_deref().unwrap_or("NULL"),
            join_ids(&account_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<f64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, ent, name, currency, opening, gid, archived, net_worth) =
                row.map_err(sql_err)?;
            accounts.push(Account {
                pk,
                name: name.unwrap_or_default().trim().to_string(),
                kind: schema.entities.get(&ent).cloned().unwrap_or_default(),
                currency: currency.unwrap_or_default(),
                opening_cents: to_cents(opening.unwrap_or(0.0)),
                gid: gid.unwrap_or_default(),
                archived: archived.unwrap_or(0) != 0,
                net_worth: net_worth.unwrap_or(1) != 0,
            });
        }
    }
    accounts.sort_by(|a, b| a.name.cmp(&b.name));

    // Categories, as full paths.
    let category_ids = schema.ids(|n| n == "Category");
    let mut categories_by_pk: HashMap<i64, (String, Option<i64>)> = HashMap::new();
    let mut type_by_pk: HashMap<i64, i64> = HashMap::new();
    let mut category_nodes = BTreeMap::new();
    if let Some(cname) = schema.column(conn, &category_ids, &["ZNAME2", "ZNAME"], "ZNAME")? {
        let parent = schema.column(conn, &category_ids, &["ZPARENTCATEGORY"], "ZPARENTCATEGORY")?;
        let kind = schema.column(conn, &category_ids, &["ZTYPE2", "ZTYPE"], "ZTYPE")?;
        let gid = gid_col(&category_ids)?;
        let sql = format!(
            "SELECT Z_PK, {cname}, {}, {}, {} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            parent.as_deref().unwrap_or("NULL"),
            kind.as_deref().unwrap_or("NULL"),
            gid.as_deref().unwrap_or("NULL"),
            join_ids(&category_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, name, parent, kind, gid) = row.map_err(sql_err)?;
            category_nodes.insert(
                pk,
                CategoryNode {
                    gid: gid.unwrap_or_default(),
                    parent,
                    kind,
                    ..Default::default()
                },
            );
            categories_by_pk.insert(pk, (name.unwrap_or_default(), parent));
            if let Some(k) = kind {
                type_by_pk.insert(pk, k);
            }
        }
    }
    let path_of = |pk: i64| -> Vec<String> {
        let mut path = Vec::new();
        let mut cur = Some(pk);
        while let Some(p) = cur {
            let Some((name, parent)) = categories_by_pk.get(&p) else {
                break;
            };
            path.insert(0, name.clone());
            cur = *parent;
            if path.len() > 8 {
                break;
            }
        }
        path
    };

    // Payees.
    let payee_ids = schema.ids(|n| n == "Payee");
    let mut payees: HashMap<i64, String> = HashMap::new();
    if let Some(pname) = schema.column(conn, &payee_ids, &["ZNAME5", "ZNAME"], "ZNAME")? {
        let sql = format!(
            "SELECT Z_PK, {pname} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            join_ids(&payee_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, name) = row.map_err(sql_err)?;
            payees.insert(pk, name.unwrap_or_default());
        }
    }

    // Category of each transaction (the largest split wins).
    let mut txn_category: HashMap<i64, (f64, i64)> = HashMap::new();
    let mut splits: HashMap<i64, usize> = HashMap::new();
    let mut links_by_pk: HashMap<i64, usize> = HashMap::new();
    let has_assignments: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='ZCATEGORYASSIGMENT'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map_err(sql_err)?
        > 0;
    if has_assignments {
        let mut stmt = conn
            .prepare("SELECT ZTRANSACTION, ZCATEGORY, ZAMOUNT FROM ZCATEGORYASSIGMENT")
            .map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, Option<i64>>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, Option<f64>>(2)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (t, c, amount) = row.map_err(sql_err)?;
            if let Some(c) = c {
                *links_by_pk.entry(c).or_default() += 1;
            }
            if let (Some(t), Some(c), amount) = (t, c, amount) {
                *splits.entry(t).or_default() += 1;
                let amount = amount.unwrap_or(0.0).abs();
                let e = txn_category.entry(t).or_insert((amount, c));
                if amount > e.0 {
                    *e = (amount, c);
                }
            }
        }
    }

    // Transactions: every entity named *Transaction that has an account.
    let txn_ids = schema
        .ids(|n| n.ends_with("Transaction") && n != "Transaction" && !n.starts_with("Scheduled"));
    let col = |preferred: &[&str], prefix: &str| schema.column(conn, &txn_ids, preferred, prefix);
    let account_col = col(&["ZACCOUNT2", "ZACCOUNT1", "ZACCOUNT"], "ZACCOUNT")?;
    let amount_col = col(&["ZAMOUNT1", "ZAMOUNT"], "ZAMOUNT")?;
    let date_col = col(&["ZDATE1", "ZDATE"], "ZDATE")?;
    let txn_rows: i64 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
                join_ids(&txn_ids)
            ),
            [],
            |r| r.get(0),
        )
        .map_err(sql_err)?;
    if txn_rows > 0 && (account_col.is_none() || amount_col.is_none() || date_col.is_none()) {
        return Err(format!(
            "the MoneyWiz database has {txn_rows} transactions but no account, amount or date column this version of cashcast knows; this MoneyWiz version is not supported yet"
        ));
    }
    let layout = format!(
        "{} account and {} transaction entities; columns: account {}, amount {}, date {}",
        account_ids.len(),
        txn_ids.len(),
        account_col.as_deref().unwrap_or("-"),
        amount_col.as_deref().unwrap_or("-"),
        date_col.as_deref().unwrap_or("-")
    );
    let mut txns = Vec::new();
    if let (Some(account_col), Some(amount_col), Some(date_col)) =
        (account_col, amount_col, date_col)
    {
        let desc = col(&["ZDESC2", "ZDESC1", "ZDESC"], "ZDESC")?;
        let payee = col(&["ZPAYEE2", "ZPAYEE1", "ZPAYEE"], "ZPAYEE")?;
        let notes = col(&["ZNOTES1", "ZNOTES"], "ZNOTES")?;
        let recipient = col(
            &["ZRECIPIENTACCOUNT1", "ZRECIPIENTACCOUNT"],
            "ZRECIPIENTACCOUNT",
        )?;
        let sender = col(&["ZSENDERACCOUNT", "ZSENDERACCOUNT1"], "ZSENDERACCOUNT")?;
        let gid = gid_col(&txn_ids)?;
        let original = col(&["ZORIGINALAMOUNT1", "ZORIGINALAMOUNT"], "ZORIGINALAMOUNT")?;
        let holding = col(
            &["ZINVESTMENTHOLDING", "ZINVESTMENTHOLDING1"],
            "ZINVESTMENTHOLDING",
        )?;
        let status = col(&["ZSTATUS1"], "ZSTATUS1")?;
        let holding_symbols = holding_symbols(conn, &schema)?;
        let or_null = |c: &Option<String>| c.clone().unwrap_or_else(|| "NULL".into());
        let sql = format!(
            "SELECT Z_PK, Z_ENT, {account_col}, {amount_col}, {date_col}, {}, {}, {}, {}, {}, {}, {}, {}, {} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            or_null(&desc),
            or_null(&payee),
            or_null(&notes),
            or_null(&recipient),
            or_null(&sender),
            or_null(&gid),
            or_null(&original),
            or_null(&holding),
            or_null(&status),
            join_ids(&txn_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<f64>>(3)?,
                    r.get::<_, Option<f64>>(4)?,
                    r.get::<_, Option<String>>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<String>>(7)?,
                    r.get::<_, Option<i64>>(8)?,
                    r.get::<_, Option<i64>>(9)?,
                    r.get::<_, Option<String>>(10)?,
                    r.get::<_, Option<f64>>(11)?,
                    r.get::<_, Option<i64>>(12)?,
                    r.get::<_, Option<i64>>(13)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (
                pk,
                ent,
                account,
                amount,
                date,
                desc,
                payee,
                notes,
                recipient,
                sender,
                gid,
                orig,
                held,
                status,
            ) = row.map_err(sql_err)?;
            let (Some(account), Some(amount), Some(date)) = (account, amount, date) else {
                continue;
            };
            let Some(date) = core_data_date(date) else {
                continue;
            };
            let payee = payee
                .and_then(|p| payees.get(&p))
                .cloned()
                .unwrap_or_default();
            let desc = desc.unwrap_or_default();
            let text = if desc.trim().is_empty() || desc.trim() == payee.trim() {
                payee
            } else if payee.trim().is_empty() {
                desc
            } else {
                format!("{payee} {desc}")
            };
            let entity = schema.entities.get(&ent).cloned().unwrap_or_default();
            let other = if entity.starts_with("TransferWithdraw") {
                recipient
            } else if entity.starts_with("TransferDeposit") {
                sender
            } else {
                None
            };
            txns.push(MwTxn {
                pk,
                account,
                entity,
                date,
                cents: to_cents(amount),
                text: text.trim().to_string(),
                memo: notes.unwrap_or_default(),
                category: txn_category
                    .get(&pk)
                    .map(|c| path_of(c.1))
                    .unwrap_or_default(),
                split: splits.get(&pk).is_some_and(|&n| n > 1),
                fixed_amount: splits.get(&pk).is_some_and(|&n| n > 1)
                    || orig.is_some_and(|o| to_cents(o) != to_cents(amount)),
                category_kind: txn_category
                    .get(&pk)
                    .and_then(|c| type_by_pk.get(&c.1).copied()),
                other_account: other,
                holding: held.map(|h| holding_symbols.get(&h).cloned().unwrap_or_default()),
                gid: gid.unwrap_or_default(),
                pending: status == Some(1),
            });
        }
    }
    txns.sort_by_key(|t| (t.date, t.pk));
    let mut categories: Vec<Vec<String>> = categories_by_pk.keys().map(|&pk| path_of(pk)).collect();
    categories.sort();
    // Two categories may share a path: the lowest key gives the type, so
    // every read agrees.
    let mut typed: Vec<(i64, i64)> = type_by_pk.iter().map(|(&pk, &k)| (pk, k)).collect();
    typed.sort();
    let mut category_types: HashMap<Vec<String>, i64> = HashMap::new();
    let mut path_kinds: HashMap<Vec<String>, Vec<i64>> = HashMap::new();
    for &(pk, k) in &typed {
        path_kinds.entry(path_of(pk)).or_default().push(k);
    }
    for (pk, k) in typed {
        category_types.entry(path_of(pk)).or_insert(k);
    }
    let mut category_links: HashMap<Vec<String>, usize> = HashMap::new();
    for (&pk, &n) in &links_by_pk {
        if categories_by_pk.contains_key(&pk) {
            *category_links.entry(path_of(pk)).or_default() += n;
        }
    }
    for (&pk, node) in &mut category_nodes {
        node.path = path_of(pk);
        node.links = links_by_pk.get(&pk).copied().unwrap_or_default();
    }
    for (row, (_, category)) in txn_category {
        if let Some(node) = category_nodes.get_mut(&category) {
            node.rows.push(row);
        }
    }
    link_creation_times(conn, &schema, &category_ids, &txn_ids, &mut category_nodes, &txns)?;
    // Investment rows: symbol, shares and price.
    let inv_ids = schema.ids(|n| n.starts_with("Investment") && n.ends_with("Transaction"));
    let icol = |p: &[&str], prefix: &str| schema.column(conn, &inv_ids, p, prefix);
    let mut trades = HashMap::new();
    if let (Some(sym), Some(sh), Some(pr)) = (
        icol(&["ZSYMBOL", "ZSYMBOL1"], "ZSYMBOL")?,
        icol(&["ZNUMBEROFSHARES", "ZNUMBEROFSHARES1"], "ZNUMBEROFSHARES")?,
        icol(&["ZPRICEPERSHARE", "ZPRICEPERSHARE1"], "ZPRICEPERSHARE")?,
    ) {
        let sql = format!(
            "SELECT Z_PK, {sym}, {sh}, {pr} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
            join_ids(&inv_ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, Option<f64>>(2)?,
                    r.get::<_, Option<f64>>(3)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, symbol, shares, price) = row.map_err(sql_err)?;
            trades.insert(
                pk,
                Trade {
                    symbol: symbol.unwrap_or_default(),
                    shares: shares.unwrap_or(0.0),
                    price: price.unwrap_or(0.0),
                },
            );
        }
    }
    Ok(Store {
        file_name: String::new(),
        layout,
        accounts,
        txns,
        categories,
        category_types,
        category_nodes,
        path_kinds,
        category_links,
        trades,
        holdings: holdings(conn, &schema)?,
    })
}

/// Every investment holding.
fn holdings(conn: &Connection, schema: &Schema) -> Result<Vec<Holding>, String> {
    let ids = schema.ids(|n| n == "InvestmentHolding");
    let col = |p: &[&str], prefix: &str| schema.column(conn, &ids, p, prefix);
    let (Some(sym), Some(open), Some(acct), Some(gid)) = (
        col(&["ZSYMBOL", "ZSYMBOL1"], "ZSYMBOL")?,
        col(&["ZOPENNINGNUMBEROFSHARES"], "ZOPENNINGNUMBEROFSHARES")?,
        col(&["ZINVESTMENTACCOUNT"], "ZINVESTMENTACCOUNT")?,
        col(&["ZGID"], "ZGID")?,
    ) else {
        return Ok(Vec::new());
    };
    let price = col(&["ZPRICEPERSHARE", "ZPRICEPERSHARE1"], "ZPRICEPERSHARE")?
        .unwrap_or_else(|| "0".into());
    let sql = format!(
        "SELECT {gid}, {acct}, {sym}, {open}, {price} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
        join_ids(&ids)
    );
    let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok(Holding {
                gid: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                account: r.get::<_, Option<i64>>(1)?.unwrap_or_default(),
                symbol: r
                    .get::<_, Option<String>>(2)?
                    .unwrap_or_default()
                    .trim()
                    .to_uppercase(),
                shares: r.get::<_, Option<f64>>(3)?.unwrap_or_default(),
                price: r.get::<_, Option<f64>>(4)?.unwrap_or_default(),
            })
        })
        .map_err(sql_err)?;
    rows.collect::<Result<_, _>>().map_err(sql_err)
}

/// Each investment holding's symbol, upper case, by its Z_PK.
fn holding_symbols(conn: &Connection, schema: &Schema) -> Result<HashMap<i64, String>, String> {
    let ids = schema.ids(|n| n == "InvestmentHolding");
    let Some(sym) = schema.column(conn, &ids, &["ZSYMBOL", "ZSYMBOL1"], "ZSYMBOL")? else {
        return Ok(HashMap::new());
    };
    let sql = format!(
        "SELECT Z_PK, {sym} FROM ZSYNCOBJECT WHERE Z_ENT IN ({})",
        join_ids(&ids)
    );
    let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
    let rows = stmt
        .query_map([], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?))
        })
        .map_err(sql_err)?;
    let mut out = HashMap::new();
    for row in rows {
        let (pk, s) = row.map_err(sql_err)?;
        out.insert(pk, s.unwrap_or_default().trim().to_uppercase());
    }
    Ok(out)
}

fn join_ids(ids: &[i64]) -> String {
    if ids.is_empty() {
        return "-1".into();
    }
    ids.iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

fn to_cents(x: f64) -> i64 {
    (x * 100.0).round() as i64
}

/// A Core Data timestamp as a date on this computer's clock.
pub fn core_data_date(seconds: f64) -> Option<NaiveDate> {
    let unix = seconds.floor() as i64 + CORE_DATA_EPOCH;
    Local
        .timestamp_opt(unix, 0)
        .single()
        .map(|d| d.date_naive())
}

// --- Matching MoneyWiz accounts with the exports --------------------------

fn norm_name(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// MoneyWiz account pk to the export account it follows. A cash account
/// follows an export only when `[moneywiz.accounts]` names it: the owner
/// records cash by hand, so a name that happens to match never links it.
pub fn links(
    store: &Store,
    cfg: Option<&MoneyWiz>,
    export_accounts: &[String],
) -> BTreeMap<i64, String> {
    let mut out = BTreeMap::new();
    let mapping = cfg.map(|c| c.accounts.clone()).unwrap_or_default();
    for a in &store.accounts {
        if let Some(target) = mapping.get(&a.name) {
            if !target.is_empty() {
                out.insert(a.pk, target.clone());
            }
            continue;
        }
        if a.kind == "CashAccount" {
            continue;
        }
        if let Some(e) = export_accounts
            .iter()
            .find(|e| norm_name(e) == norm_name(&a.name))
        {
            out.insert(a.pk, e.clone());
        }
    }
    out
}

/// A ledger row that is the cash side of a buy or sell ("trade buy").
fn is_trade_leg(text: &str) -> bool {
    text == "trade" || text.starts_with("trade ")
}

/// Links an investment account that `[moneywiz.investments]` maps, and
/// `[moneywiz.accounts]` does not name, to the cash rows of its broker
/// account: the one export account whose broker ids (`ledger_ids`) the
/// mapping takes, all of them. Several such exports (a CAD and a USD side)
/// narrow to the account's currency, then to the one with trade legs; still
/// several, or none, links nothing.
fn investment_links(
    store: &Store,
    cfg: Option<&MoneyWiz>,
    inbox: &Inbox,
    export_accounts: &[String],
    links: &mut BTreeMap<i64, String>,
) {
    let Some(cfg) = cfg else { return };
    let mut ids: BTreeMap<&str, Vec<(&str, &str, &str)>> = BTreeMap::new();
    for f in &inbox.files {
        for (e, set) in &f.ledger_ids {
            let v = ids.entry(e.as_str()).or_default();
            v.extend(
                set.iter()
                    .map(|(b, i)| (f.format.as_str(), b.as_str(), i.as_str())),
            );
        }
    }
    for a in &store.accounts {
        if links.contains_key(&a.pk) || cfg.accounts.contains_key(&a.name) {
            continue;
        }
        let Some(mapping) = cfg.investments.get(&a.name) else {
            continue;
        };
        let taken: Vec<&String> = links.values().collect();
        let mut found: Vec<&String> = export_accounts
            .iter()
            .filter(|e| !taken.contains(e))
            .filter(|e| {
                ids.get(e.as_str()).is_some_and(|v| {
                    !v.is_empty()
                        && v.iter()
                            .all(|(f, b, i)| crate::moneywiz_invest::spec_takes(mapping, f, b, i))
                })
            })
            .collect();
        if found.len() > 1 && !a.currency.is_empty() {
            found.retain(|e| {
                inbox
                    .txns
                    .iter()
                    .find(|t| &t.account == *e)
                    .is_some_and(|t| t.currency.eq_ignore_ascii_case(&a.currency))
            });
        }
        // Still several (a second account of the type with cash only): the
        // one with trade legs, since the mapped buy and sell rows come from it.
        if found.len() > 1 {
            found.retain(|e| {
                inbox
                    .txns
                    .iter()
                    .any(|t| &t.account == *e && is_trade_leg(&t.text))
            });
        }
        if let [e] = found[..] {
            links.insert(a.pk, e.clone());
        }
    }
}

/// The sync report's "Broker trades" part: per investment account that
/// `[moneywiz.investments]` maps, the broker buys and sells MoneyWiz lacks
/// (counts and symbols only). Also the names of those accounts, which the
/// sync does not leave alone. Empty when nothing is mapped.
fn broker_rows(
    store: &Store,
    cfg: &crate::config::Config,
    home: &Path,
) -> Vec<crate::moneywiz_invest::Row> {
    use crate::moneywiz_invest as inv;
    let Some(m) = cfg.moneywiz.as_ref().filter(|m| !m.investments.is_empty()) else {
        return Vec::new();
    };
    let Ok(h) = crate::ledger::load_dir(&home.join("inbox"), cfg) else {
        return Vec::new();
    };
    let (adjust, _) = inv::holding_adjustments(&h.trades, &m.investments, &m.holdings);
    let mut trades = h.trades;
    trades.extend(adjust);
    let snaps = crate::pdf::sunlife::snapshots(&home.join("inbox"));
    let _ = inv::statement_lots(store, &mut trades, &snaps, &m.investments);
    inv::compare(store, &trades, &m.investments)
}

/// Sets each investment account's `trades`: the cash of the broker trades
/// MoneyWiz lacks, which `edit --fixes` adds after the sync. Only a trade
/// whose cash leg the export holds counts (a Wealthsimple "trade buy" row):
/// that leg is in the bank's balance, but the sync leaves it to the buy row.
/// A plan whose export has no legs (Sun Life) keeps its balance as it is.
pub fn add_pending_trades(
    plan: &mut Plan,
    store: &Store,
    inbox: &Inbox,
    cfg: &crate::config::Config,
    home: &Path,
) {
    let rows = broker_rows(store, cfg, home);
    for ap in &mut plan.accounts {
        let Some(account) = store.account(ap.mw) else {
            continue;
        };
        let mut legs: Vec<(NaiveDate, i64)> = inbox
            .txns
            .iter()
            .filter(|t| t.account == ap.export_account && is_trade_leg(&t.text))
            .map(|t| (t.date, t.cents))
            .collect();
        ap.trades = rows
            .iter()
            .filter(|r| r.account == account.name)
            .flat_map(|r| &r.missing_trades)
            .filter_map(|t| {
                let cash = crate::moneywiz_invest::trade_cash(t, &account.currency);
                let cents = (cash * 100.0).round() as i64;
                if cents == 0 {
                    return None;
                }
                // Settlement can date the leg a few days after the trade.
                let leg = legs
                    .iter()
                    .position(|&(d, c)| c == cents && (d - t.date).num_days().abs() <= 5)?;
                legs.swap_remove(leg);
                Some((t.date, cents))
            })
            .collect();
    }
}

impl AccountPlan {
    /// The cash of the pending broker trades up to a day (all with None).
    pub fn trades_upto(&self, day: Option<NaiveDate>) -> i64 {
        self.trades
            .iter()
            .filter(|(d, _)| day.is_none_or(|day| *d <= day))
            .map(|(_, c)| c)
            .sum()
    }
}

fn broker_trades(store: &Store, cfg: &crate::config::Config, home: &Path) -> (Vec<String>, String) {
    let rows = broker_rows(store, cfg, home);
    if rows.is_empty() {
        return (Vec::new(), String::new());
    }
    let mut names: Vec<String> = rows.iter().map(|r| r.account.clone()).collect();
    names.dedup();
    let mut missing: BTreeMap<&str, (usize, Vec<&str>)> = BTreeMap::new();
    for r in rows.iter().filter(|r| r.missing > 0) {
        let e = missing.entry(&r.account).or_default();
        e.0 += r.missing;
        e.1.push(&r.symbol);
    }
    let mut out = String::from("\n## Broker trades\n\n");
    if missing.is_empty() {
        out.push_str(&format!(
            "The {} investment accounts in `[moneywiz.investments]` hold every buy and sell of their broker files.\n",
            names.len()
        ));
    } else {
        out.push_str("| MoneyWiz account | Trades to add | Symbols |\n|---|---|---|\n");
        for (account, (n, symbols)) in &missing {
            out.push_str(&format!("| {account} | {n} | {} |\n", symbols.join(", ")));
        }
        out.push_str(
            "\n`bin/cashcast moneywiz edit --fixes` adds them (`--dry-run` first). The sync above sends the cash rows only.\n",
        );
    }
    (names, out)
}

/// What one sync would do for one linked account.
#[derive(Default, Clone)]
pub struct AccountPlan {
    pub mw: i64,
    pub export_account: String,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub bank_rows: usize,
    pub matched: usize,
    /// Indexes into the inbox transactions.
    pub add: Vec<usize>,
    /// (MoneyWiz pk, inbox index): same transaction, different amount.
    pub fix: Vec<(i64, usize)>,
    /// MoneyWiz rows in the window with no bank row.
    pub only_in_moneywiz: Vec<i64>,
    /// MoneyWiz rows that a bank row matched, with the same or another amount.
    pub matched_mw: Vec<i64>,
    /// MoneyWiz rows standing in for a month the bank never issued (the
    /// statements around it agree with them): left alone, and covered.
    pub stood_in: Vec<i64>,
    /// In `[moneywiz.trust_bank]`: the bank wins even when the sync moves
    /// MoneyWiz away from the bank's balance.
    pub trust_bank: bool,
    /// (MoneyWiz pk, inbox index) for each one-to-one match: what the bank
    /// calls a row the owner entered (`moneywiz categorize` learns from it).
    pub pairs: Vec<(i64, usize)>,
    /// Bank rows that match more than one MoneyWiz row equally well (or the
    /// other way round). Nothing is added or fixed for them: the owner picks.
    pub conflicts: Vec<Conflict>,
    pub bank_balance: Option<Balance>,
    pub note: Option<String>,
    /// MoneyWiz reconcile rows in the period (not yet offset): the owner's
    /// stand-ins for rows the bank lists. The sync offsets them.
    pub reconcile: Vec<i64>,
    /// MoneyWiz rows in the period with no bank row, offset because the
    /// bank balance proves they stood in for the rows the sync adds.
    pub stand_in: Vec<i64>,
    /// The account's cash comes from stock plan statements, and
    /// `[moneywiz.investments]` maps it: shares arrive by vest or payroll
    /// purchase, and a sale's cash is a statement row. Its corrections stay
    /// rows (`edit --fixes` folds nothing and keeps the opening balance).
    pub stock_plan: bool,
    /// Stock plan: buy and sell rows whose cash is not offset yet. They move
    /// shares only, so each gets an offset (owner, 2026-11-16).
    pub share_moves: Vec<i64>,
    /// Stock plan: the cash before the first statement row, as the
    /// statements show it: the bank balance less the statement rows (0 with
    /// no balance to tell, or when it is below 0 by less than the gate's
    /// room: a balance read on the site may leave out the dividends).
    pub start_cash: i64,
    /// Stock plan: the correction that brings MoneyWiz's cash before the
    /// first statement row to `start_cash` (its opening balance and early
    /// rows stay).
    pub start_fix: i64,
    /// Around a month the bank never issued: (last missing day, amount) of
    /// the correction that makes MoneyWiz move across the span as the
    /// statements do. Its rows stand in and are left alone.
    pub span_fix: Vec<(NaiveDate, i64)>,
    /// Investment account: the cash of the broker trades MoneyWiz lacks
    /// (day, cents; below zero for a buy). `edit --fixes` adds them after
    /// the sync, so the gate and the balance correction count them.
    pub trades: Vec<(NaiveDate, i64)>,
    /// An account the bank gives only statements for: (day, balance)
    /// MoneyWiz must hold on each statement day (`span_fix` gets it there).
    pub statement_days: Vec<(NaiveDate, i64)>,
}

/// Bank rows and MoneyWiz rows that pair up equally well in more than one way.
#[derive(Clone, Debug)]
pub struct Conflict {
    /// Inbox indexes.
    pub rows: Vec<usize>,
    /// MoneyWiz pks.
    pub candidates: Vec<i64>,
}

/// A `[moneywiz.balances]` value, "AMOUNT@YYYY-MM-DD": (cents, day).
pub fn read_balance(value: &str) -> Option<(i64, chrono::NaiveDate)> {
    let (a, d) = value.split_once('@')?;
    let a: f64 = a.trim().replace(',', "").parse().ok()?;
    let d = chrono::NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d").ok()?;
    Some(((a * 100.0).round() as i64, d))
}

/// Whether a row comes from a bank or card export, not from MoneyWiz itself.
pub(crate) fn from_bank(inbox: &Inbox, t: &Txn) -> bool {
    inbox
        .files
        .get(t.file)
        .is_none_or(|f| !f.format.starts_with("MoneyWiz"))
}

/// Each export account's newest download day: the latest saved day of a
/// bank file holding its rows (`inbox::saved_day`), duplicates included: a
/// new download that repeats an older file's rows is still a download.
fn export_saved(dir: &Path, inbox: &Inbox, today: NaiveDate) -> HashMap<String, NaiveDate> {
    let mut out: HashMap<String, NaiveDate> = HashMap::new();
    for (f, accounts) in inbox.files.iter().zip(&inbox.file_accounts) {
        if f.format.starts_with("MoneyWiz") {
            continue;
        }
        let Some(day) = crate::inbox::saved_day(&dir.join(&f.file_name), today) else {
            continue;
        };
        for a in accounts {
            let slot = out.entry(a.clone()).or_insert(day);
            *slot = (*slot).max(day);
        }
    }
    out
}

/// The most days an export may age: the `fetch.stale_days` setting, the
/// same limit `fetch plan` uses (7 when it cannot be read).
fn stale_limit() -> i64 {
    match crate::core::settings::get("fetch.stale_days") {
        Ok(crate::core::settings::Value::Int(n)) if n > 0 => n,
        _ => 7,
    }
}

/// The same for a crypto-only service: `fetch.crypto_stale_days` (31).
fn crypto_stale_limit() -> i64 {
    match crate::core::settings::get("fetch.crypto_stale_days") {
        Ok(crate::core::settings::Value::Int(n)) if n > 0 => n,
        _ => 31,
    }
}

/// Export accounts whose every file is one of `formats`: those only
/// crypto-only services read (`fetch::crypto_formats`) get the crypto age
/// limit, those only `fetch.monthly` services read get 35 days.
pub(crate) fn accounts_only(
    inbox: &Inbox,
    formats: &[String],
) -> std::collections::HashSet<String> {
    let mut crypto = std::collections::HashSet::new();
    let mut other = std::collections::HashSet::new();
    for (f, accounts) in inbox.files.iter().zip(&inbox.file_accounts) {
        let set = if formats.contains(&f.format) {
            &mut crypto
        } else {
            &mut other
        };
        set.extend(accounts.iter().cloned());
    }
    crypto.retain(|a| !other.contains(a));
    crypto
}

/// An export needs a new download when its newest row and its newest
/// download are both more than `limit` days old. A recent download with old
/// rows is an account with no activity since: current.
/// `closed`: the export has no rows and both the bank and MoneyWiz hold
/// 0.00 (an emptied account read from statements): nothing to download.
fn export_old(
    to: Option<NaiveDate>,
    saved: Option<NaiveDate>,
    today: NaiveDate,
    closed: bool,
    limit: i64,
) -> bool {
    let old = |d: NaiveDate| (today - d).num_days() > limit;
    !closed && to.is_none_or(old) && saved.is_none_or(old)
}

#[derive(Clone)]
pub struct Plan {
    pub accounts: Vec<AccountPlan>,
    /// MoneyWiz accounts with no export (cash, for example): left alone.
    pub untouched: Vec<i64>,
    /// Export accounts with no MoneyWiz account.
    pub unlinked_exports: Vec<String>,
    /// "Accounts" named after their file: a CSV with no account column (TD,
    /// CIBC). Not real accounts, so not unlinked ones either.
    pub file_named: Vec<String>,
    /// Inbox rows of a tracked account that are the other side of a move
    /// into or out of a `[moneywiz.gift_accounts]` account, with the gift
    /// category path they get (an expense or an income, never a transfer).
    pub gift: HashMap<usize, Vec<String>>,
    /// Bank rows `find_moves` leaves out: the sync would not add their pair
    /// back as one transfer (`drop_unsafe_pairs`).
    pub skip_repair: HashSet<usize>,
}

/// The category path a `[moneywiz.gift_accounts]` value names; empty means
/// People/Gifts.
fn gift_path(value: &str) -> Vec<String> {
    let path: Vec<String> = value
        .split('/')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect();
    if path.is_empty() {
        vec!["People".into(), "Gifts".into()]
    } else {
        path
    }
}

/// Bank rows that are the other side of a move into or out of a gift
/// account: opposite amounts at most 3 days apart, on one day or with the
/// text of a transfer. The closest days pair
/// first, and each gift row pairs once.
fn gift_rows(inbox: &Inbox, cfg: Option<&MoneyWiz>) -> HashMap<usize, Vec<String>> {
    let Some(gifts) = cfg.map(|c| &c.gift_accounts).filter(|g| !g.is_empty()) else {
        return HashMap::new();
    };
    let is_gift = |t: &Txn| gifts.contains_key(t.account.as_str());
    let mut found = Vec::new();
    for (i, t) in inbox.txns.iter().enumerate() {
        if t.cents == 0 || is_gift(t) || !from_bank(inbox, t) {
            continue;
        }
        for (j, g) in inbox.txns.iter().enumerate() {
            let gap = (g.date - t.date).num_days().abs();
            if is_gift(g)
                && g.cents == -t.cents
                && gap <= 3
                && (gap == 0
                    || crate::text::transfer_like(&t.text)
                    || crate::text::transfer_like(&g.text))
            {
                found.push((gap, t.date, i, j));
            }
        }
    }
    found.sort();
    let (mut used_rows, mut used_gifts) = (HashSet::new(), HashSet::new());
    let mut out = HashMap::new();
    for (_, _, i, j) in found {
        if used_rows.insert(i) && used_gifts.insert(j) {
            out.insert(i, gift_path(&gifts[inbox.txns[j].account.as_str()]));
        }
    }
    out
}

fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3 && !w.chars().any(|c| c.is_ascii_digit()))
        .map(|w| w.to_uppercase())
        .collect()
}

fn similar(a: &str, b: &str) -> bool {
    let (wa, wb) = (words(a), words(b));
    !wa.is_empty() && wa.intersection(&wb).next().is_some()
}

/// The best set of 2 to 6 of `cents` whose sum is within $1 and 0.5 % of `want`:
/// the smallest difference first, then the fewest rows.
fn group_sum(cents: &[i64], want: i64) -> Option<Vec<usize>> {
    fn walk(
        cents: &[i64],
        want: i64,
        start: usize,
        pick: &mut Vec<usize>,
        sum: i64,
        best: &mut Option<(i64, usize, Vec<usize>)>,
    ) {
        if pick.len() >= 2 {
            let diff = (sum - want).abs();
            if diff <= 100
                && diff * 200 <= want.abs()
                && best
                    .as_ref()
                    .is_none_or(|b| (diff, pick.len()) < (b.0, b.1))
            {
                *best = Some((diff, pick.len(), pick.clone()));
            }
        }
        if pick.len() == 6 || best.as_ref().is_some_and(|b| b.0 == 0) {
            return;
        }
        for x in start..cents.len() {
            // Same direction for all rows: past the target is never closer.
            if (sum + cents[x]).abs() > want.abs() + 100 {
                continue;
            }
            pick.push(x);
            walk(cents, want, x + 1, pick, sum + cents[x], best);
            pick.pop();
        }
    }
    let mut best = None;
    walk(cents, want, 0, &mut Vec::new(), 0, &mut best);
    best.map(|b| b.2)
}

/// `corrected`, for the engine binary.
pub fn corrected_amounts(store: &Store) -> HashMap<i64, i64> {
    corrected(store)
}

/// The amount of a MoneyWiz row with its cashcast corrections added.
pub(crate) fn corrected(store: &Store) -> HashMap<i64, i64> {
    let mut out: HashMap<i64, i64> = store.txns.iter().map(|t| (t.pk, t.cents)).collect();
    for t in &store.txns {
        if let Some(target) = t.fixes()
            && let Some(c) = out.get_mut(&target)
        {
            *c += t.cents;
        }
    }
    out
}

/// The running engine binary's size and modified time: a rebuilt engine
/// may plan differently, so it must not reuse an older run's report.
fn engine_build() -> String {
    std::env::current_exe().map_or(String::new(), |p| build_stamp(&p))
}

fn build_stamp(exe: &Path) -> String {
    std::fs::metadata(exe)
        .map(|m| format!("{}@{:?}", m.len(), m.modified().ok()))
        .unwrap_or_default()
}

/// Sets the stock plan fields of an account's plan (`AccountPlan::stock_plan`).
/// The start correction applies only when no earlier row of the account was
/// left out (`since`), so the statement rows are the whole history. Runs
/// after the matching: a MoneyWiz row a statement row pairs with (loose
/// matching reaches before the first one) is not start cash.
fn stock_plan(
    store: &Store,
    inbox: &Inbox,
    bank: &[usize],
    invested: bool,
    export_account: &str,
    amounts: &HashMap<i64, i64>,
    ap: &mut AccountPlan,
) {
    let statement = |i: usize| {
        inbox
            .files
            .get(inbox.txns[i].file)
            .is_some_and(|f| f.format == crate::pdf::ETRADE_STOCKPLAN)
    };
    let (Some(from), Some(to)) = (ap.from, ap.to) else {
        return;
    };
    if !invested || !bank.iter().all(|&i| statement(i)) {
        return;
    }
    ap.stock_plan = true;
    // Rows up to the day the balance is checked, so the check sees every offset.
    let last = ap
        .bank_balance
        .as_ref()
        .and_then(|b| b.as_of)
        .map_or(to, |d| d.max(to));
    let rows = || store.txns.iter().filter(|t| t.account == ap.mw);
    ap.share_moves = rows()
        .filter(|t| SHARE_MOVES.contains(&t.entity.as_str()) && t.date <= last)
        .filter(|t| amounts[&t.pk] != 0)
        .map(|t| t.pk)
        .collect();
    let earlier = inbox
        .txns
        .iter()
        .any(|t| t.account == export_account && from_bank(inbox, t) && t.date < from);
    if earlier {
        return;
    }
    let rows_sum: i64 = bank.iter().map(|&i| inbox.txns[i].cents).sum();
    ap.start_cash = match &ap.bank_balance {
        Some(b) if b.as_of.is_none_or(|d| d >= to) => {
            let implied = b.cents - rows_sum;
            let room = (b.cents.abs() / 20).max(10_000);
            if (-room..0).contains(&implied) {
                0
            } else {
                implied
            }
        }
        _ => 0,
    };
    let opening = store.account(ap.mw).map_or(0, |a| a.opening_cents);
    let cash_before: i64 = rows()
        .filter(|t| !SHARE_MOVES.contains(&t.entity.as_str()))
        .filter(|t| {
            if t.memo.starts_with(START_MEMO) {
                return true;
            }
            t.date < from
                && !ap.matched_mw.contains(&t.pk)
                && (t.memo.starts_with(BALANCE_MEMO) || !t.is_cashcast_correction())
        })
        .map(|t| amounts[&t.pk])
        .sum();
    ap.start_fix = ap.start_cash - (opening + cash_before);
}

/// Drops MoneyWiz rows that form a card check: a charge of 1.00 or less and
/// its reversal, in one account on one day with the same text. They sum to
/// zero, and the bank side drops them too (`inbox::drop_reversal_pairs`), so
/// they need no offset.
fn drop_card_checks(store: &Store, amounts: &HashMap<i64, i64>, pks: &mut Vec<i64>) {
    let rows: HashMap<i64, &MwTxn> = store.txns.iter().map(|t| (t.pk, t)).collect();
    let mut gone = vec![false; pks.len()];
    for i in 0..pks.len() {
        let (Some(a), Some(&ca)) = (rows.get(&pks[i]), amounts.get(&pks[i])) else {
            continue;
        };
        if gone[i] || ca == 0 || ca.abs() > 100 || a.text.is_empty() {
            continue;
        }
        let pair = (i + 1..pks.len()).find(|&j| {
            !gone[j]
                && rows
                    .get(&pks[j])
                    .is_some_and(|b| b.account == a.account && b.date == a.date && b.text == a.text)
                && amounts.get(&pks[j]) == Some(&-ca)
        });
        if let Some(j) = pair {
            gone[i] = true;
            gone[j] = true;
        }
    }
    let mut n = 0;
    pks.retain(|_| {
        n += 1;
        !gone[n - 1]
    });
}

/// The plan the sync and every report use: `plan_unchecked`, with the pairs
/// the next sync would not add back as one transfer left out
/// (`drop_unsafe_pairs`), so a bank row waits only for a repair
/// `edit --fixes` really proposes. `edit --fixes` reads `plan_unchecked`,
/// drops the held accounts, then calls `drop_unsafe_pairs` itself.
pub fn plan(store: &Store, inbox: &Inbox, cfg: Option<&MoneyWiz>) -> Result<Plan, String> {
    crate::profile::timed("plan (match rows to bank)", || {
        let mut p = crate::profile::timed("plan_unchecked", || plan_unchecked(store, inbox, cfg))?;
        plan_checked(&mut p, store, inbox, cfg);
        Ok(p)
    })
}

fn plan_checked(p: &mut Plan, store: &Store, inbox: &Inbox, cfg: Option<&MoneyWiz>) {
    // `edit --fixes` leaves the held accounts out (`drop_held`), so a pair
    // with a side in one is no repair: nothing waits for it.
    if let Ok(mode) = mode(cfg) {
        // The same plan again, to drop the held accounts from: a copy of the first.
        let mut probe = p.clone();
        let held: HashSet<String> = drop_held(&mut probe, store, inbox, mode)
            .into_iter()
            .map(|(account, _)| account)
            .collect();
        if !held.is_empty() {
            for (a, b) in find_moves(store, &inbox.txns, p, None).pairs {
                let (i, j) = (a.bank(), b.bank());
                if held.contains(&inbox.txns[i].account) || held.contains(&inbox.txns[j].account) {
                    p.skip_repair.insert(i);
                    p.skip_repair.insert(j);
                }
            }
        }
    }
    drop_unsafe_pairs(p, store, inbox, cfg);
}

pub fn plan_unchecked(
    store: &Store,
    inbox: &Inbox,
    cfg: Option<&MoneyWiz>,
) -> Result<Plan, String> {
    let since = match cfg.and_then(|c| c.since.as_deref()) {
        Some(s) => Some(
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|_| "[moneywiz] since must be \"YYYY-MM-DD\"")?,
        ),
        None => None,
    };
    let days = cfg.and_then(|c| c.match_days).unwrap_or(4).clamp(0, 31);
    let loose = match cfg.and_then(|c| c.matching.as_deref()).unwrap_or("strict") {
        "strict" => false,
        "loose" => true,
        _ => return Err("[moneywiz] match must be \"strict\" or \"loose\"".into()),
    };
    let mut export_accounts: Vec<String> = inbox
        .txns
        .iter()
        .filter(|t| from_bank(inbox, t))
        .filter(|t| !cfg.is_some_and(|c| c.gift_accounts.contains_key(t.account.as_str())))
        .map(|t| t.account.clone())
        .collect();
    export_accounts.sort();
    export_accounts.dedup();
    let mut links = links(store, cfg, &export_accounts);
    investment_links(store, cfg, inbox, &export_accounts, &mut links);
    let amounts = corrected(store);
    // Several files may give one account's balance (a statement per
    // period): the newest wins, and a current one (no day) beats any day.
    let mut balances: HashMap<&String, &Balance> = HashMap::new();
    for (k, b) in inbox.files.iter().flat_map(|f| f.balances.iter()) {
        let newer = balances
            .get(k)
            .is_none_or(|old| match (old.as_of, b.as_of) {
                (None, _) => false,
                (Some(_), None) => true,
                (Some(o), Some(n)) => n >= o,
            });
        if newer {
            balances.insert(k, b);
        }
    }

    let mut plan = Plan {
        accounts: Vec::new(),
        untouched: store
            .accounts
            .iter()
            .map(|a| a.pk)
            .filter(|pk| !links.contains_key(pk))
            .collect(),
        unlinked_exports: Vec::new(),
        file_named: Vec::new(),
        gift: gift_rows(inbox, cfg),
        skip_repair: HashSet::new(),
    };
    let stems: HashSet<&str> = inbox
        .files
        .iter()
        .map(|f| {
            f.file_name
                .rsplit_once('.')
                .map_or(f.file_name.as_str(), |(s, _)| s)
        })
        .collect();
    for e in export_accounts
        .iter()
        .filter(|e| !links.values().any(|v| v == *e))
        .filter(|e| !cfg.is_some_and(|c| c.not_tracked.contains_key(e.as_str())))
    {
        if stems.contains(e.as_str()) {
            plan.file_named.push(e.clone());
        } else {
            plan.unlinked_exports.push(e.clone());
        }
    }
    for (&mw, export_account) in &links {
        let account = store.account(mw).expect("linked account exists");
        let mut ap = AccountPlan {
            mw,
            export_account: export_account.clone(),
            trust_bank: cfg.is_some_and(|c| c.trust_bank.contains_key(&account.name)),
            ..Default::default()
        };
        // A balance read on the site (`[moneywiz.balances]`): the gate checks
        // the sync against it when the export gives none, or when it is as
        // new as the export's: a file whose rows start too high otherwise
        // moves MoneyWiz off the live balance (Wise, 2026-12-06).
        let site = cfg
            .and_then(|c| c.balances.iter().find(|(k, _)| k.trim() == account.name))
            .and_then(|(_, v)| read_balance(v))
            .map(|(cents, day)| Balance {
                cents,
                as_of: Some(day),
                source: "read on the site",
            });
        let file = balances.get(export_account).map(|b| (*b).clone());
        ap.bank_balance = match (file, site) {
            (Some(f), Some(s)) if f.as_of.is_some_and(|d| s.as_of >= Some(d)) => Some(s),
            (Some(f), _) => Some(f),
            (None, s) => s,
        };
        // A newer download with no balance (Wealthsimple's all-accounts
        // export) can hold rows after that day: carry the balance forward by
        // them, so the gate still checks the sync against the bank.
        let invested = cfg.is_some_and(|c| c.investments.contains_key(&account.name));
        // A plan whose export has no trade legs (Sun Life) spends each
        // contribution on funds the same day: its later rows move no cash,
        // so its balance is not carried forward by them.
        let no_legs = invested
            && !inbox
                .txns
                .iter()
                .any(|t| &t.account == export_account && is_trade_leg(&t.text));
        if let Some(b) = ap.bank_balance.as_mut()
            && let Some(day) = b.as_of
            && !no_legs
        {
            let later: Vec<&crate::export::Txn> = inbox
                .txns
                .iter()
                .filter(|t| &t.account == export_account && t.date > day)
                .filter(|t| from_bank(inbox, t))
                .collect();
            if let Some(last) = later.iter().map(|t| t.date).max() {
                b.cents += later.iter().map(|t| t.cents).sum::<i64>();
                b.as_of = Some(last);
            }
        }
        // Around a month the bank never issued, MoneyWiz's rows stand in.
        let sts = crate::moneywiz_diagnose::statements(inbox, export_account);
        let spans = crate::moneywiz_diagnose::stand_in_spans(&sts, |d| store.balance_on(mw, d));
        let span_fix: Vec<(NaiveDate, i64)> =
            crate::moneywiz_diagnose::stand_ins(&sts, |d| store.balance_on(mw, d))
                .into_iter()
                .map(|s| s.fix)
                .filter(|&(_, c)| c != 0)
                .collect();
        let spared = |d: NaiveDate| spans.iter().any(|&(a, b)| d >= a && d <= b);
        ap.stood_in = store
            .txns
            .iter()
            .filter(|t| t.account == mw && t.is_cash() && !t.is_correction() && spared(t.date))
            .map(|t| t.pk)
            .collect();
        let bank: Vec<usize> = (0..inbox.txns.len())
            .filter(|&i| &inbox.txns[i].account == export_account)
            .filter(|&i| from_bank(inbox, &inbox.txns[i]))
            .filter(|&i| since.is_none_or(|s| inbox.txns[i].date >= s))
            .filter(|&i| !spared(inbox.txns[i].date))
            // An account `[moneywiz.investments]` covers gets its trades as
            // buy and sell rows (`edit --fixes`); a ledger's cash leg of a
            // trade would count them twice.
            .filter(|&i| !(invested && is_trade_leg(&inbox.txns[i].text)))
            // A 0.00 row moves no money, and MoneyWiz does not save one.
            .filter(|&i| inbox.txns[i].cents != 0)
            .collect();
        ap.bank_rows = bank.len();
        // Only a span inside the checked days (`since`) gets its correction.
        ap.span_fix = span_fix
            .into_iter()
            .filter(|&(d, _)| since.is_none_or(|s| d >= s))
            .collect();
        // Statements and never a row (a Smart Investor plan): MoneyWiz
        // holds each statement's balance on its days.
        let no_rows = !inbox
            .txns
            .iter()
            .any(|t| &t.account == export_account && from_bank(inbox, t));
        if no_rows && !sts.is_empty() {
            ap.statement_days = crate::moneywiz_diagnose::statement_targets(&sts, since);
            ap.span_fix = crate::moneywiz_diagnose::statement_fixes(&ap.statement_days, |d| {
                store.balance_on(mw, d)
            });
        }
        let Some(from) = bank.iter().map(|&i| inbox.txns[i].date).min() else {
            ap.note = Some("no bank rows in the period".into());
            plan.accounts.push(ap);
            continue;
        };
        let to = bank
            .iter()
            .map(|&i| inbox.txns[i].date)
            .max()
            .expect("non-empty");
        (ap.from, ap.to) = (Some(from), Some(to));
        let bank_currency = bank
            .iter()
            .map(|&i| inbox.txns[i].currency.as_str())
            .find(|c| !c.is_empty())
            .unwrap_or("");
        if !account.currency.is_empty()
            && !bank_currency.is_empty()
            && !account.currency.eq_ignore_ascii_case(bank_currency)
        {
            ap.note = Some(format!(
                "skipped: MoneyWiz uses {}, the export {bank_currency}",
                account.currency
            ));
            plan.accounts.push(ap);
            continue;
        }
        // Loose: a hand row with the bank's exact amount pairs up to three
        // times `match_days` away (at most 14): the owner types the date late.
        let far = if loose { (days * 3).min(14) } else { days };
        let lo = from - chrono::Duration::days(far);
        let hi = to + chrono::Duration::days(far);
        let mw_rows: Vec<&MwTxn> = store
            .txns
            .iter()
            .filter(|t| {
                t.account == mw
                    && t.is_cash()
                    && !t.is_correction()
                    && t.date >= lo
                    && t.date <= hi
                    && !spared(t.date)
                    // An offset row (corrected to 0) is settled: never paired again.
                    && amounts[&t.pk] != 0
            })
            .collect();

        let mut bank_used = vec![false; bank.len()];
        let mut mw_used = vec![false; mw_rows.len()];
        // Pass 1: same amount, closest date.
        let mut pairs = Vec::new();
        for (bi, &i) in bank.iter().enumerate() {
            let b = &inbox.txns[i];
            for (mi, m) in mw_rows.iter().enumerate() {
                let gap = (b.date - m.date).num_days().abs();
                if gap <= days && amounts[&m.pk] == b.cents {
                    let alike = !similar(&b.text, &m.text) as i64;
                    pairs.push((gap, alike, bi, mi));
                }
            }
        }
        pairs.sort();
        for (_, _, bi, mi) in pairs {
            if !bank_used[bi] && !mw_used[mi] {
                bank_used[bi] = true;
                mw_used[mi] = true;
                ap.matched += 1;
                ap.matched_mw.push(mw_rows[mi].pk);
                ap.pairs.push((mw_rows[mi].pk, bank[bi]));
            }
        }
        // Pass 1b (loose): the same amount further away, closest first.
        if far > days {
            let mut pairs = Vec::new();
            for (bi, &i) in bank.iter().enumerate() {
                if bank_used[bi] {
                    continue;
                }
                let b = &inbox.txns[i];
                for (mi, m) in mw_rows.iter().enumerate() {
                    let gap = (b.date - m.date).num_days().abs();
                    if !mw_used[mi] && gap <= far && amounts[&m.pk] == b.cents {
                        pairs.push((gap, bi, mi));
                    }
                }
            }
            pairs.sort();
            for (_, bi, mi) in pairs {
                if !bank_used[bi] && !mw_used[mi] {
                    bank_used[bi] = true;
                    mw_used[mi] = true;
                    ap.matched += 1;
                    ap.matched_mw.push(mw_rows[mi].pk);
                    ap.pairs.push((mw_rows[mi].pk, bank[bi]));
                }
            }
        }
        // Pass 2: same payee (or same day) and same direction, other amount.
        // Loose: any payee and day in the window, an amount within 25 %.
        let mut pairs = Vec::new();
        for (bi, &i) in bank.iter().enumerate() {
            if bank_used[bi] {
                continue;
            }
            let b = &inbox.txns[i];
            for (mi, m) in mw_rows.iter().enumerate() {
                if mw_used[mi] || (!loose && (m.date < from || m.date > to)) {
                    continue;
                }
                let amount = amounts[&m.pk];
                let gap = (b.date - m.date).num_days().abs();
                let same_sign = (amount < 0) == (b.cents < 0);
                let close = (amount - b.cents).abs() * 4 <= b.cents.abs();
                // Same payee, but more than 3x apart: another transaction.
                let within_3x =
                    amount.abs() * 3 >= b.cents.abs() && b.cents.abs() * 3 >= amount.abs();
                let alike = similar(&b.text, &m.text) && within_3x;
                if gap <= days && same_sign && (alike || (close && (gap == 0 || loose))) {
                    // A close amount a day off beats a far one on the same
                    // day: 0 within 1 %, 1 within 5 %, 2 beyond.
                    let diff = (amount - b.cents).abs();
                    let near = if diff * 100 <= b.cents.abs() {
                        0
                    } else if diff * 20 <= b.cents.abs() {
                        1
                    } else {
                        2
                    };
                    pairs.push((!alike as i64, near, gap, diff, bi, mi));
                }
            }
        }
        pairs.sort();
        // A pair is a guess when another free pair for the same bank row or
        // the same MoneyWiz row is just as good (same payee test, same day
        // gap): fixing the amount of the wrong row would be worse than
        // listing them. The owner picks.
        for x in 0..pairs.len() {
            let (alike, near, gap, diff, bi, mi) = pairs[x];
            if bank_used[bi] || mw_used[mi] {
                continue;
            }
            let ties: Vec<(usize, usize)> = pairs
                .iter()
                .filter(|p| (p.0, p.1, p.2) == (alike, near, gap) && (!loose || p.3 == diff))
                .filter(|p| (p.4 == bi) != (p.5 == mi))
                .filter(|p| !bank_used[p.4] && !mw_used[p.5])
                .map(|p| (p.4, p.5))
                .collect();
            if ties.is_empty() {
                bank_used[bi] = true;
                mw_used[mi] = true;
                ap.fix.push((mw_rows[mi].pk, bank[bi]));
                ap.matched_mw.push(mw_rows[mi].pk);
                ap.pairs.push((mw_rows[mi].pk, bank[bi]));
                continue;
            }
            let mut rows: Vec<usize> = vec![bi];
            let mut candidates: Vec<usize> = vec![mi];
            for (b2, m2) in ties {
                rows.push(b2);
                candidates.push(m2);
            }
            rows.sort();
            rows.dedup();
            candidates.sort();
            candidates.dedup();
            if loose {
                // Loose ties: pair them in date order, but only through pairs
                // that passed the checks above. Rows left over stay free.
                let mut tied: Vec<(usize, usize)> = pairs
                    .iter()
                    .filter(|p| (p.0, p.1, p.2, p.3) == (alike, near, gap, diff))
                    .filter(|p| rows.contains(&p.4) && candidates.contains(&p.5))
                    .map(|p| (p.4, p.5))
                    .collect();
                tied.sort_by_key(|&(b, m)| (inbox.txns[bank[b]].date, mw_rows[m].date));
                for (b, m) in tied {
                    if !bank_used[b] && !mw_used[m] {
                        bank_used[b] = true;
                        mw_used[m] = true;
                        ap.fix.push((mw_rows[m].pk, bank[b]));
                        ap.matched_mw.push(mw_rows[m].pk);
                        ap.pairs.push((mw_rows[m].pk, bank[b]));
                    }
                }
                continue;
            }
            for &b in &rows {
                bank_used[b] = true;
            }
            for &m in &candidates {
                mw_used[m] = true;
            }
            ap.conflicts.push(Conflict {
                rows: rows.iter().map(|&b| bank[b]).collect(),
                candidates: candidates.iter().map(|&m| mw_rows[m].pk).collect(),
            });
        }
        // Pass 3 (loose): one MoneyWiz row the owner typed for several
        // purchases. It matches 2 to 6 free bank rows of the same direction
        // within a week whose sum is within $1 and 0.5 % of it (only rows left after pass 2).
        // When the bank wins, the lump goes and its bank rows are added
        // instead, so each day's balance and every cent match the bank.
        let bank_wins = loose
            && mode(cfg).is_ok_and(|m| m != "list")
            && cfg.and_then(|c| c.bank_wins).unwrap_or(false);
        if loose && !bank_wins {
            let mut order: Vec<usize> = (0..mw_rows.len()).filter(|&mi| !mw_used[mi]).collect();
            order.sort_by_key(|&mi| std::cmp::Reverse(amounts[&mw_rows[mi].pk].abs()));
            for mi in order {
                let m = mw_rows[mi];
                let want = amounts[&m.pk];
                let mut near: Vec<usize> = (0..bank.len())
                    .filter(|&bi| {
                        let t = &inbox.txns[bank[bi]];
                        !bank_used[bi]
                            && (t.cents < 0) == (want < 0)
                            && t.cents.abs() < want.abs()
                            && (t.date - m.date).num_days().abs() <= 7
                    })
                    .collect();
                near.sort_by_key(|&bi| (inbox.txns[bank[bi]].date - m.date).num_days().abs());
                near.truncate(16);
                let cents: Vec<i64> = near.iter().map(|&bi| inbox.txns[bank[bi]].cents).collect();
                if let Some(set) = group_sum(&cents, want) {
                    for x in set {
                        bank_used[near[x]] = true;
                        ap.matched += 1;
                    }
                    mw_used[mi] = true;
                    ap.matched_mw.push(m.pk);
                }
            }
        }
        ap.add = bank
            .iter()
            .enumerate()
            .filter(|(bi, _)| !bank_used[*bi])
            .map(|(_, &i)| i)
            .collect();
        ap.reconcile = store
            .txns
            .iter()
            .filter(|t| {
                t.account == mw
                    && t.is_balance_adjustment()
                    && t.date >= from
                    && t.date <= to
                    && amounts[&t.pk] != 0
            })
            .map(|t| t.pk)
            .collect();
        ap.only_in_moneywiz = mw_rows
            .iter()
            .enumerate()
            .filter(|(mi, m)| !mw_used[*mi] && m.date >= from && m.date <= to)
            .map(|(_, m)| m.pk)
            .collect();
        drop_card_checks(store, &amounts, &mut ap.only_in_moneywiz);
        stock_plan(
            store,
            inbox,
            &bank,
            invested,
            export_account,
            &amounts,
            &mut ap,
        );
        // The bank balance decides: when offsetting the MoneyWiz rows that no
        // bank row pairs with brings MoneyWiz closer to it, they stood in for
        // the rows the sync adds (the owner's rough or lumped entries).
        // List mode sends no offsets, so it only lists them.
        let offsets = loose && mode(cfg).is_ok_and(|m| m != "list");
        let extra: i64 = ap.only_in_moneywiz.iter().map(|pk| amounts[pk]).sum();
        let (diff, added) = sums(inbox, &ap, &amounts);
        let prove = match ap.bank_balance.as_ref() {
            _ if !offsets || extra == 0 => false,
            Some(b) if b.as_of.is_none_or(|d| d >= to) => {
                let before = store.balance_on(mw, b.as_of.unwrap_or(to));
                let without = (before + diff + added - b.cents).abs();
                let with = (before + diff + added - extra - b.cents).abs();
                // At least 1.00 closer, and within the gate's room.
                with + 100 <= without && with <= (b.cents.abs() / 20).max(10_000)
            }
            Some(_) => false,
            // No balance to prove it: only when the rows to add cover them
            // and the sync then moves MoneyWiz by half as much or less.
            None => {
                extra.abs() <= added.abs()
                    && (extra < 0) == (added < 0)
                    && (diff + added - extra).abs() * 2 <= (diff + added).abs()
            }
        };
        // `bank_wins`: the owner's entries are rough, so every MoneyWiz row
        // with no bank row in the synced period goes, proof or not.
        if prove || bank_wins {
            ap.stand_in = std::mem::take(&mut ap.only_in_moneywiz);
        }
        plan.accounts.push(ap);
    }
    Ok(plan)
}

// --- Links for the MoneyWiz app -------------------------------------------

/// Percent-encodes a URL query value.
pub fn encode(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn amount_text(cents: i64) -> String {
    format!(
        "{}.{:02}",
        cents.unsigned_abs() / 100,
        cents.unsigned_abs() % 100
    )
}

/// MoneyWiz names accounts in links without spaces.
fn link_account(name: &str) -> String {
    name.split_whitespace().collect()
}

fn clean_text(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(120)
        .collect()
}

/// A rejected path stays off the link. Only a single name can stand for a
/// longer path, and only when it identifies one branch.
fn category_for(
    store: &Store,
    t: &Txn,
    learned: &crate::moneywiz_categorize::Learned<'_>,
) -> Option<String> {
    let wanted: Vec<String> = t.category.iter().map(|c| c.to_lowercase()).collect();
    if !wanted.is_empty() {
        let mut exact = store.categories.iter().filter(|p| {
            p.len() == wanted.len() && p.iter().zip(&wanted).all(|(s, w)| s.to_lowercase() == *w)
        });
        if let Some(path) = exact.next() {
            if exact.any(|p| p != path) {
                return None;
            }
            return link_category(store, path, t.cents);
        }
        let [name] = wanted.as_slice() else {
            return None;
        };
        let mut leaves = store
            .categories
            .iter()
            .filter(|p| p.last().is_some_and(|s| s.to_lowercase() == *name));
        if let Some(path) = leaves.next() {
            if leaves.any(|p| p != path) {
                return None;
            }
            return link_category(store, path, t.cents);
        }
    }
    // Learn only for a missing category or an unfamiliar bank label.
    let path = learned.for_bank(t)?;
    link_category(store, &path, t.cents)
}

/// MoneyWiz creates missing levels of a slash-separated link for the row's
/// type. Follow the actual parent IDs so an income parent with the same
/// name as an expense parent cannot stand in for it.
fn link_category(store: &Store, path: &[String], cents: i64) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    let want = if cents < 0 { 1 } else { 2 };
    let mut parent = None;
    for (i, name) in path.iter().enumerate() {
        if name.is_empty() || name.trim() != name || name.contains('/') {
            return None;
        }
        let mut matches = store.category_nodes.iter().filter(|(_, node)| {
            node.parent == parent && node.kind == Some(want) && node.path == path[..=i]
        });
        let (&pk, _) = matches.next()?;
        if matches.next().is_some() {
            return None;
        }
        parent = Some(pk);
    }
    Some(path.join("/"))
}

#[derive(Clone)]
pub struct Link {
    /// Export account, date and signed amount for a ready correction. Preview
    /// and hold checks use these fields without parsing the URL or ID.
    pub(crate) correction: Option<(String, NaiveDate, i64)>,
    pub url: String,
    /// Inbox rows this link adds (two for a transfer).
    pub rows: Vec<usize>,
    pub kind: &'static str,
    /// What the link stands for, stable between runs: the bank row(s) it
    /// adds, or the MoneyWiz row and amount it corrects. Private: only its
    /// keyed hash is stored (`SentList`).
    pub id: String,
}

/// The identity of one bank row: its export account, date, amount and text.
fn row_id(t: &Txn) -> String {
    format!(
        "{}|{}|{}|{}",
        t.account,
        t.date,
        t.cents,
        clean_text(&t.text)
    )
}

fn transaction_link(
    account: &Account,
    t: &Txn,
    cents: i64,
    memo: &str,
    category: Option<String>,
) -> String {
    dated_link(account, t.date, &t.text, cents, memo, category)
}

/// A MoneyWiz link that adds one row of `cents` on `day`.
fn dated_link(
    account: &Account,
    day: NaiveDate,
    text: &str,
    cents: i64,
    memo: &str,
    category: Option<String>,
) -> String {
    let kind = if cents < 0 { "expense" } else { "income" };
    let text = clean_text(text);
    let mut q = vec![
        ("account", link_account(&account.name)),
        ("amount", amount_text(cents)),
        ("date", format!("{} 12:00:00", day.format("%Y-%m-%d"))),
        ("payee", text.clone()),
        ("description", text),
        ("memo", memo.to_string()),
    ];
    if !account.currency.is_empty() {
        q.push(("currency", account.currency.clone()));
    }
    if let Some(c) = category {
        q.push(("category", c));
    }
    q.push(("save", "true".into()));
    format!("moneywiz://{kind}?{}", query(&q))
}

fn query(q: &[(&str, String)]) -> String {
    q.iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect::<Vec<_>>()
        .join("&")
}

/// One side of a transfer between two linked accounts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// A plain MoneyWiz expense or income (pk) and the bank row it matches.
    Plain(i64, usize),
    /// A bank row MoneyWiz lacks (an inbox index).
    Missing(usize),
}

impl Leg {
    pub fn bank(self) -> usize {
        match self {
            Leg::Plain(_, i) | Leg::Missing(i) => i,
        }
    }
}

/// Two days apart at most for a move of an ordinary size.
pub const MOVE_DAYS: i64 = 3;
/// A wire or another large move can take up to a week.
pub const WIRE_DAYS: i64 = 7;
/// From this amount (1,000.00) a move counts as large.
pub const WIRE_MIN_CENTS: i64 = 100_000;
/// A fee: the receiving side is short by at most this share of the sending
/// side, and by at most `FEE_CAP_CENTS`.
pub const FEE_SHARE: f64 = 0.01;
pub const FEE_CAP_CENTS: i64 = 5_000;
/// Two currencies: the sides agree in the home currency within this share.
pub const RATE_TOLERANCE: f64 = 0.03;

fn move_days(cents: i64) -> i64 {
    if cents.abs() >= WIRE_MIN_CENTS {
        WIRE_DAYS
    } else {
        MOVE_DAYS
    }
}

/// How the two sides of an own move agree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveKind {
    /// The same amount in one currency.
    Exact,
    /// The receiving side is short by this many cents: a fee.
    Fee(i64),
    /// Two currencies, the amounts agree at the day's rate.
    Cross,
}

/// Why two rows could not be paired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// A row has two possible partners.
    Ambiguous,
    /// Two currencies and no rate for one of them.
    NoRate,
}

/// One side of an own move.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    pub account: i64,
    pub date: NaiveDate,
    /// The MoneyWiz row, when MoneyWiz holds one.
    pub pk: Option<i64>,
}

/// Two rows that are one move between the owner's accounts.
#[derive(Clone, Copy, Debug)]
pub struct OwnMove {
    pub out: Side,
    pub inn: Side,
    pub kind: MoveKind,
    /// One side is a MoneyWiz row no bank file backs.
    pub moneywiz_only: bool,
}

/// Rows that could be one move but were left unpaired.
#[derive(Clone, Copy, Debug)]
pub struct Candidate {
    pub a: Side,
    pub b: Side,
    pub why: Why,
}

#[derive(Default)]
pub struct Moves {
    /// Pairs the sync finishes itself (`edit --fixes` deletes the plain
    /// rows, the next sync adds one transfer): the same amount, one
    /// currency, both sides backed by a bank row.
    pub pairs: Vec<(Leg, Leg)>,
    /// The same pairs with their accounts and days, in the same order.
    pub auto: Vec<OwnMove>,
    /// Moves found that deleting and re-adding rows would break (a fee would
    /// vanish, two currencies cannot be re-added as one transfer, a side
    /// has no bank row): reported for a conversion by hand.
    pub manual: Vec<OwnMove>,
    /// Rows left unpaired, with the reason.
    pub candidates: Vec<Candidate>,
}

struct MoveSide {
    side: Side,
    leg: Option<Leg>,
    cents: i64,
    cur: String,
    like: bool,
    only: bool,
    /// The account the bank row says the money moved to or from.
    mark: String,
    /// The names this side's account goes by (export and MoneyWiz).
    names: Vec<String>,
}

/// Moves between two accounts of the owner that MoneyWiz holds, or would
/// get, as a plain expense plus a plain income. One side reads like a
/// transfer (`text::transfer_like`) and the sides are in two accounts:
///
/// - the same amount in one currency, at most 3 days apart (7 from 1,000.00);
/// - a fee: the receiving side short by at most 1 % and 50.00;
/// - two currencies: the amounts agree within 3 % at the day's rate (`rates`;
///   without one, the pair is only a candidate);
/// - a side that is a MoneyWiz row of an account with no export.
///
/// A row with two possible partners (an exact partner beats a fee or a
/// currency one) pairs with none: each possible pair is a candidate.
/// Stock plan accounts, gift accounts, holdings, corrections and
/// transfers MoneyWiz already holds never take part.
pub fn find_moves(
    store: &Store,
    bank: &[Txn],
    plan: &Plan,
    rates: Option<&crate::fx_rates::Rates>,
) -> Moves {
    let by_pk: HashMap<i64, &MwTxn> = store.txns.iter().map(|t| (t.pk, t)).collect();
    let plain = plain_mw_row;
    let cur_of = |mw: i64| {
        store
            .account(mw)
            .map(|a| a.currency.trim().to_uppercase())
            .unwrap_or_default()
    };
    // A side reads like a transfer by its text. A bank mark counts only when
    // it names the partner's own account (`names_partner`, in the pair loop).
    let names_of = |mw: i64, export: &str| -> Vec<String> {
        let mut v = vec![export.trim().to_lowercase()];
        if let Some(a) = store.account(mw) {
            v.push(a.name.trim().to_lowercase());
        }
        v.retain(|n| !n.is_empty());
        v
    };
    let like = |i: usize, pk: Option<i64>| {
        crate::text::transfer_like(&bank[i].text)
            || pk.is_some_and(|pk| crate::text::transfer_like(&by_pk[&pk].text))
    };
    let mut sides: Vec<MoveSide> = Vec::new();
    for ap in plan.accounts.iter().filter(|ap| !ap.stock_plan) {
        for &(pk, i) in &ap.pairs {
            let Some(t) = by_pk.get(&pk) else { continue };
            if plain(t)
                && t.cents == bank[i].cents
                && !plan.gift.contains_key(&i)
                && !plan.skip_repair.contains(&i)
            {
                sides.push(MoveSide {
                    side: Side {
                        account: ap.mw,
                        date: bank[i].date,
                        pk: Some(pk),
                    },
                    leg: Some(Leg::Plain(pk, i)),
                    cents: bank[i].cents,
                    cur: cur_of(ap.mw),
                    like: like(i, Some(pk)),
                    only: false,
                    mark: bank[i].transfer.clone(),
                    names: names_of(ap.mw, &ap.export_account),
                });
            }
        }
        for &i in ap.add.iter().filter(|&&i| {
            bank[i].cents != 0 && !plan.gift.contains_key(&i) && !plan.skip_repair.contains(&i)
        }) {
            sides.push(MoveSide {
                side: Side {
                    account: ap.mw,
                    date: bank[i].date,
                    pk: None,
                },
                leg: Some(Leg::Missing(i)),
                cents: bank[i].cents,
                cur: cur_of(ap.mw),
                like: like(i, None),
                only: false,
                mark: bank[i].transfer.clone(),
                names: names_of(ap.mw, &ap.export_account),
            });
        }
    }
    let in_plan: HashSet<i64> = plan.accounts.iter().map(|ap| ap.mw).collect();
    for t in store
        .txns
        .iter()
        .filter(|t| !in_plan.contains(&t.account) && plain(t))
    {
        sides.push(MoveSide {
            side: Side {
                account: t.account,
                date: t.date,
                pk: Some(t.pk),
            },
            leg: None,
            cents: t.cents,
            cur: cur_of(t.account),
            like: crate::text::transfer_like(&t.text),
            only: true,
            mark: String::new(),
            names: names_of(t.account, ""),
        });
    }
    let mut order: Vec<usize> = (0..sides.len()).collect();
    order.sort_by_key(|&i| sides[i].side.date);

    // Every possible pair: (gap, out, in, kind or reason).
    let mut edges: Vec<(i64, usize, usize, Result<MoveKind, Why>)> = Vec::new();
    for (a, &i) in order.iter().enumerate() {
        for &j in &order[a + 1..] {
            let gap = (sides[j].side.date - sides[i].side.date).num_days();
            if gap > WIRE_DAYS {
                break;
            }
            let (x, y) = if sides[i].cents < 0 { (i, j) } else { (j, i) };
            let (xs, ys) = (&sides[x], &sides[y]);
            if xs.side.account == ys.side.account || xs.cents >= 0 || ys.cents <= 0 {
                continue;
            }
            let (out, inn) = (-xs.cents, ys.cents);
            let names_partner = |a: &MoveSide, b: &MoveSide| {
                let m = a.mark.trim().to_lowercase();
                !m.is_empty() && b.names.contains(&m)
            };
            let evidence = xs.like || ys.like || names_partner(xs, ys) || names_partner(ys, xs);
            let kind = if xs.cur == ys.cur {
                if gap > move_days(out.max(inn)) || !evidence {
                    continue;
                }
                if out == inn {
                    Ok(MoveKind::Exact)
                } else if inn < out
                    && out - inn <= ((out as f64 * FEE_SHARE) as i64).min(FEE_CAP_CENTS)
                {
                    Ok(MoveKind::Fee(out - inn))
                } else {
                    continue;
                }
            } else {
                if xs.cur.is_empty()
                    || ys.cur.is_empty()
                    || gap > move_days(out.max(inn))
                    || !evidence
                {
                    continue;
                }
                let home = |s: &MoveSide| {
                    rates.and_then(|r| r.convert(s.cents.abs(), &s.cur, s.side.date))
                };
                match (home(xs), home(ys)) {
                    (Some((hx, _)), Some((hy, _))) if hx != 0 => {
                        if (hx - hy).abs() as f64 / hx as f64 <= RATE_TOLERANCE {
                            Ok(MoveKind::Cross)
                        } else {
                            continue;
                        }
                    }
                    _ if evidence && gap <= MOVE_DAYS => Err(Why::NoRate),
                    _ => continue,
                }
            };
            edges.push((gap, x, y, kind));
        }
    }
    let mut has_exact: HashSet<usize> = HashSet::new();
    for (_, x, y, k) in &edges {
        if matches!(k, Ok(MoveKind::Exact)) {
            has_exact.insert(*x);
            has_exact.insert(*y);
        }
    }
    edges.retain(|(_, x, y, k)| match k {
        Ok(MoveKind::Exact) | Err(_) => true,
        Ok(_) => !has_exact.contains(x) && !has_exact.contains(y),
    });
    let mut degree: HashMap<usize, usize> = HashMap::new();
    for (_, x, y, k) in &edges {
        if k.is_ok() {
            *degree.entry(*x).or_default() += 1;
            *degree.entry(*y).or_default() += 1;
        }
    }
    edges.sort_by_key(|(gap, x, y, _)| (*gap, sides[*x].side.date, *x, *y));
    let mut moves = Moves::default();
    for (_, x, y, k) in edges {
        let (xs, ys) = (&sides[x], &sides[y]);
        let (a, b) = (xs.side, ys.side);
        match k {
            Err(why) => moves.candidates.push(Candidate { a, b, why }),
            Ok(_) if degree[&x] != 1 || degree[&y] != 1 => moves.candidates.push(Candidate {
                a,
                b,
                why: Why::Ambiguous,
            }),
            Ok(kind) => {
                let found = OwnMove {
                    out: a,
                    inn: b,
                    kind,
                    moneywiz_only: xs.only || ys.only,
                };
                match (kind, xs.leg, ys.leg) {
                    // Two missing rows become one transfer link in `add_links`.
                    (MoveKind::Exact, Some(Leg::Missing(_)), Some(Leg::Missing(_))) => {}
                    (MoveKind::Exact, Some(lx), Some(ly)) => {
                        moves.pairs.push((lx, ly));
                        moves.auto.push(found);
                    }
                    _ => moves.manual.push(found),
                }
            }
        }
    }
    moves
}

/// Takes the accounts the sync gate holds out of `plan`, so `edit --fixes`
/// edits nothing there. Returns each held export account with its reason.
/// Only the held account leaves the plan: a pair with a plain row in it
/// becomes a MoneyWiz-only side (by hand), and no other pair changes.
pub fn drop_held(
    plan: &mut Plan,
    store: &Store,
    inbox: &Inbox,
    mode: &str,
) -> Vec<(String, String)> {
    let amounts = corrected_amounts(store);
    let mut held = Vec::new();
    plan.accounts.retain(|ap| {
        let reason = crate::moneywiz_ledger::hold_reason(store, inbox, ap, &amounts, mode);
        if let Some(r) = reason {
            held.push((ap.export_account.clone(), r));
            false
        } else {
            true
        }
    });
    held
}

/// Transfers between two linked accounts that MoneyWiz holds, or would get,
/// as a plain expense plus a plain income (`find_moves`, the pairs the sync
/// finishes itself). At least one side is a plain MoneyWiz row: two missing
/// rows already become one transfer link. `edit --fixes` deletes the plain
/// rows, and the next sync adds both sides as one transfer. Each pair is
/// (money out, money in).
pub fn split_transfers(store: &Store, bank: &[Txn], plan: &Plan) -> Vec<(Leg, Leg)> {
    find_moves(store, bank, plan, None).pairs
}

/// Before `edit --fixes` deletes the plain rows of a pair, checks that the
/// next sync adds that exact pair back as one transfer: with those rows gone
/// (a copy of the store without them), `add_links` must give one transfer
/// link for exactly the two bank rows. A pair it would not re-add (two
/// possible partners once the rows are missing, an account the plan lacks)
/// is left out (`Plan::skip_repair`) and nothing of it is deleted. Returns
/// how many pairs were skipped. A missed repair is fine; a wrong one is not.
pub fn drop_unsafe_pairs(
    plan: &mut Plan,
    store: &Store,
    inbox: &Inbox,
    cfg: Option<&MoneyWiz>,
) -> usize {
    let bank_row = |l: Leg| match l {
        Leg::Plain(_, i) | Leg::Missing(i) => i,
    };
    let mut skipped = 0;
    // Skipping a pair can change what its neighbours see: look again.
    for _ in 0..3 {
        let pairs = find_moves(store, &inbox.txns, plan, None).pairs;
        let gone: HashSet<i64> = pairs
            .iter()
            .flat_map(|&(a, b)| [a, b])
            .filter_map(|l| match l {
                Leg::Plain(pk, _) => Some(pk),
                Leg::Missing(_) => None,
            })
            .collect();
        if gone.is_empty() {
            break;
        }
        let mut after = store.clone();
        after.txns.retain(|t| !gone.contains(&t.pk));
        let readded: HashSet<(usize, usize)> = match plan_unchecked(&after, inbox, cfg) {
            Ok(p) => add_links(&after, inbox, &p)
                .into_iter()
                .filter(|l| l.kind == "transfer" && l.rows.len() == 2)
                .map(|l| (l.rows[0].min(l.rows[1]), l.rows[0].max(l.rows[1])))
                .collect(),
            Err(_) => HashSet::new(),
        };
        let bad: Vec<(usize, usize)> = pairs
            .iter()
            .map(|&(a, b)| (bank_row(a), bank_row(b)))
            .filter(|&(i, j)| !readded.contains(&(i.min(j), i.max(j))))
            .collect();
        if bad.is_empty() {
            break;
        }
        skipped += bad.len();
        for (i, j) in bad {
            plan.skip_repair.insert(i);
            plan.skip_repair.insert(j);
        }
    }
    skipped
}

/// What the gate checks need: the plan's accounts by name, the bank rows a
/// plan keeps, the held accounts and the excluded ones.
struct GateCx<'a> {
    store: &'a Store,
    bank: &'a [Txn],
    by_name: HashMap<String, &'a AccountPlan>,
    backed: HashSet<usize>,
    held: &'a [String],
    excluded: &'a dyn Fn(&str) -> bool,
}

fn low(s: &str) -> String {
    s.trim().to_lowercase()
}

impl<'a> GateCx<'a> {
    fn new(
        store: &'a Store,
        bank: &'a [Txn],
        full: &'a Plan,
        held: &'a [String],
        excluded: &'a dyn Fn(&str) -> bool,
    ) -> Self {
        // Export or MoneyWiz account name (lowercase) -> its plan account.
        let mut by_name: HashMap<String, &AccountPlan> = HashMap::new();
        for ap in full.accounts.iter().filter(|ap| !ap.stock_plan) {
            by_name.insert(low(&ap.export_account), ap);
            if let Some(a) = store.account(ap.mw) {
                by_name.entry(low(&a.name)).or_insert(ap);
            }
        }
        let backed: HashSet<usize> = full
            .accounts
            .iter()
            .flat_map(|ap| {
                ap.add
                    .iter()
                    .copied()
                    .chain(ap.pairs.iter().map(|p| p.1))
                    .chain(ap.fix.iter().map(|p| p.1))
            })
            .collect();
        GateCx {
            store,
            bank,
            by_name,
            backed,
            held,
            excluded,
        }
    }

    fn is_held(&self, name: &str) -> bool {
        self.held.iter().any(|h| low(h) == low(name))
    }

    /// The first gate (an index into `GATES`) that stops a repair of the
    /// marked bank row `i`, or None when no gate stops it.
    fn gate(&self, i: usize) -> Option<usize> {
        let (bank, store) = (self.bank, self.store);
        let t = &bank[i];
        let a = self.by_name.get(&low(&t.account)).copied()?;
        let b = self.by_name.get(&low(&t.transfer)).copied();
        if !self.backed.contains(&i) {
            return Some(0);
        }
        if b.is_none() && !(self.excluded)(t.transfer.trim()) {
            return Some(1);
        }
        let days = move_days(t.cents);
        let near = |j: usize| (bank[j].date - t.date).num_days().abs() <= days;
        let in_b = |j: usize| b.is_some_and(|b| low(&bank[j].account) == low(&b.export_account));
        let in_excluded = |j: usize| (self.excluded)(bank[j].account.trim());
        let pool: Vec<usize> = (0..bank.len())
            .filter(|&j| j != i && bank[j].cents == -t.cents)
            .collect();
        let hits: Vec<usize> = pool
            .iter()
            .copied()
            .filter(|&j| in_b(j) && near(j))
            .collect();
        if hits.len() > 1 {
            return Some(2);
        }
        if hits.is_empty() {
            if pool.iter().any(|&j| in_excluded(j) && near(j)) {
                return Some(5);
            }
            if pool.iter().any(|&j| in_b(j)) {
                return Some(4);
            }
            if b.is_none() {
                // The mark names an excluded account, and no equal row is near it.
                return Some(5);
            }
            return Some(3);
        }
        let written = store.txns.iter().any(|m| {
            m.entity.starts_with("Transfer")
                && m.cents.abs() == t.cents.abs()
                && (m.date - t.date).num_days().abs() <= MOVE_DAYS
                && (m.account == a.mw || b.is_some_and(|b| m.account == b.mw))
        });
        if written {
            return Some(6);
        }
        if self.is_held(&a.export_account) || b.is_some_and(|b| self.is_held(&b.export_account)) {
            return Some(7);
        }
        None
    }
}

/// Names of the gates a marked bank row can stop at, in order.
const GATES: [&str; 8] = [
    "not bank-backed",
    "no transfer evidence",
    "more than one partner",
    "amount differs",
    "date too far apart",
    "other half in an excluded account",
    "already written once",
    "account on hold",
];

/// One line per leftover pair that `edit --fixes` did not repair: the pair,
/// its months and how many rows stopped at each gate (`GATES`, in order).
/// Only bank rows that carry a transfer mark take part. Counts, months and
/// account names only: never an amount, a payee or a row's text.
///
/// `full` is the plan before `drop_held`, `held` the export accounts the
/// sync gate holds, `excluded` tells whether an export account is left out
/// of the plan on purpose.
pub fn pair_gates(
    store: &Store,
    bank: &[Txn],
    full: &Plan,
    held: &[String],
    excluded: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let cx = GateCx::new(store, bank, full, held, excluded);
    // pair -> (months, rows per gate, rows).
    let mut lines: BTreeMap<String, (BTreeSet<String>, [usize; 8], usize)> = BTreeMap::new();
    for (i, t) in bank.iter().enumerate() {
        if t.transfer.trim().is_empty() || t.cents == 0 {
            continue;
        }
        let Some(g) = cx.gate(i) else { continue };
        let (x, y) = (t.account.trim().to_string(), t.transfer.trim().to_string());
        let key = if x <= y {
            format!("{x} / {y}")
        } else {
            format!("{y} / {x}")
        };
        let e = lines.entry(key).or_default();
        e.0.insert(t.date.format("%Y-%m").to_string());
        e.1[g] += 1;
        e.2 += 1;
    }
    lines
        .into_iter()
        .map(|(pair, (months, counts, rows))| {
            let stops: Vec<String> = GATES
                .iter()
                .zip(counts)
                .map(|(n, c)| format!("{n} {c}"))
                .collect();
            format!(
                "No repair for {pair} ({}), {rows} row{}: {}",
                months.into_iter().collect::<Vec<_>>().join(", "),
                if rows == 1 { "" } else { "s" },
                stops.join(", ")
            )
        })
        .collect()
}

/// The buckets of `leftover_report`, in order. The first seven are rows with
/// a MoneyWiz transfer or no MoneyWiz row at all; then the eight `GATES` for
/// a row MoneyWiz holds as a plain row; the last is a row no gate stops.
const BUCKETS: [&str; 26] = [
    "not in MoneyWiz yet",
    "linked, partner untracked or excluded",
    "linked to another account than the mark",
    "linked, other half has another amount",
    "linked, other half has another date",
    "linked, other half present but not settled",
    "linked, other half not in the bank rows",
    "not bank-backed",
    "no transfer evidence",
    "more than one partner",
    "amount differs",
    "date too far apart",
    "other half in an excluded account",
    "already written once",
    "account on hold",
    "no gate stops it",
    "MoneyWiz holds both legs, the partner bank row is equal but plain",
    "MoneyWiz holds both legs, partner bank rows near the date but none equal",
    "MoneyWiz holds both legs, the partner bank row has another date",
    "MoneyWiz holds both legs, no partner bank row",
    "MoneyWiz leg with an empty link",
    "MoneyWiz row, partner account has no export",
    "bank row not found in the plan's rows",
    "MoneyWiz leg whose link points to a row that no longer exists",
    "MoneyWiz leg whose link points to a row the reader skips",
    "MoneyWiz leg, link not readable",
];

/// `BUCKETS` in plain words, for the owner's page. Same order.
const PLAIN: [&str; 26] = [
    "MoneyWiz has no row for this yet.",
    "MoneyWiz links it to an account the check does not follow.",
    "MoneyWiz links it to another account than the bank file marks.",
    "MoneyWiz links it to a row with another amount.",
    "MoneyWiz links it to a row on another date.",
    "MoneyWiz links it to a matching row, but the check could not settle the two.",
    "MoneyWiz links it to a row that the bank files do not hold.",
    "MoneyWiz holds it, but no bank file backs it.",
    "MoneyWiz holds it as a plain row, with no sign of a transfer.",
    "More than one row could be the other half.",
    "The other half has another amount.",
    "The other half is too many days away.",
    "The other half is in an account that is left out of the counts.",
    "A repair for it was already written once.",
    "Its account is on hold.",
    "MoneyWiz holds it as a plain row. Nothing blocks a repair.",
    "MoneyWiz holds both halves. The other bank row is equal but plain.",
    "MoneyWiz holds both halves. Bank rows near that date have other amounts.",
    "MoneyWiz holds both halves. The other bank row is on another date.",
    "MoneyWiz holds both halves. The other bank has no row for it.",
    "MoneyWiz holds one half, and its link is empty.",
    "MoneyWiz holds it, but the other account has no bank file.",
    "The row is not in the bank files the plan reads.",
    "MoneyWiz links it to a row that no longer exists.",
    "MoneyWiz links it to a row that the reader skips.",
    "MoneyWiz holds one half, and its link cannot be read.",
];

/// A pair the sync reads as a transfer: days either side to look for a half.
const LEFT_DAYS: i64 = 45;

/// What a MoneyWiz transfer row's link to its other leg points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkState {
    /// The link field is empty.
    Empty,
    /// It points to a row that is not in the database.
    Missing,
    /// It points to a row the reader leaves out (no account, amount or date).
    Skipped,
    /// It points to this row of the store.
    To(i64),
}

/// Each transfer row's link to its other leg, by row pk (MoneyWiz keeps
/// `recipientTransaction` on a withdraw leg and `senderTransaction` on a
/// deposit leg). Read-only, on a copy. Empty when the database has no link
/// column this reader knows.
pub fn transfer_links(db: &Path, store: &Store) -> Result<HashMap<i64, LinkState>, String> {
    let snapshot = snapshot(db)?;
    Connection::open_with_flags(&snapshot.copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open the MoneyWiz database: {e}"))
        .and_then(|conn| links_of(&conn, store))
}

fn links_of(conn: &Connection, store: &Store) -> Result<HashMap<i64, LinkState>, String> {
    let schema = schema_of(conn)?;
    let mut out = HashMap::new();
    let read: HashSet<i64> = store.txns.iter().map(|t| t.pk).collect();
    for (entity, prefer, prefix) in [
        (
            "TransferWithdrawTransaction",
            ["ZRECIPIENTTRANSACTION", "ZRECIPIENTTRANSACTION1"],
            "ZRECIPIENTTRANSACTION",
        ),
        (
            "TransferDepositTransaction",
            ["ZSENDERTRANSACTION", "ZSENDERTRANSACTION1"],
            "ZSENDERTRANSACTION",
        ),
    ] {
        let ids = schema.ids(|n| n == entity);
        // The column may hold no value at all (every link empty): it only
        // has to exist.
        let Some(col) = prefer
            .iter()
            .find(|c| schema.columns.iter().any(|k| k == *c))
            .map(|c| c.to_string())
            .or_else(|| {
                schema
                    .columns
                    .iter()
                    .find(|c| {
                        c.strip_prefix(prefix)
                            .is_some_and(|r| r.chars().all(|d| d.is_ascii_digit()))
                    })
                    .cloned()
            })
        else {
            continue;
        };
        let sql = format!(
            "SELECT Z_PK, {col}, (SELECT COUNT(*) FROM ZSYNCOBJECT o WHERE o.Z_PK = t.{col}) FROM ZSYNCOBJECT t WHERE Z_ENT IN ({})",
            join_ids(&ids)
        );
        let mut stmt = conn.prepare(&sql).map_err(sql_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(sql_err)?;
        for row in rows {
            let (pk, link, exists) = row.map_err(sql_err)?;
            let state = match link {
                None | Some(0) => LinkState::Empty,
                Some(q) if read.contains(&q) => LinkState::To(q),
                Some(_) if exists > 0 => LinkState::Skipped,
                Some(_) => LinkState::Missing,
            };
            out.insert(pk, state);
        }
    }
    Ok(out)
}

/// A plain expense or income row `find_moves` may pair: not a correction, a
/// split or an investment row, and with an id to edit it by.
pub(crate) fn plain_mw_row(t: &MwTxn) -> bool {
    matches!(
        t.entity.as_str(),
        "WithdrawTransaction" | "DepositTransaction"
    ) && !t.gid.is_empty()
        && !t.is_correction()
        && !crate::moneywiz_history::outside_investment(t)
        && !t.split
        && t.holding.is_none()
        && t.cents != 0
}

/// Where a left-over row of the inbox sits in MoneyWiz: the join between
/// the inbox rows, the bank files, the plan and the MoneyWiz store.
struct RowMap<'a> {
    /// Bank row -> its MoneyWiz row, from the plan's pairs and fixes.
    mw_of: HashMap<usize, i64>,
    by_pk: HashMap<i64, &'a MwTxn>,
    /// The identity of a row the import made from the MoneyWiz database.
    from_mw: HashMap<u64, i64>,
    /// A bank-file row of `dir` -> the same row of `exports`.
    export_row: Vec<Option<usize>>,
}

impl<'a> RowMap<'a> {
    fn new(store: &'a Store, dir: &[Txn], exports: &[Txn], full: &Plan) -> Self {
        let mut mw_of: HashMap<usize, i64> = HashMap::new();
        for ap in &full.accounts {
            for &(pk, i) in ap.pairs.iter().chain(ap.fix.iter()) {
                mw_of.insert(i, pk);
            }
        }
        let by_pk: HashMap<i64, &MwTxn> = store.txns.iter().map(|t| (t.pk, t)).collect();
        // The identity of a row the import made from the MoneyWiz database.
        let from_mw: HashMap<u64, i64> = store
            .txns
            .iter()
            .map(|t| (mw_fingerprint(t.pk), t.pk))
            .collect();
        // A bank-file row of `dir` -> the same row of `exports`: by fingerprint,
        // the nth repeat of a fingerprint to the nth repeat.
        let mut in_exports: HashMap<u64, Vec<usize>> = HashMap::new();
        for (j, t) in exports.iter().enumerate() {
            in_exports.entry(t.fingerprint).or_default().push(j);
        }
        let mut seen: HashMap<u64, usize> = HashMap::new();
        let export_row: Vec<Option<usize>> = dir
            .iter()
            .map(|t| {
                let n = seen.entry(t.fingerprint).or_default();
                let j = in_exports
                    .get(&t.fingerprint)
                    .and_then(|v| v.get(*n))
                    .copied();
                *n += 1;
                j
            })
            .collect();
        RowMap {
            mw_of,
            by_pk,
            from_mw,
            export_row,
        }
    }

    /// The row's MoneyWiz row, its bucket (see `BUCKETS`) and whether the row
    /// came from the MoneyWiz database (not from a bank file).
    fn row(
        &self,
        cx: &GateCx,
        dir: &[Txn],
        links: &HashMap<i64, LinkState>,
        i: usize,
    ) -> (Option<&'a MwTxn>, usize, bool) {
        if let Some(m) = self
            .from_mw
            .get(&dir[i].fingerprint)
            .and_then(|pk| self.by_pk.get(pk))
            .copied()
        {
            (Some(m), cx.mw_row_bucket(m, links), true)
        } else if let Some(j) = self.export_row[i] {
            let mw = self
                .mw_of
                .get(&j)
                .and_then(|pk| self.by_pk.get(pk))
                .copied();
            let bucket = match mw {
                None => 0,
                Some(m) if m.other_account.is_some() => cx.linked_bucket(j, m),
                Some(_) => cx.gate(j).map_or(15, |g| 7 + g),
            };
            (mw, bucket, false)
        } else {
            (None, 22, false)
        }
    }
}

/// Read-only: one line per own-account pair the statistics check leaves
/// open. `left` holds the rows it counts, per pair, as indexes into `dir`:
/// the inbox `import` reads (bank files plus the MoneyWiz database).
/// `exports` is the bank files alone, the rows `full` (the plan) indexes.
/// A row from the MoneyWiz database is joined to the store by the identity
/// the import gave it; a bank-file row is joined to the plan through its
/// bank row. Every row lands in exactly one of `BUCKETS`, so the rows of a
/// line add up to the row count of the check. The line also counts the
/// MoneyWiz entity types of the rows. Counts, months, entity and account
/// names only. It decides nothing about the cause and writes nothing.
pub fn leftover_report(
    store: &Store,
    dir: &[Txn],
    exports: &[Txn],
    full: &Plan,
    left: &[((String, String), Vec<usize>)],
    links: &HashMap<i64, LinkState>,
    held: &[String],
    excluded: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let cx = GateCx::new(store, exports, full, held, excluded);
    let map = RowMap::new(store, dir, exports, full);
    let mut out = Vec::new();
    for ((x, y), rows) in left {
        if rows.is_empty() {
            continue;
        }
        let mut counts = [0usize; 26];
        let mut entities: BTreeMap<String, usize> = BTreeMap::new();
        let mut months: BTreeSet<String> = BTreeSet::new();
        // One-sided MoneyWiz legs of this pair, for the join proposals.
        let mut one_sided: Vec<&MwTxn> = Vec::new();
        // Legs whose other leg MoneyWiz holds, with that other leg.
        let mut both: Vec<(&MwTxn, &MwTxn)> = Vec::new();
        for &i in rows {
            months.insert(dir[i].date.format("%Y-%m").to_string());
            let (mw, bucket, from_db) = map.row(&cx, dir, links, i);
            if from_db && let Some(m) = mw {
                if matches!(bucket, 20 | 23..=25) {
                    one_sided.push(m);
                }
                if let Some(LinkState::To(q)) = links.get(&m.pk)
                    && let Some(q) = map.by_pk.get(q)
                    && matches!(bucket, 16..=19)
                {
                    both.push((m, q));
                }
            }
            let entity = mw.map_or("none".to_string(), |m| {
                m.entity.trim_end_matches("Transaction").to_string()
            });
            *entities.entry(entity).or_default() += 1;
            counts[bucket] += 1;
        }
        let n = rows.len();
        let ents: Vec<String> = entities.iter().map(|(k, v)| format!("{k} {v}")).collect();
        // Only the buckets above 0, each as "name count", with ";" between.
        let stops: Vec<String> = BUCKETS
            .iter()
            .zip(counts)
            .filter(|(_, c)| *c > 0)
            .map(|(b, c)| format!("{b} {c}"))
            .collect();
        out.push(format!(
            "Left over {x} / {y} ({}), {n} row{}; MoneyWiz rows {}; {}",
            months.into_iter().collect::<Vec<_>>().join(", "),
            if n == 1 { "" } else { "s" },
            ents.join(", "),
            stops.join("; ")
        ));
        if !both.is_empty() {
            out.push(cx.both_legs_detail(x, y, &both, full));
        }
        if let Some(line) = cx.relink_proposals(x, y, &both, links) {
            out.push(line);
        }
        if let Some(line) = cx.join_proposals(x, y, &one_sided, full, links) {
            out.push(line);
        }
    }
    out
}

/// The other leg a MoneyWiz transfer row links to. Private text: only the
/// owner's web page may show it.
pub struct LinkedRow {
    pub account: String,
    /// None when the link points at no readable row.
    pub date: Option<NaiveDate>,
    pub cents: Option<i64>,
    pub currency: String,
    pub text: String,
}

/// Where one left-over row stands in MoneyWiz: one of `BUCKETS`, and the row
/// its MoneyWiz transfer links to, if any.
pub struct RowTrace {
    /// Only the owner's transfer view can display the matched issuer wording.
    pub bank_description: Result<(NaiveDate, String), &'static str>,
    /// Separate evidence only. It never populates a match or a link offer.
    pub possible_bank_entry: Option<(NaiveDate, String)>,
    pub bucket: &'static str,
    /// The bucket in plain words.
    pub plain: &'static str,
    pub linked: Option<LinkedRow>,
    /// The one link `moneywiz edit` can make for this row: it and the only
    /// equal and opposite plain row in the pair's other account. None when
    /// the row is not plain or there is no candidate or more than one.
    pub join: Option<JoinOffer>,
    /// How many equal and opposite plain rows the other account holds within
    /// the link window (0, 1, or more).
    pub candidates: usize,
}

/// A link the owner's page may offer for a left-over row. Row text and
/// amounts: for the owner's web page only.
#[derive(Clone, Debug)]
pub struct JoinOffer {
    /// This row's exact id and its category (a transfer has none, so the link drops it).
    pub gid: String,
    pub category: String,
    /// This row's MoneyWiz account, day, amount and text: how `[[row]]` names it.
    pub account: String,
    pub day: String,
    pub cents: i64,
    pub text: String,
    /// The other account and its row, named by its exact id.
    pub with: String,
    pub other_gid: String,
    pub other_day: String,
    pub other_cents: i64,
    pub other_text: String,
    /// The category the other row holds; a transfer has none, so the link drops it.
    pub other_category: String,
}

/// Show a description only for a sync pair with a unique signed amount in
/// this account and date window. An amount correction cannot prove a label.
fn bank_description(
    store: &Store,
    bank: &[Txn],
    plan: &Plan,
    m: &MwTxn,
    possible: &mut Option<(NaiveDate, String)>,
) -> Result<(NaiveDate, String), &'static str> {
    let account = store.account(m.account).ok_or("Missing account.")?;
    let mut accounts = plan.accounts.iter().filter(|ap| ap.mw == m.account);
    let ap = accounts.next().ok_or("This account has no linked bank export.")?;
    if accounts.next().is_some() || plan.accounts.iter().any(|other| {
        other.mw != m.account && other.export_account.eq_ignore_ascii_case(&ap.export_account)
    }) {
        return Err("This account mapping is ambiguous.");
    }
    let mut pairs = ap.pairs.iter().filter(|(pk, _)| *pk == m.pk);
    let Some(&(_, index)) = pairs.next() else {
        // A reversed ledger entry can still have the transfer label. Look
        // for bank evidence independently without assuming it belongs here.
        let offset: i128 = store.txns.iter()
            .filter(|t| t.account == m.account && t.fixes() == Some(m.pk))
            .map(|t| i128::from(t.cents))
            .sum();
        let cancelled = offset != 0 && offset + i128::from(m.cents) == 0;
        let in_range = ap.from.is_some_and(|d| d <= m.date)
            && ap.to.is_some_and(|d| d >= m.date);
        let mut nearby = bank.iter().filter(|b| {
            b.account.eq_ignore_ascii_case(&ap.export_account)
                && (b.date - m.date).num_days().abs() <= MOVE_DAYS
                && b.cents == m.cents
                && (b.currency.is_empty() || b.currency.eq_ignore_ascii_case(&account.currency))
        });
        let first = nearby.next();
        let count = match (first, nearby.next()) {
            (None, _) => 0,
            (Some(b), None) => {
                if !cancelled && in_range && !b.text.trim().is_empty() {
                    *possible = Some((b.date, b.text.clone()));
                }
                1
            }
            _ => 2,
        };
        return Err(match (cancelled, in_range, count) {
            (true, true, 0) => "A correction cancels this entry. No equal bank amount within three days.",
            (true, _, _) => "A correction cancels this entry. It cannot prove a separate payment.",
            (_, false, _) => "This date falls outside the export range.",
            (_, _, 0) => "No equal bank amount within three days.",
            (_, _, 1) => "One bank entry has this amount nearby but the sync did not link it here.",
            _ => "Several bank entries have the same amount near this date.",
        });
    };
    let b = bank.get(index).ok_or("Bank entry unavailable.")?;
    if pairs.next().is_some()
        || !b.account.eq_ignore_ascii_case(&ap.export_account)
        || plan.accounts.iter().any(|other| {
            (other.mw != m.account && other.export_account.eq_ignore_ascii_case(&b.account))
                || other.pairs.iter().any(|&(pk, j)| j == index && pk != m.pk)
                || other.conflicts.iter().any(|c| c.rows.contains(&index))
        })
        || (!b.currency.is_empty() && !b.currency.eq_ignore_ascii_case(&account.currency))
    {
        return Err("The account or currency could not be matched uniquely.");
    }
    if b.text.trim().is_empty() {
        return Err("The bank gave no description.");
    }
    if b.cents != m.cents {
        return Err("The amounts differ.");
    }
    if (b.date - m.date).num_days().abs() > MOVE_DAYS {
        return Err("The posting dates are more than three days apart.");
    }
    let other_bank = bank.iter().enumerate().any(|(j, t)| {
        j != index
            && t.account.eq_ignore_ascii_case(&b.account)
            && t.cents == m.cents
            && (t.date - m.date).num_days().abs() <= MOVE_DAYS
    });
    let other_entry = store.txns.iter().any(|t| {
        t.pk != m.pk
            && t.account == m.account
            && t.cents == b.cents
            && (t.date - b.date).num_days().abs() <= MOVE_DAYS
    });
    if other_bank {
        return Err("Several bank entries have the same amount near this date.");
    }
    if other_entry {
        return Err("Several MoneyWiz entries have the same amount near this date.");
    }
    Ok((b.date, b.text.clone()))
}

/// The trace of each left-over row (`left`, as for `leftover_report`), by its
/// index in `dir`. Read-only. Holds row text: for the owner's web page only.
#[allow(clippy::too_many_arguments)]
pub fn trace_left_rows(
    store: &Store,
    dir: &[Txn],
    exports: &[Txn],
    full: &Plan,
    left: &[((String, String), Vec<usize>)],
    links: &HashMap<i64, LinkState>,
    gifts: &HashSet<i64>,
    held: &[String],
    excluded: &dyn Fn(&str) -> bool,
) -> HashMap<usize, RowTrace> {
    let cx = GateCx::new(store, exports, full, held, excluded);
    let map = RowMap::new(store, dir, exports, full);
    let mut out = HashMap::new();
    for ((x, y), rows) in left {
        for &i in rows {
            let (mw, bucket, _) = map.row(&cx, dir, links, i);
            let mut possible_bank_entry = None;
            let bank_description = mw.ok_or("No matching MoneyWiz entry.")
                .and_then(|m| bank_description(store, exports, full, m, &mut possible_bank_entry));
            if let Some(LinkState::To(pk)) = mw.and_then(|m| links.get(&m.pk))
                && gifts.contains(pk)
            {
                out.insert(i, RowTrace {
                    bank_description,
                    possible_bank_entry,
                    bucket: BUCKETS[bucket],
                    plain: "MoneyWiz still links this withdrawal to a deposit. Cashcast counts the deposit separately as a gift for investing. The withdrawal is unmatched.",
                    linked: None,
                    join: None,
                    candidates: 0,
                });
                continue;
            }
            let other_name = if low(&dir[i].account) == low(x) { y } else { x };
            let (candidates, join) = join_offer(store, full, mw, other_name);
        let linked = mw.and_then(|m| {
            let name = |pk: i64| store.account(pk).map(|a| a.name.clone());
            match links.get(&m.pk) {
                Some(LinkState::To(q)) => map.by_pk.get(q).map(|q| LinkedRow {
                    account: name(q.account).unwrap_or_default(),
                    date: Some(q.date),
                    cents: Some(q.cents),
                    currency: store
                        .account(q.account)
                        .map(|a| a.currency.clone())
                        .unwrap_or_default(),
                    text: q.text.clone(),
                }),
                _ => m.other_account.and_then(name).map(|account| LinkedRow {
                    account,
                    date: None,
                    cents: None,
                    currency: String::new(),
                    text: String::new(),
                }),
            }
        });
        out.insert(
            i,
            RowTrace {
                bank_description,
                possible_bank_entry,
                bucket: BUCKETS[bucket],
                plain: PLAIN[bucket],
                linked,
                join,
                candidates,
            },
        );
        }
    }
    out
}

/// The equal and opposite plain rows of the pair's other account within the
/// link window, and the offer when there is exactly one.
fn join_offer(
    store: &Store,
    full: &Plan,
    mw: Option<&MwTxn>,
    other_name: &str,
) -> (usize, Option<JoinOffer>) {
    let plain = |t: &MwTxn| {
        matches!(t.entity.as_str(), "DepositTransaction" | "WithdrawTransaction")
            && !t.split
            && !t.gid.is_empty()
    };
    let other_pk = full
        .accounts
        .iter()
        .find(|ap| low(&ap.export_account) == low(other_name))
        .map(|ap| ap.mw);
    let (Some(m), Some(other)) = (mw, other_pk) else {
        return (0, None);
    };
    let same_currency =
        store.account(m.account).map(|a| &a.currency) == store.account(other).map(|a| &a.currency);
    if !plain(m) || !same_currency {
        return (0, None);
    }
    let found: Vec<&MwTxn> = store
        .txns
        .iter()
        .filter(|o| {
            o.account == other
                && plain(o)
                && o.cents == -m.cents
                && (o.date - m.date).num_days().abs() <= crate::moneywiz_edit::LINK_DAYS
        })
        .collect();
    let name = |pk: i64| store.account(pk).map(|a| a.name.clone()).unwrap_or_default();
    let offer = match found.as_slice() {
        [o] => Some(JoinOffer {
            gid: m.gid.clone(),
            category: m.category.join("/"),
            account: name(m.account),
            day: m.date.to_string(),
            cents: m.cents,
            text: m.text.clone(),
            with: name(other),
            other_gid: o.gid.clone(),
            other_day: o.date.to_string(),
            other_cents: o.cents,
            other_text: o.text.clone(),
            other_category: o.category.join("/"),
        }),
        _ => None,
    };
    (found.len(), offer)
}

impl GateCx<'_> {
    /// The bucket of a left-over row that came from the MoneyWiz database:
    /// a transfer row of an account no bank file follows. Why the check
    /// still counts it: the state of its link to the other leg, or where
    /// its other half is.
    fn mw_row_bucket(&self, m: &MwTxn, links: &HashMap<i64, LinkState>) -> usize {
        let Some(other) = m.other_account else {
            return 25;
        };
        let Some(b) = self.by_name.values().find(|ap| ap.mw == other) else {
            return 21;
        };
        match links.get(&m.pk) {
            Some(LinkState::Empty) => 20,
            Some(LinkState::Missing) => 23,
            Some(LinkState::Skipped) => 24,
            Some(LinkState::To(_)) => self.both_legs_bucket(m, b),
            None => {
                // No link column to read: look for a leg that matches.
                let leg = self.store.txns.iter().any(|p| {
                    p.entity.starts_with("Transfer")
                        && p.account == other
                        && p.other_account == Some(m.account)
                        && p.cents == -m.cents
                        && (p.date - m.date).num_days().abs() <= MOVE_DAYS
                });
                if leg { self.both_legs_bucket(m, b) } else { 25 }
            }
        }
    }

    /// MoneyWiz holds both legs: where the partner account's bank row is.
    fn both_legs_bucket(&self, m: &MwTxn, b: &AccountPlan) -> usize {
        let rows_b: Vec<usize> = (0..self.bank.len())
            .filter(|&j| low(&self.bank[j].account) == low(&b.export_account))
            .collect();
        let within = |j: usize, d: i64| (self.bank[j].date - m.date).num_days().abs() <= d;
        if rows_b
            .iter()
            .any(|&j| self.bank[j].cents == -m.cents && within(j, 7))
        {
            16
        } else if rows_b.iter().any(|&j| within(j, 7)) {
            17
        } else if rows_b
            .iter()
            .any(|&j| self.bank[j].cents == -m.cents && within(j, LEFT_DAYS))
        {
            18
        } else {
            19
        }
    }

    /// Dry run only: for each one-sided leg, what would settle it, or why
    /// that is not certain. Joined with the equal plain row in the partner
    /// account when that row is the only candidate, a bank row backs it, and
    /// the join drops nothing the owner typed; the partner half added when
    /// the partner's bank row is the only one and MoneyWiz lacks it; two
    /// equal and opposite empty-link legs joined to each other; otherwise
    /// not certain, with one reason and the months. A plain row with a
    /// category is its own group: a transfer has no category, so the join
    /// drops it, so the group is held (never joined by default). Each proposal names its writer op and whether it exists today. A
    /// join keeps both accounts at the bank's balance: the rows are equal
    /// and opposite. Counts, months, day gaps and a category name only.
    fn join_proposals(
        &self,
        x: &str,
        y: &str,
        legs: &[&MwTxn],
        full: &Plan,
        links: &HashMap<i64, LinkState>,
    ) -> Option<String> {
        if legs.is_empty() {
            return None;
        }
        let in_partner = |m: &MwTxn| -> Vec<&MwTxn> {
            let Some(other) = m.other_account else {
                return Vec::new();
            };
            self.store
                .txns
                .iter()
                .filter(|p| plain_mw_row(p) && p.account == other && p.cents == -m.cents)
                .collect()
        };
        let candidates = |m: &MwTxn| -> Vec<&MwTxn> {
            in_partner(m)
                .into_iter()
                .filter(|p| (p.date - m.date).num_days().abs() <= move_days(m.cents))
                .collect()
        };
        // An equal and opposite transfer leg of the partner account that
        // names this leg's account.
        let equal_legs = |m: &MwTxn| -> Vec<&MwTxn> {
            let Some(other) = m.other_account else {
                return Vec::new();
            };
            self.store
                .txns
                .iter()
                .filter(|p| {
                    p.entity.starts_with("Transfer")
                        && p.pk != m.pk
                        && p.account == other
                        && p.other_account == Some(m.account)
                        && p.cents == -m.cents
                        && (p.date - m.date).num_days().abs() <= move_days(m.cents)
                })
                .collect()
        };
        // A plain row two legs both want is not certain for either.
        let mut wanted: HashMap<i64, usize> = HashMap::new();
        for m in legs {
            for p in candidates(m) {
                *wanted.entry(p.pk).or_default() += 1;
            }
        }
        enum Verdict {
            Join(bool),
            Category(String),
            LegLeg,
            Add,
            Unsure(String),
        }
        let (mut join, mut add, mut legleg) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let (mut nj, mut na, mut nl, mut memo_kept) = (0, 0, 0, 0);
        let mut unsure: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();
        // Category groups: name -> (rows, months).
        let mut cats: BTreeMap<String, (usize, BTreeSet<String>)> = BTreeMap::new();
        for m in legs {
            let month = m.date.format("%Y-%m").to_string();
            let cands = candidates(m);
            let ap_b = m
                .other_account
                .and_then(|o| full.accounts.iter().find(|ap| ap.mw == o));
            let backed = |pk: i64| ap_b.is_some_and(|ap| ap.pairs.iter().any(|p| p.0 == pk));
            let verdict: Verdict = match cands.as_slice() {
                [p] if wanted[&p.pk] == 1 && backed(p.pk) => {
                    // What a join would drop: the leg's memo, any category, any tag.
                    let name = p.category.join(" > ");
                    if !p.category.is_empty() && p.cents > 0 && m.category.is_empty() {
                        let ok = m.memo.is_empty() || m.memo == p.memo;
                        if ok {
                            Verdict::Category(name)
                        } else {
                            Verdict::Unsure("the leg has a memo the join would drop".into())
                        }
                    } else if p.cents < 0 {
                        Verdict::Unsure("the join needs the plain row to be a deposit".into())
                    } else if !p.category.is_empty() {
                        Verdict::Unsure("the leg has a category the join would drop".into())
                    } else if !m.category.is_empty() {
                        Verdict::Unsure("the leg has a category the join would drop".into())
                    } else if !m.memo.is_empty() && m.memo != p.memo {
                        Verdict::Unsure("the leg has a memo the join would drop".into())
                    } else {
                        Verdict::Join(!p.memo.is_empty() && m.memo.is_empty())
                    }
                }
                [p] if wanted[&p.pk] == 1 => {
                    Verdict::Unsure("an equal row exists but is not bank-backed".into())
                }
                [] => {
                    let legs_eq = equal_legs(m);
                    let near = in_partner(m)
                        .iter()
                        .map(|p| (p.date - m.date).num_days().abs())
                        .min();
                    let rows: Vec<usize> = ap_b
                        .map(|ap| {
                            (0..self.bank.len())
                                .filter(|&j| {
                                    low(&self.bank[j].account) == low(&ap.export_account)
                                        && self.bank[j].cents == -m.cents
                                        && (self.bank[j].date - m.date).num_days().abs()
                                            <= move_days(m.cents)
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let covers = ap_b.is_some_and(|ap| self.covers(&ap.export_account, m.date));
                    let empty = |p: &MwTxn| matches!(links.get(&p.pk), Some(LinkState::Empty));
                    if let [l] = legs_eq.as_slice() {
                        if empty(l) && empty(m) {
                            Verdict::LegLeg
                        } else {
                            Verdict::Unsure(
                                "the equal row is a transfer leg linked to another row".into(),
                            )
                        }
                    } else if legs_eq.len() > 1 {
                        Verdict::Unsure("two or more candidates".into())
                    } else if let Some(g) = near {
                        // An equal plain row sits further off: adding the
                        // half could duplicate it.
                        Verdict::Unsure(format!(
                            "an equal row is outside the day window ({g} days at the nearest)"
                        ))
                    } else {
                        match (rows.as_slice(), ap_b) {
                            ([j], Some(ap)) if ap.add.contains(j) => Verdict::Add,
                            ([_], _) => Verdict::Unsure(
                                "the equal bank row is already matched to another MoneyWiz row"
                                    .into(),
                            ),
                            ([_, ..], _) => Verdict::Unsure("two or more candidates".into()),
                            ([], _) if !covers => Verdict::Unsure(
                                "the partner bank export does not cover the date".into(),
                            ),
                            ([], _) => {
                                // The export covers the date and holds no
                                // equal row (an equal one would be above).
                                Verdict::Unsure(
                                    "no equal plain row in the partner account, export covers the date, holds no equal bank row"
                                        .into(),
                                )
                            }
                        }
                    }
                }
                _ => Verdict::Unsure("two or more candidates".into()),
            };
            match verdict {
                Verdict::Join(kept) => {
                    nj += 1;
                    memo_kept += usize::from(kept);
                    join.insert(month);
                }
                Verdict::Category(name) => {
                    let e = cats.entry(name).or_insert((0, BTreeSet::new()));
                    e.0 += 1;
                    e.1.insert(month);
                }
                Verdict::LegLeg => {
                    nl += 1;
                    legleg.insert(month);
                }
                Verdict::Add => {
                    na += 1;
                    add.insert(month);
                }
                Verdict::Unsure(reason) => {
                    let e = unsure.entry(reason).or_default();
                    e.0 += 1;
                    e.1.insert(month);
                }
            }
        }
        let list = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(", ");
        let row = |n: usize| format!("{n} row{}", if n == 1 { "" } else { "s" });
        let mut parts = Vec::new();
        if nj > 0 {
            let mut p = format!(
                "{} would join an equal plain row ({}); writer ops exist today: delete the leg, then turn the plain deposit into a transfer from the leg's account",
                row(nj),
                list(&join)
            );
            if memo_kept > 0 {
                p.push_str(&format!("; the plain row's memo kept {memo_kept}"));
            }
            p.push_str("; tags are not read");
            parts.push(p);
        }
        for (name, (n, months)) in &cats {
            parts.push(format!(
                "{} held: join drops category {name} ({}); writer ops exist today and drop the category",
                row(*n),
                list(months)
            ));
        }
        if nl > 0 {
            parts.push(format!(
                "{} would join two empty-link legs ({}); writer op: link two transfer legs, does not exist today",
                row(nl),
                list(&legleg)
            ));
        }
        if na > 0 {
            parts.push(format!(
                "{} would add the partner half ({}); writer op exists today: the sync adds the half",
                row(na),
                list(&add)
            ));
        }
        for (reason, (n, months)) in &unsure {
            parts.push(format!(
                "{} not certain, {reason} ({})",
                row(*n),
                list(months)
            ));
        }
        Some(format!("Join proposal {x} / {y}: {}", parts.join("; ")))
    }

    /// Wrong links: two legs of the same pair differ from each other, while
    /// each equals a leg of the other side. A leg is bad when the leg it is
    /// linked to is not its equal and opposite (or no leg is readable). A bad
    /// leg and a bad leg of the partner account that are each other's only
    /// equal candidate would relink to each other: this holds for a swap
    /// (A1-B2 and A2-B1) and for a longer chain. Searches every transfer leg,
    /// not only this pair. Counts and months only.
    fn relink_proposals(
        &self,
        x: &str,
        y: &str,
        legs: &[(&MwTxn, &MwTxn)],
        links: &HashMap<i64, LinkState>,
    ) -> Option<String> {
        let by_pk: HashMap<i64, &MwTxn> = self.store.txns.iter().map(|t| (t.pk, t)).collect();
        let bad = |t: &MwTxn| match links.get(&t.pk) {
            Some(LinkState::To(q)) => by_pk.get(q).is_none_or(|q| q.cents != -t.cents),
            Some(_) => true,
            None => false,
        };
        let equal = |m: &MwTxn| -> Vec<&MwTxn> {
            let Some(other) = m.other_account else {
                return Vec::new();
            };
            self.store
                .txns
                .iter()
                .filter(|p| {
                    p.entity.starts_with("Transfer")
                        && p.entity != m.entity
                        && p.account == other
                        && p.other_account == Some(m.account)
                        && p.cents == -m.cents
                        && (p.date - m.date).num_days().abs() <= move_days(m.cents)
                })
                .collect()
        };
        let mut relink: (usize, BTreeSet<String>) = (0, BTreeSet::new());
        let mut unsure: BTreeMap<&str, (usize, BTreeSet<String>)> = BTreeMap::new();
        for (m, _) in legs.iter().filter(|(m, _)| bad(m)) {
            let month = m.date.format("%Y-%m").to_string();
            let cands = equal(m);
            let bad_c: Vec<&&MwTxn> = cands.iter().filter(|c| bad(c)).collect();
            let reason = match bad_c.as_slice() {
                [c] => {
                    let back: Vec<&MwTxn> = equal(c).into_iter().filter(|b| bad(b)).collect();
                    if back.len() == 1 && back[0].pk == m.pk {
                        relink.0 += 1;
                        relink.1.insert(month);
                        continue;
                    }
                    "several"
                }
                [] if !cands.is_empty() => "the equal row is a leg linked elsewhere",
                [] => {
                    let plain = self.store.txns.iter().any(|p| {
                        plain_mw_row(p)
                            && Some(p.account) == m.other_account
                            && p.cents == -m.cents
                            && (p.date - m.date).num_days().abs() <= move_days(m.cents)
                    });
                    if plain {
                        "the equal row is plain"
                    } else {
                        "no equal row"
                    }
                }
                _ => "several",
            };
            let e = unsure.entry(reason).or_default();
            e.0 += 1;
            e.1.insert(month);
        }
        if relink.0 == 0 && unsure.is_empty() {
            return None;
        }
        let list = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(", ");
        let row = |n: usize| format!("{n} row{}", if n == 1 { "" } else { "s" });
        let mut parts = Vec::new();
        if relink.0 > 0 {
            parts.push(format!(
                "{} would relink ({}); writer op: relink two transfer legs, does not exist today",
                row(relink.0),
                list(&relink.1)
            ));
        }
        for (reason, (n, months)) in &unsure {
            parts.push(format!(
                "{} not certain, {reason} ({})",
                row(*n),
                list(months)
            ));
        }
        Some(format!("Relink proposal {x} / {y}: {}", parts.join("; ")))
    }

    /// The partner export has rows on both sides of `day`.
    fn covers(&self, export_account: &str, day: NaiveDate) -> bool {
        let mut dates = self
            .bank
            .iter()
            .filter(|t| low(&t.account) == low(export_account))
            .map(|t| t.date);
        let Some(first) = dates.next() else {
            return false;
        };
        let (lo, hi) = dates.fold((first, first), |(lo, hi), d| (lo.min(d), hi.max(d)));
        lo <= day && day <= hi
    }

    /// For a leg whose other leg MoneyWiz holds: whether the bank rows prove
    /// the pairing. "Another amount" alone proves nothing: it says only that
    /// some other bank row sits near the date. Per leg: do the two legs equal
    /// each other, does each equal a row of its own bank export (and which
    /// side differs), does the export cover the date. Counts, months and
    /// account names only.
    fn both_legs_detail(&self, x: &str, y: &str, legs: &[(&MwTxn, &MwTxn)], full: &Plan) -> String {
        let name = |pk: i64| {
            self.store
                .account(pk)
                .map_or("?".to_string(), |a| a.name.clone())
        };
        let side = |account: i64, cents: i64, date: NaiveDate| -> &'static str {
            let Some(ap) = full.accounts.iter().find(|ap| ap.mw == account) else {
                return "no export";
            };
            let near: Vec<&Txn> = self
                .bank
                .iter()
                .filter(|t| {
                    low(&t.account) == low(&ap.export_account)
                        && (t.date - date).num_days().abs() <= 7
                })
                .collect();
            if near.iter().any(|t| t.cents == cents) {
                "equal to its bank row"
            } else if near.is_empty() {
                "no bank row near"
            } else {
                "differs from its bank rows"
            }
        };
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        let mut months = BTreeSet::new();
        for (m, q) in legs {
            months.insert(m.date.format("%Y-%m").to_string());
            let equal = if q.cents == -m.cents {
                "legs equal each other"
            } else {
                "legs differ"
            };
            *counts.entry(equal.to_string()).or_default() += 1;
            for (leg, other) in [(m, m.account), (q, q.account)] {
                let key = format!("{} leg: {}", name(other), side(other, leg.cents, leg.date));
                *counts.entry(key).or_default() += 1;
            }
            let partner = full.accounts.iter().find(|ap| ap.mw == q.account);
            let covered = partner.is_some_and(|ap| self.covers(&ap.export_account, m.date));
            let key = format!(
                "{} export {} the date",
                name(q.account),
                if covered { "covers" } else { "does not cover" }
            );
            *counts.entry(key).or_default() += 1;
        }
        let n = legs.len();
        let body: Vec<String> = counts.iter().map(|(k, v)| format!("{k} {v}")).collect();
        format!(
            "Both legs {x} / {y} ({}), {n} row{}; {}",
            months.into_iter().collect::<Vec<_>>().join(", "),
            if n == 1 { "" } else { "s" },
            body.join("; ")
        )
    }

    /// The bucket (0-6) of a left-over bank row whose MoneyWiz row `m` is a
    /// transfer: why the statistics check did not see its other half.
    fn linked_bucket(&self, i: usize, m: &MwTxn) -> usize {
        let t = &self.bank[i];
        let Some(other) = m.other_account else {
            return 6;
        };
        // The partner account must be one the plan tracks.
        if !self.by_name.values().any(|ap| ap.mw == other) {
            return 1;
        }
        // The mark names another account than the link does.
        if let Some(b) = self.by_name.get(&low(&t.transfer))
            && b.mw != other
        {
            return 2;
        }
        let Some(b) = self.by_name.values().find(|ap| ap.mw == other) else {
            return 1;
        };
        let rows_b: Vec<usize> = (0..self.bank.len())
            .filter(|&j| j != i && low(&self.bank[j].account) == low(&b.export_account))
            .collect();
        let within = |j: usize, d: i64| (self.bank[j].date - t.date).num_days().abs() <= d;
        if rows_b
            .iter()
            .any(|&j| self.bank[j].cents == -t.cents && within(j, LEFT_DAYS))
        {
            // An equal half sits in the bank rows: the check could pair it
            // but did not settle it.
            let near = rows_b
                .iter()
                .any(|&j| self.bank[j].cents == -t.cents && within(j, 7));
            return if near { 5 } else { 4 };
        }
        if rows_b.iter().any(|&j| within(j, 7)) {
            return 3;
        }
        6
    }
}

/// "Own moves still plain": how many moves between the owner's accounts are
/// plain rows, per year and account pair, and what the rules did not pair.
/// Counts, years and account names only: never an amount or a row's text.
pub fn own_moves_report(store: &Store, moves: &Moves) -> String {
    let name = |a: i64| {
        store
            .account(a)
            .map_or("?", |a| a.name.as_str())
            .to_string()
    };
    let mut table: BTreeMap<(i32, String), [usize; 3]> = BTreeMap::new();
    let mut put = |x: Side, y: Side, col: usize| {
        let (p, q) = (name(x.account), name(y.account));
        let pair = if p <= q {
            format!("{p} / {q}")
        } else {
            format!("{q} / {p}")
        };
        table.entry((x.date.year(), pair)).or_default()[col] += 1;
    };
    for m in &moves.auto {
        put(m.out, m.inn, 0);
    }
    for m in &moves.manual {
        put(m.out, m.inn, 1);
    }
    for c in &moves.candidates {
        put(c.a, c.b, 2);
    }
    if table.is_empty() {
        return String::new();
    }
    let fees = moves
        .manual
        .iter()
        .filter(|m| matches!(m.kind, MoveKind::Fee(_)))
        .count();
    let cross = moves
        .manual
        .iter()
        .filter(|m| m.kind == MoveKind::Cross)
        .count();
    let only = moves.manual.iter().filter(|m| m.moneywiz_only).count();
    let ambiguous = moves
        .candidates
        .iter()
        .filter(|c| c.why == Why::Ambiguous)
        .count();
    let no_rate = moves.candidates.len() - ambiguous;
    let mut out = String::from("\n## Own moves still plain\n\n");
    out.push_str(
        "Every move between your own accounts is a transfer, never income or spending. These are plain rows or would be added as plain rows.\n\n",
    );
    out.push_str("| Year | Accounts | One transfer after `edit --fixes` and the next sync | Convert in MoneyWiz by hand | Not paired |\n|---|---|---|---|---|\n");
    for ((year, pair), n) in &table {
        out.push_str(&format!(
            "| {year} | {pair} | {} | {} | {} |\n",
            n[0], n[1], n[2]
        ));
    }
    let mut look: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for c in moves.candidates.iter().filter(|c| c.why == Why::Ambiguous) {
        let (p, q) = (name(c.a.account), name(c.b.account));
        let pair = if p <= q {
            format!("{p} / {q}")
        } else {
            format!("{q} / {p}")
        };
        let months = look.entry(pair).or_default();
        months.insert(c.a.date.format("%Y-%m").to_string());
        months.insert(c.b.date.format("%Y-%m").to_string());
    }
    if !look.is_empty() {
        let list: Vec<String> = look
            .iter()
            .map(|(pair, m)| {
                format!(
                    "{pair} in {}",
                    m.iter().cloned().collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        out.push_str(&format!(
            "\nTwo possible partners: look at {}.\n",
            list.join("; ")
        ));
    }
    out.push_str(&format!(
        "\nBy hand: {fees} with a fee between the sides, {cross} in two currencies, {only} with a side no bank file backs (some count twice). Not paired: {ambiguous} with two possible partners, {no_rate} in two currencies with no rate. Amounts stay out of this list: find each move by its account pair and year.\n"
    ));
    out
}

/// The links that add the missing rows. A pair of rows that leave one
/// linked account and reach another one becomes one transfer. A missing
/// row whose other side is a plain MoneyWiz row waits: `edit --fixes`
/// deletes that row, and the next sync adds both as one transfer.
pub fn add_links(store: &Store, inbox: &Inbox, plan: &Plan) -> Vec<Link> {
    let waits: HashSet<usize> = split_transfers(store, &inbox.txns, plan)
        .into_iter()
        .flat_map(|(a, b)| [a, b])
        .filter_map(|l| match l {
            Leg::Missing(i) => Some(i),
            Leg::Plain(..) => None,
        })
        .collect();
    let learned = crate::moneywiz_categorize::learn(store, inbox, plan);
    let mut rows: Vec<(i64, usize)> = plan
        .accounts
        .iter()
        .flat_map(|a| a.add.iter().map(move |&i| (a.mw, i)))
        .filter(|(_, i)| !waits.contains(i))
        .collect();
    rows.sort_by_key(|(_, i)| (inbox.txns[*i].date, *i));
    let mut used = vec![false; rows.len()];
    let partners: Vec<Vec<usize>> = (0..rows.len())
        .map(|x| {
            let (mw, i) = rows[x];
            let t = &inbox.txns[i];
            (0..rows.len())
                .filter(|&y| {
                    let (mw2, j) = rows[y];
                    let u = &inbox.txns[j];
                    y != x
                        && !plan.gift.contains_key(&j)
                        && mw2 != mw
                        && t.cents != 0
                        && u.cents == -t.cents
                        && {
                            let gap = (u.date - t.date).num_days().abs();
                            // Past the card-settling days a pair needs the
                            // text of a transfer and one currency; two
                            // unrelated equal rows a week apart stay two.
                            gap <= MOVE_DAYS
                                || (gap <= move_days(t.cents)
                                    && (crate::text::transfer_like(&t.text)
                                        || crate::text::transfer_like(&u.text))
                                    && store.account(mw).map(|a| &a.currency)
                                        == store.account(mw2).map(|a| &a.currency))
                        }
                })
                .collect()
        })
        .collect();
    let mut links = Vec::new();
    for x in 0..rows.len() {
        if used[x] {
            continue;
        }
        let (mw, i) = rows[x];
        let t = &inbox.txns[i];
        let account = store.account(mw).expect("linked account exists");
        if let Some(path) = plan.gift.get(&i) {
            // Money to or from a gift account is spending (or a refund of
            // it) in the gift category, never a transfer.
            used[x] = true;
            links.push(Link {
                correction: None,
                url: transaction_link(
                    account,
                    t,
                    t.cents,
                    ADDED_MEMO,
                    link_category(store, path, t.cents),
                ),
                rows: vec![i],
                kind: if t.cents < 0 { "expense" } else { "income" },
                id: format!("add|{}", row_id(t)),
            });
            continue;
        }
        // A row with two possible partners pairs with none (the owner's
        // rule; `find_moves` lists the candidates).
        let partner = match partners[x][..] {
            [y] if partners[y].len() == 1 && !used[y] => Some(y),
            _ => None,
        };
        if let Some(y) = partner {
            used[x] = true;
            used[y] = true;
            let (out_row, in_row) = if t.cents < 0 {
                (rows[x], rows[y])
            } else {
                (rows[y], rows[x])
            };
            let from = store.account(out_row.0).expect("linked account exists");
            let to = store.account(in_row.0).expect("linked account exists");
            let o = &inbox.txns[out_row.1];
            let q = vec![
                ("account", link_account(&from.name)),
                ("toAccount", link_account(&to.name)),
                ("amount", amount_text(o.cents)),
                ("date", format!("{} 12:00:00", o.date.format("%Y-%m-%d"))),
                ("description", clean_text(&o.text)),
                ("memo", ADDED_MEMO.to_string()),
                ("save", "true".into()),
            ];
            links.push(Link {
                correction: None,
                url: format!("moneywiz://transfer?{}", query(&q)),
                rows: vec![out_row.1, in_row.1],
                kind: "transfer",
                id: format!("add|{}+{}", row_id(o), row_id(&inbox.txns[in_row.1])),
            });
            continue;
        }
        used[x] = true;
        links.push(Link {
            correction: None,
            url: transaction_link(
                account,
                t,
                t.cents,
                ADDED_MEMO,
                category_for(store, t, &learned),
            ),
            rows: vec![i],
            kind: if t.cents < 0 { "expense" } else { "income" },
            id: format!("add|{}", row_id(t)),
        });
    }
    links
}

/// Links that add a correction for each fix: the difference, dated like
/// the MoneyWiz row, in its category.
pub fn fix_links(store: &Store, inbox: &Inbox, plan: &Plan) -> Vec<Link> {
    fix_links_where(store, inbox, plan, |_, _| true)
}

/// Whether the Core Data writer can change this row's amount in place: a
/// plain income, expense or refund with a sync id and no earlier correction.
/// Transfers and corrected rows get a correction row instead, in every mode.
pub fn can_edit_in_place(t: &MwTxn, corrected_cents: i64) -> bool {
    !t.gid.is_empty()
        && !t.fixed_amount
        && matches!(
            t.entity.as_str(),
            "WithdrawTransaction" | "DepositTransaction" | "RefundTransaction"
        )
        && corrected_cents == t.cents
}

fn fix_links_where(
    store: &Store,
    inbox: &Inbox,
    plan: &Plan,
    keep: impl Fn(&MwTxn, i64) -> bool,
) -> Vec<Link> {
    let amounts = corrected(store);
    let mut links = Vec::new();
    for ap in &plan.accounts {
        let account = store.account(ap.mw).expect("linked account exists");
        for &(pk, i) in &ap.fix {
            let m = store
                .txns
                .iter()
                .find(|t| t.pk == pk)
                .expect("fix row exists");
            if !keep(m, amounts[&pk]) {
                continue;
            }
            let diff = inbox.txns[i].cents - amounts[&pk];
            let mut row = inbox.txns[i].clone();
            row.date = m.date;
            row.text = format!(
                "Correction: {}",
                if m.text.is_empty() {
                    &row.text
                } else {
                    &m.text
                }
            );
            let category = link_category(store, &m.category, diff);
            links.push(Link {
                correction: Some((row.account.clone(), row.date, diff)),
                url: transaction_link(account, &row, diff, &format!("{FIX_MEMO}{pk}"), category),
                rows: vec![i],
                kind: "correction",
                id: format!("fix|{pk}|{diff}"),
            });
        }
    }
    links
}

/// In "adjust" mode: when the balance still differs from the bank after the
/// adds and corrections, and no MoneyWiz row lacks a bank row (which would
/// explain it), one correction the day before the period makes it match.
/// This is how a wrong opening balance gets fixed. An older bank balance
/// that matched proves the opening, so a newer gap gets no correction.
pub fn balance_links(store: &Store, inbox: &Inbox, plan: &Plan) -> Vec<Link> {
    let amounts = corrected(store);
    plan.accounts
        .iter()
        // A stock plan account's cash is set by its start correction.
        .filter(|ap| ap.note.is_none() && ap.only_in_moneywiz.is_empty() && !ap.stock_plan)
        .filter_map(|ap| balance_link(store, inbox, ap, &amounts))
        .collect()
}

/// An older download's balance in the period equals MoneyWiz's on that day.
/// The opening balance is right then, and a newer gap comes from rows the
/// bank has not listed yet, such as a card's pending purchases.
fn opening_proven(
    store: &Store,
    inbox: &Inbox,
    ap: &AccountPlan,
    amounts: &HashMap<i64, i64>,
    from: NaiveDate,
    before: NaiveDate,
) -> bool {
    inbox
        .files
        .iter()
        .filter_map(|f| f.balances.get(&ap.export_account))
        .filter_map(|b| Some((b.as_of?, b.cents)))
        .filter(|&(day, _)| from <= day && day < before)
        .any(|(day, cents)| {
            let (diff, added) = sums_upto(store, inbox, ap, amounts, day);
            cents == store.balance_on(ap.mw, day) + added + diff + ap.trades_upto(Some(day))
        })
}

fn balance_link(
    store: &Store,
    inbox: &Inbox,
    ap: &AccountPlan,
    amounts: &HashMap<i64, i64>,
) -> Option<Link> {
    let (from, to, bank) = (ap.from?, ap.to?, ap.bank_balance.as_ref()?);
    let shape = inbox
        .txns
        .iter()
        .position(|t| t.account == ap.export_account)?;
    let day = bank.as_of.unwrap_or(to);
    // A balance older than the last row compares on its own day, with the
    // changes dated up to it.
    let (diff, added) = if day < to {
        sums_upto(store, inbox, ap, amounts, day)
    } else {
        sums(inbox, ap, amounts)
    };
    if day < from {
        return None;
    }
    let gap =
        bank.cents - (store.balance_on(ap.mw, day) + added + diff + ap.trades_upto(Some(day)));
    if gap == 0 || opening_proven(store, inbox, ap, amounts, from, day) {
        return None;
    }
    let mut row = inbox.txns[shape].clone();
    row.date = from - chrono::Duration::days(1);
    row.text = "Balance correction".into();
    let account = store.account(ap.mw)?;
    Some(Link {
        correction: Some((ap.export_account.clone(), row.date, gap)),
        url: transaction_link(account, &row, gap, BALANCE_MEMO, None),
        rows: Vec::new(),
        kind: "balance",
        id: format!("balance|{}|{gap}", ap.export_account),
    })
}

/// Every link one sync sends, in order.
/// A correction that brings each reconcile row of a synced period to zero.
pub fn reconcile_links(store: &Store, inbox: &Inbox, plan: &Plan) -> Vec<Link> {
    let amounts = corrected(store);
    let mut links = Vec::new();
    for ap in &plan.accounts {
        // A statement-only account has no row to copy: its links need none.
        if let Some(account) = store.account(ap.mw) {
            for &(day, cents) in &ap.span_fix {
                let text = if ap.statement_days.is_empty() {
                    "Statement gap correction"
                } else {
                    "Statement balance correction"
                };
                links.push(Link {
                    correction: Some((ap.export_account.clone(), day, cents)),
                    url: dated_link(account, day, text, cents, SPAN_MEMO, None),
                    rows: Vec::new(),
                    kind: "span",
                    id: format!("span|{}|{day}|{cents}", ap.export_account),
                });
            }
        }
        let Some(shape) = inbox
            .txns
            .iter()
            .position(|t| t.account == ap.export_account)
        else {
            continue;
        };
        let account = store.account(ap.mw).expect("linked account exists");
        let stand = ap.stand_in.iter().map(|&pk| (pk, "No bank row: offset"));
        for (pk, text) in ap
            .reconcile
            .iter()
            .map(|&pk| (pk, "Reconcile offset"))
            .chain(stand)
        {
            let m = store.txns.iter().find(|t| t.pk == pk).expect("row exists");
            let mut row = inbox.txns[shape].clone();
            row.date = m.date;
            row.text = text.into();
            let diff = -amounts[&pk];
            links.push(Link {
                correction: Some((ap.export_account.clone(), row.date, diff)),
                url: transaction_link(account, &row, diff, &format!("{FIX_MEMO}{pk}"), None),
                rows: Vec::new(),
                kind: "reconcile",
                id: format!("reconcile|{}|{pk}|{diff}", ap.export_account),
            });
        }
        links.extend(stock_plan_links(
            store,
            &inbox.txns[shape],
            ap,
            account,
            &amounts,
        ));
    }
    links
}

/// A stock plan account's offsets: one beside each buy and sell row, and
/// the start cash correction on the first statement day.
fn stock_plan_links(
    store: &Store,
    shape: &Txn,
    ap: &AccountPlan,
    account: &Account,
    amounts: &HashMap<i64, i64>,
) -> Vec<Link> {
    let mut links = Vec::new();
    for &pk in &ap.share_moves {
        let m = store.txns.iter().find(|t| t.pk == pk).expect("row exists");
        let mut row = shape.clone();
        row.date = m.date;
        row.text = "Share move: offset".into();
        let diff = -amounts[&pk];
        links.push(Link {
            correction: Some((ap.export_account.clone(), row.date, diff)),
            url: transaction_link(account, &row, diff, &format!("{FIX_MEMO}{pk}"), None),
            rows: Vec::new(),
            kind: "share",
            id: format!("share|{}|{pk}|{diff}", ap.export_account),
        });
    }
    if let (Some(from), true) = (ap.from, ap.start_fix != 0) {
        let mut row = shape.clone();
        row.date = from;
        row.text = "Start cash correction".into();
        links.push(Link {
            correction: Some((ap.export_account.clone(), row.date, ap.start_fix)),
            url: transaction_link(account, &row, ap.start_fix, START_MEMO, None),
            rows: Vec::new(),
            kind: "start",
            id: format!("start|{}|{}", ap.export_account, ap.start_fix),
        });
    }
    links
}

pub fn links_for(store: &Store, inbox: &Inbox, plan: &Plan, mode: &str) -> Vec<Link> {
    let mut links = add_links(store, inbox, plan);
    if mode != "list" {
        links.extend(reconcile_links(store, inbox, plan));
    }
    if mode == "adjust" {
        links.extend(fix_links(store, inbox, plan));
        links.extend(balance_links(store, inbox, plan));
    } else if mode == "edit" {
        // The writer edits the rest in place; these it cannot touch.
        links.extend(fix_links_where(store, inbox, plan, |t, c| {
            !can_edit_in_place(t, c)
        }));
    }
    links
}

// --- Sending links ---------------------------------------------------------

/// Hands one link to MoneyWiz. `CASHCAST_MONEYWIZ_OPEN` names another
/// opener (tests use a fake app).
pub fn send(url: &str) -> Result<(), String> {
    let status = match std::env::var("CASHCAST_MONEYWIZ_OPEN") {
        Ok(program) if !program.is_empty() => Command::new(program).arg(url).status(),
        _ => Command::new("open").args(["-g", url]).status(),
    }
    .map_err(|e| format!("cannot hand the transaction to MoneyWiz: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err("MoneyWiz did not accept a transaction link. Is MoneyWiz installed on this Mac?".into())
    }
}

/// The key of a link in a sent list written before version 2 (an unkeyed
/// `DefaultHasher` hash of the URL, kept for one day). Read only, so a sync
/// on the day of the upgrade does not send those links again.
fn legacy_key(url: &str) -> String {
    let mut h = DefaultHasher::new();
    url.hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The private list of every link sent to MoneyWiz, in `data/`: a keyed
/// hash of each link's identity (never the row itself), the day it was sent,
/// and whether MoneyWiz was seen holding it. Entries never expire.
///
/// - Sent today: waiting for MoneyWiz to save it; not sent again.
/// - Sent earlier, never seen in MoneyWiz: MoneyWiz did not take it; sent again.
/// - Sent earlier, seen in MoneyWiz, missing now: the owner deleted or
///   changed it there. Listed for the owner, not sent again unless asked.
pub struct SentList {
    key: Option<Vec<u8>>,
    pub sent: BTreeMap<String, Sent>,
    legacy_today: HashSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    pub on: NaiveDate,
    /// MoneyWiz was seen holding it after it was sent.
    pub saved: bool,
}

/// What to do with one link, from the sent list.
#[derive(Debug, PartialEq, Eq)]
pub enum SentState {
    New,
    Waiting,
    NotSaved,
    Gone,
}

pub const SENT_FILE: &str = "moneywiz-sent.json";
pub const KEY_FILE: &str = "moneywiz-key";

fn parse_hex(text: &str) -> Option<Vec<u8>> {
    let text = text.trim();
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..32)
        .map(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).ok())
        .collect()
}

impl SentList {
    /// Reads the list. With `create`, makes the random key on first use.
    pub fn load(data: &Path, today: NaiveDate, create: bool) -> Result<SentList, String> {
        let key_path = data.join(KEY_FILE);
        let key = match std::fs::read_to_string(&key_path) {
            Ok(text) => Some(parse_hex(&text).ok_or_else(|| {
                format!(
                    "{} is damaged. Move it away to start a new sent list (rows sent before are then not known).",
                    key_path.display()
                )
            })?),
            Err(_) if create => {
                let mut bytes = [0u8; 32];
                use std::io::Read;
                std::fs::File::open("/dev/urandom")
                    .and_then(|mut f| f.read_exact(&mut bytes))
                    .map_err(|e| format!("cannot make a random key: {e}"))?;
                std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
                crate::write_private(&key_path, &crate::digest::hex(&bytes))?;
                Some(bytes.to_vec())
            }
            Err(_) => None,
        };
        let text = std::fs::read_to_string(data.join(SENT_FILE)).unwrap_or_default();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        let date = |v: &serde_json::Value| NaiveDate::parse_from_str(v.as_str()?, "%Y-%m-%d").ok();
        let object = |v: Option<&serde_json::Value>| {
            v.and_then(|v| v.as_object()).cloned().unwrap_or_default()
        };
        let (sent, legacy_today) = if value.get("version").and_then(|v| v.as_i64()) == Some(2) {
            let sent = object(value.get("sent"))
                .iter()
                .filter_map(|(k, e)| {
                    let on = date(e.get("on")?)?;
                    let saved = e.get("saved").and_then(|v| v.as_bool()).unwrap_or(false);
                    Some((k.clone(), Sent { on, saved }))
                })
                .collect();
            (sent, HashSet::new())
        } else {
            let legacy = object(Some(&value))
                .iter()
                .filter(|(_, d)| date(d).is_some_and(|d| (today - d).num_days() < 1))
                .map(|(k, _)| k.clone())
                .collect();
            (BTreeMap::new(), legacy)
        };
        Ok(SentList {
            key,
            sent: if key_path.exists() {
                sent
            } else {
                BTreeMap::new()
            },
            legacy_today,
        })
    }

    /// The keyed hash of any text, under this user's random key.
    pub fn keyed(&self, text: &str) -> Option<String> {
        let key = self.key.as_ref()?;
        Some(crate::digest::hex(&crate::digest::hmac_sha256(
            key,
            text.as_bytes(),
        )))
    }

    pub fn key_of(&self, link: &Link) -> Option<String> {
        let key = self.key.as_ref()?;
        Some(crate::digest::hex(&crate::digest::hmac_sha256(
            key,
            link.id.as_bytes(),
        )))
    }

    /// What to do with a link MoneyWiz does not hold now.
    pub fn state(&self, link: &Link, today: NaiveDate) -> SentState {
        if self.legacy_today.contains(&legacy_key(&link.url)) {
            return SentState::Waiting;
        }
        match self.key_of(link).and_then(|k| self.sent.get(&k).copied()) {
            None => SentState::New,
            Some(s) if s.on >= today => SentState::Waiting,
            Some(s) if s.saved => SentState::Gone,
            Some(_) => SentState::NotSaved,
        }
    }

    pub fn record(&mut self, link: &Link, today: NaiveDate) {
        if let Some(k) = self.key_of(link) {
            self.sent.insert(
                k,
                Sent {
                    on: today,
                    saved: false,
                },
            );
        }
    }

    /// Marks as saved every sent link that MoneyWiz holds now: the ones that
    /// are not among the links still missing.
    pub fn mark_saved(&mut self, missing: &[Link]) {
        let missing: HashSet<String> = missing.iter().filter_map(|l| self.key_of(l)).collect();
        for (k, s) in self.sent.iter_mut() {
            if !missing.contains(k) {
                s.saved = true;
            }
        }
    }

    /// Written to a temporary file first, so a crash never leaves half a list.
    pub fn write(&self, data: &Path) -> Result<(), String> {
        let sent: BTreeMap<&String, serde_json::Value> = self
            .sent
            .iter()
            .map(|(k, s)| {
                (
                    k,
                    serde_json::json!({"on": s.on.to_string(), "saved": s.saved}),
                )
            })
            .collect();
        let text = serde_json::to_string_pretty(&serde_json::json!({"version": 2, "sent": sent}))
            .map_err(|e| e.to_string())?;
        let path = data.join(SENT_FILE);
        let tmp = data.join(format!("{SENT_FILE}.tmp"));
        crate::write_private(&tmp, &text)?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }
}

/// One sync at a time per user: a second one would send the same links.
struct SyncLock(PathBuf);

impl SyncLock {
    fn take(data: &Path) -> Result<SyncLock, String> {
        std::fs::create_dir_all(data).map_err(|e| e.to_string())?;
        let path = data.join("moneywiz-sync.lock");
        // Stale when the process that took it is gone (a killed run), when
        // it is older than 3 hours (its process id may now be another
        // program's), or, with no process id, after 15 minutes.
        let age = std::fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok());
        let older = |secs| age.is_some_and(|a| a > Duration::from_secs(secs));
        let stale = match std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| t.trim().parse::<u32>().ok())
        {
            Some(pid) => process_gone(pid) || older(3 * 3600),
            None => older(15 * 60),
        };
        if stale {
            let _ = std::fs::remove_file(&path);
        }
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|_| {
                "another MoneyWiz sync is running. Wait for it to finish, then run the command again.".to_string()
            })?;
        use std::io::Write as _;
        let _ = write!(file, "{}", std::process::id());
        Ok(SyncLock(path))
    }
}

/// A process is gone only when the OS reports ESRCH. Keep its files if the
/// PID is live or the OS denies the check.
#[cfg(unix)]
fn process_gone(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // A positive PID checks one process. Signal 0 sends no signal.
    pid > 0
        && unsafe { libc::kill(pid, 0) } == -1
        && std::io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
}

#[cfg(not(unix))]
fn process_gone(_: u32) -> bool {
    false
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        // Only our own lock: another run may have taken over a stale one.
        let ours = std::fs::read_to_string(&self.0)
            .is_ok_and(|t| t.trim() == std::process::id().to_string());
        if ours {
            let _ = std::fs::remove_file(&self.0);
        }
    }
}

// --- Reports ---------------------------------------------------------------

pub fn mode(cfg: Option<&MoneyWiz>) -> Result<&str, String> {
    match cfg.and_then(|c| c.fixes.as_deref()).unwrap_or("adjust") {
        m @ ("list" | "adjust" | "edit") => Ok(m),
        _ => Err("[moneywiz] fixes must be \"list\", \"adjust\" or \"edit\"".into()),
    }
}

/// `moneywiz status`: the MoneyWiz accounts and the exports they follow.
pub fn render_status(store: &Store, inbox: Option<&Inbox>, cfg: Option<&MoneyWiz>) -> String {
    let mut accounts: Vec<String> = inbox
        .map(|i| i.txns.iter().map(|t| t.account.clone()).collect())
        .unwrap_or_default();
    accounts.sort();
    accounts.dedup();
    let links = links(store, cfg, &accounts);
    let mut out = format!(
        "# MoneyWiz\n\nDatabase: {} (read from a copy; never written)\nLayout: {}\n\n",
        store.file_name, store.layout
    );
    out.push_str("| Account | Type | Currency | Transactions | Last | Balance | Net worth | Archived | Follows export |\n|---|---|---|---|---|---|---|---|---|\n");
    let yes_no = |b: bool| if b { "yes" } else { "no" };
    for a in &store.accounts {
        let rows: Vec<&MwTxn> = store.txns.iter().filter(|t| t.account == a.pk).collect();
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            a.name,
            a.kind.trim_end_matches("Account"),
            a.currency,
            rows.len(),
            rows.last().map_or("-".into(), |t| t.date.to_string()),
            fmt_cents(store.balance(a.pk)),
            yes_no(a.net_worth),
            yes_no(a.archived),
            links
                .get(&a.pk)
                .map_or("none: recorded by hand".to_string(), |e| e.clone()),
        ));
    }
    let unlinked: Vec<&String> = accounts
        .iter()
        .filter(|e| !links.values().any(|v| v == *e))
        .collect();
    if !unlinked.is_empty() {
        out.push_str("\nExport accounts with no MoneyWiz account (name one in [moneywiz.accounts] in cashcast.toml):\n");
        for e in unlinked {
            out.push_str(&format!("- {e}\n"));
        }
    }
    out
}

/// `sums` up to a day: the corrections and adds dated on or before it (a
/// bank balance older than the last row compares on its own day).
pub(crate) fn sums_upto(
    store: &Store,
    inbox: &Inbox,
    ap: &AccountPlan,
    amounts: &HashMap<i64, i64>,
    day: NaiveDate,
) -> (i64, i64) {
    let mw_by = |pks: &[i64]| -> i64 {
        store
            .txns
            .iter()
            .filter(|t| pks.contains(&t.pk) && t.date <= day)
            .map(|t| amounts[&t.pk])
            .sum()
    };
    let diff = ap
        .fix
        .iter()
        .filter(|&&(_, i)| inbox.txns[i].date <= day)
        .map(|&(pk, i)| inbox.txns[i].cents - amounts[&pk])
        .sum::<i64>()
        - mw_by(&ap.reconcile)
        - mw_by(&ap.stand_in)
        - mw_by(&ap.share_moves)
        + if ap.from.is_some_and(|f| f <= day) {
            ap.start_fix
        } else {
            0
        }
        + ap.span_fix
            .iter()
            .filter(|&&(d, _)| d <= day)
            .map(|&(_, c)| c)
            .sum::<i64>();
    let added = ap
        .add
        .iter()
        .filter(|&&i| inbox.txns[i].date <= day)
        .map(|&i| inbox.txns[i].cents)
        .sum();
    (diff, added)
}

/// (amount difference to fix, amount to add) of one account's plan.
/// (corrections, adds) of an account's plan. Corrections include the offset
/// of its reconcile rows.
pub(crate) fn sums(inbox: &Inbox, ap: &AccountPlan, amounts: &HashMap<i64, i64>) -> (i64, i64) {
    let diff = ap
        .fix
        .iter()
        .map(|&(pk, i)| inbox.txns[i].cents - amounts[&pk])
        .sum::<i64>()
        - ap.reconcile.iter().map(|pk| amounts[pk]).sum::<i64>()
        - ap.stand_in.iter().map(|pk| amounts[pk]).sum::<i64>()
        - ap.share_moves.iter().map(|pk| amounts[pk]).sum::<i64>()
        + ap.start_fix
        + ap.span_fix.iter().map(|&(_, c)| c).sum::<i64>();
    (diff, ap.add.iter().map(|&i| inbox.txns[i].cents).sum())
}

/// The "Balance check" cell: MoneyWiz's balance after the sync beside the bank's.
pub(crate) fn balance_check(
    store: &Store,
    ap: &AccountPlan,
    mode: &str,
    diff: i64,
    added: i64,
) -> String {
    // Broker trades `edit --fixes` adds after the sync move the cash too.
    let change = added + if mode == "list" { 0 } else { diff } + ap.trades_upto(None);
    let after = store.balance(ap.mw) + change;
    match (&ap.note, &ap.bank_balance) {
        (Some(n), _) => n.clone(),
        // A balance older than the last row still compares on its own day
        // once the sync has nothing left to change.
        (None, Some(b)) if change == 0 || b.as_of.is_none_or(|d| Some(d) >= ap.to) => {
            // Compared on the bank's day, like the balance correction.
            let after = match b.as_of.or(ap.to) {
                Some(day) => {
                    store.balance_on(ap.mw, day) + change - ap.trades_upto(None)
                        + ap.trades_upto(Some(day))
                }
                None => after,
            };
            if after == b.cents {
                format!("matches the bank ({})", fmt_cents(b.cents))
            } else {
                format!(
                    "MoneyWiz {} vs bank {} after sync",
                    fmt_cents(after),
                    fmt_cents(b.cents)
                )
            }
        }
        _ => format!("MoneyWiz {} after sync", fmt_cents(after)),
    }
}

pub struct SyncResult {
    pub report: String,
    /// Owner-only list of fixes and rows to check, with payees.
    pub fixes_md: String,
    pub sent: usize,
}

/// The "Only in MoneyWiz" cell: rows left for the owner, plus the rows the
/// sync offsets (they stood in for bank rows), so neither hides as 0.
fn only_cell(only: usize, offset: usize) -> String {
    match (only, offset) {
        (n, 0) => n.to_string(),
        (0, m) => format!("{m} offset"),
        (n, m) => format!("{n} + {m} offset"),
    }
}

/// Both the review and the actual send omit the whole transfer when either leg is held.
pub(crate) fn hold_filter<'a>(
    held_exports: &'a HashSet<&'a str>,
    inbox: &'a Inbox,
    links: &'a [Link],
) -> impl Fn(&Link) -> bool + 'a {
    let is_held = move |l: &Link| {
        l.rows.iter().any(|&i| held_exports.contains(inbox.txns[i].account.as_str()))
            || l.correction.as_ref().is_some_and(|(account,_,_)| held_exports.contains(account.as_str()))
    };
    // An account with a row in a held transfer: its balance correction
    // counts that row, so it waits with it.
    let waits_along: HashSet<&str> = links
        .iter()
        .filter(|l| is_held(l))
        .flat_map(|l| l.rows.iter().map(|&i| inbox.txns[i].account.as_str()))
        .filter(|a| !held_exports.contains(a))
        .collect();
    move |l: &Link| {
        is_held(l)
            || (l.kind == "balance" && l.correction.as_ref().is_some_and(|(account,_,_)| waits_along.contains(account.as_str())))
    }
}

/// Bind the local preview to the exact ready links. Never persist link text.
pub(crate) fn batch_id(links: &[&Link]) -> String {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut rows: Vec<_> = links.iter().map(|l| (&l.id, &l.url)).collect();
    rows.sort_unstable();
    let mut h = DefaultHasher::new();
    rows.hash(&mut h);
    format!("sync-{:016x}", h.finish())
}

pub(crate) fn send_batch<'a>(
    links: &'a [Link],
    is_held: &impl Fn(&Link) -> bool,
    inbox: &Inbox,
    ledger: &crate::moneywiz_ledger::Ledger,
    sent: &SentList,
    today: NaiveDate,
    resend: bool,
) -> (Vec<&'a Link>, usize, Vec<&'a Link>, usize) {
    let mut waiting = 0;
    let mut held_links = 0;
    let mut gone: Vec<&Link> = Vec::new();
    let mut to_send: Vec<&Link> = Vec::new();
    for l in links {
        if is_held(l) {
            held_links += 1;
            continue;
        }
        // A resync window sends again what the owner deleted in MoneyWiz.
        let rechecked = !l.rows.is_empty()
            && l.rows.iter().all(|&i| {
                let t = &inbox.txns[i];
                ledger.rechecks(&t.account, t.date)
            });
        match sent.state(l, today) {
            // `--resend` also retries today's links MoneyWiz lacks now, even
            // one marked seen: a confirm that ran while MoneyWiz was still
            // writing can see a link under another amount. The owner runs it
            // only after a quit and a dry run show the row missing.
            SentState::Waiting if resend => to_send.push(l),
            SentState::Waiting => waiting += 1,
            SentState::Gone if !resend && !rechecked => gone.push(l),
            _ => to_send.push(l),
        }
    }
    (to_send, waiting, gone, held_links)
}

/// `moneywiz sync`: the plan, and with `apply` the links sent to MoneyWiz.
pub fn sync(
    db: &Path,
    inbox: &Inbox,
    cfg: &Config,
    home: &Path,
    today: NaiveDate,
    apply: bool,
    resend: bool,
) -> Result<SyncResult, String> {
    sync_reviewed(db, inbox, cfg, home, today, apply, resend, None)
}

#[allow(clippy::too_many_arguments)]
/// `moneywiz sync`: the plan, and with `apply` the links sent to MoneyWiz.
pub fn sync_reviewed(
    db: &Path,
    inbox: &Inbox,
    cfg: &Config,
    home: &Path,
    today: NaiveDate,
    apply: bool,
    resend: bool,
    expected: Option<&str>,
) -> Result<SyncResult, String> {
    let mw = cfg.moneywiz.as_ref();
    let mode = mode(mw)?;
    let data = home.join("data");
    let mut ledger = crate::moneywiz_ledger::Ledger::load(&data);
    let settings = mw
        .map(|m| {
            format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{mode}",
                m.accounts, m.since, m.match_days, m.matching, m.db
            )
        })
        .unwrap_or_default();
    // Any config change (export options too), a new day (stale-export
    // warnings, link states) and a new engine build must miss the cache.
    let settings = format!(
        "{settings}|{today}|{}|{}|{}|{}|{:?}",
        std::fs::read_to_string(home.join("cashcast.toml")).unwrap_or_default(),
        engine_build(),
        stale_limit(),
        crypto_stale_limit(),
        crate::tasks::monthly::services().unwrap_or_default()
    );
    let inputs = crate::moneywiz_ledger::inputs_hash(&home.join("inbox"), db, &settings);
    let cached = std::fs::read_to_string(data.join(crate::moneywiz_ledger::REPORT_FILE)).ok();
    if !apply && !resend && ledger.inputs == inputs && ledger.recheck.is_empty() {
        if let Some(report) = cached {
            let at = ledger
                .runs
                .last()
                .and_then(|r| r["at"].as_str())
                .unwrap_or("the last run")
                .to_string();
            return Ok(SyncResult {
                report: format!(
                    "{report}\nCached: the exports, MoneyWiz and the settings are unchanged since {at}. `bin/cashcast moneywiz resync` checks rows again.\n"
                ),
                fixes_md: String::new(),
                sent: 0,
            });
        }
    }
    let store = open(db)?;
    let mut plan = plan(&store, inbox, mw)?;
    add_pending_trades(&mut plan, &store, inbox, cfg, home);
    let links = links_for(&store, inbox, &plan, mode);
    let amounts = corrected(&store);
    let held: HashMap<i64, String> = plan
        .accounts
        .iter()
        .filter_map(|ap| {
            crate::moneywiz_ledger::hold_reason(&store, inbox, ap, &amounts, mode)
                .map(|r| (ap.mw, r))
        })
        .collect();
    let held_exports: HashSet<&str> = plan
        .accounts
        .iter()
        .filter(|ap| held.contains_key(&ap.mw))
        .map(|ap| ap.export_account.as_str())
        .collect();
    let is_held = hold_filter(&held_exports, inbox, &links);
    // The real app writes only its own database: links from a sync that read
    // another file would land in the owner's MoneyWiz. A test sets
    // CASHCAST_MONEYWIZ_OPEN to a fake app.
    let real_app = !std::env::var("CASHCAST_MONEYWIZ_OPEN").is_ok_and(|p| !p.is_empty());
    if apply && real_app {
        let home = std::env::var("HOME").map(PathBuf::from).unwrap_or_default();
        if !app_owns(&home, db) {
            return Err(format!(
                "refusing to send: the MoneyWiz app writes its own database, not {} (the file this sync read)",
                db.file_name()
                    .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            ));
        }
    }
    let _lock = if apply {
        Some(SyncLock::take(&data)?)
    } else {
        None
    };
    if apply {
        // A failed apply must not leave a cache key for the old MoneyWiz.
        ledger.inputs.clear();
        ledger.write(&data)?;
    }
    // The key is made on a dry run too: the ledger needs it to name rows.
    let mut sent = SentList::load(&data, today, true)?;
    sent.mark_saved(&links);
    let (to_send, waiting, gone, held_links) =
        send_batch(&links, &is_held, inbox, &ledger, &sent, today, resend);
    if expected.is_some_and(|review| review != batch_id(&to_send)) {
        return Err("The ready changes have changed. Refresh Bank sync and review them again. Nothing was sent.".into());
    }
    let mut sent_now = 0;
    let mut confirmed = None;
    let mut sent_ids = HashSet::new();
    let mut sent_rows: HashSet<usize> = HashSet::new();
    if apply {
        let delay = std::env::var("CASHCAST_MONEYWIZ_DELAY_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(400);
        // Batches, each confirmed in the database: a MoneyWiz dialog (a
        // negative-balance alert, say) makes it drop every link after it.
        let batch = std::env::var("CASHCAST_MONEYWIZ_BATCH")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|&n: &usize| n > 0)
            .unwrap_or(50);
        let mut blocked = None;
        let mut saved_total = 0;
        let chunks: Vec<&[&Link]> = to_send.chunks(batch).collect();
        for (n, chunk) in chunks.iter().enumerate() {
            let more = n + 1 < chunks.len();
            let mut ids = HashSet::new();
            for l in chunk.iter() {
                send(&l.url)?;
                sent.record(l, today);
                ids.insert(l.id.clone());
                sent_rows.extend(l.rows.iter().copied());
                sent_now += 1;
                // Written after every link, so a crash or a kill mid-run never
                // sends the links MoneyWiz already took a second time.
                sent.write(&data)?;
                std::thread::sleep(Duration::from_millis(delay));
            }
            let (saved, _, missing) = confirm(db, inbox, cfg, home, &ids, mode)?;
            sent.mark_saved(&missing);
            saved_total += saved;
            sent_ids.extend(ids);
            if saved == 0 && more {
                // None seen yet while more wait: stop. They stay recorded as
                // sent: MoneyWiz may only be slow to write them (in the
                // background it can take minutes), and sending them again
                // would add every row twice. `--resend` retries them.
                blocked = Some(chunk.len());
            }
            sent.write(&data)?;
            if blocked.is_some() {
                break;
            }
        }
        if sent_now > 0 || blocked.is_some() {
            confirmed = Some((saved_total, sent_now, blocked));
        }
    }

    let mut out = format!(
        "# MoneyWiz sync\n\nDatabase: {} (read from a copy; never written)\n\n",
        store.file_name
    );
    out.push_str("| MoneyWiz account | Export account | Period | Bank rows | Match | To add | Amounts differ | Only in MoneyWiz | Balance check |\n");
    out.push_str("|---|---|---|---|---|---|---|---|---|\n");
    let (mut total_add, mut total_fix, mut total_only) = (0, 0, 0);
    for ap in &plan.accounts {
        let a = store.account(ap.mw).expect("linked account exists");
        let period = match (ap.from, ap.to) {
            (Some(f), Some(t)) => format!("{f} to {t}"),
            _ => "-".into(),
        };
        let (diff, added) = sums(inbox, ap, &amounts);
        let check = balance_check(&store, ap, mode, diff, added);
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} ({}) | {} ({}) | {} | {} |\n",
            a.name,
            ap.export_account,
            period,
            ap.bank_rows,
            ap.matched,
            ap.add.len(),
            fmt_cents(added),
            ap.fix.len(),
            fmt_cents(diff),
            only_cell(ap.only_in_moneywiz.len(), ap.stand_in.len()),
            check
        ));
        total_add += ap.add.len();
        total_fix += ap.fix.len();
        total_only += ap.only_in_moneywiz.len();
    }
    if plan.accounts.is_empty() {
        out.push_str("| (none) | | | | | | | | |\n");
    }
    let invested = broker_trades(&store, cfg, home);
    out.push_str(&invested.1);
    let untouched: Vec<String> = plan
        .untouched
        .iter()
        .filter_map(|pk| store.account(*pk))
        .filter(|a| !invested.0.contains(&a.name))
        .map(|a| a.name.clone())
        .collect();
    if !untouched.is_empty() {
        out.push_str(&format!(
            "\nLeft alone (you record these by hand): {}\n",
            untouched.join(", ")
        ));
    }
    let saved = export_saved(&home.join("inbox"), inbox, today);
    let limit = stale_limit();
    let crypto = crate::tasks::connectors::load_all()
        .map(|specs| accounts_only(inbox, &crate::tasks::fetch::crypto_formats(&specs)))
        .unwrap_or_default();
    let monthly = accounts_only(inbox, &crate::tasks::monthly::Monthly::load().formats);
    let stale: Vec<String> = plan
        .accounts
        .iter()
        .filter(|ap| {
            let closed = ap.to.is_none()
                && ap.bank_balance.as_ref().is_some_and(|b| b.cents == 0)
                && store.balance_on(ap.mw, today) == 0;
            let got = saved.get(&ap.export_account).copied();
            let limit = if monthly.contains(&ap.export_account) {
                crate::tasks::monthly::STALE_DAYS
            } else if crypto.contains(&ap.export_account) {
                crypto_stale_limit()
            } else {
                limit
            };
            export_old(ap.to, got, today, closed, limit)
        })
        .filter_map(|ap| {
            let name = &store.account(ap.mw)?.name;
            let mut rows = ap.to.map_or("no rows".to_string(), |t| format!("ends {t}"));
            if monthly.contains(&ap.export_account) {
                rows.push_str(", monthly");
            }
            Some(match saved.get(&ap.export_account) {
                Some(d) => format!("{name} ({rows}, downloaded {d})"),
                None => format!("{name} ({rows})"),
            })
        })
        .collect();
    if !stale.is_empty() {
        out.push_str(&format!(
            "\nExports older than {limit} days: {}. Download newer rows (`bin/cashcast connectors show <bank>`), then sync again.\n",
            stale.join(", ")
        ));
    }
    // MoneyWiz drops a link sent to an archived account, with no alert.
    let archived: Vec<&str> = store
        .accounts
        .iter()
        .filter(|a| a.archived)
        .filter(|a| {
            let key = format!("ccount={}", encode(&link_account(&a.name)));
            links
                .iter()
                .any(|l| l.url.contains(&format!("{key}&")) || l.url.ends_with(&key))
        })
        .map(|a| a.name.as_str())
        .collect();
    if !archived.is_empty() {
        out.push_str(&format!(
            "\nArchived in MoneyWiz, so MoneyWiz drops their links: {}. Show each first (`bin/cashcast moneywiz edit --account NAME --archived no`), sync, then archive it again (`--archived yes`).\n",
            archived.join(", ")
        ));
    }
    if !plan.unlinked_exports.is_empty() {
        out.push_str(&format!(
            "\nExport accounts with no MoneyWiz account: {}. Link one in cashcast.toml: [moneywiz.accounts] \"MoneyWiz name\" = \"export name\".\n",
            plan.unlinked_exports.join(", ")
        ));
    }
    if !plan.file_named.is_empty() {
        out.push_str(&format!(
            "\nDownloads that name no account (a TD or CIBC CSV; their rows stay out of the sync): {}. Download that bank as QFX instead, then move these files out of the inbox.\n",
            plan.file_named.join(", ")
        ));
    }
    let transfers = links.iter().filter(|l| l.kind == "transfer").count();
    out.push_str(&format!(
        "\n{total_add} rows to add ({} links, {transfers} of them transfers), {total_fix} amounts differ, {total_only} MoneyWiz rows have no bank row.\n",
        links
            .iter()
            .filter(|l| !matches!(l.kind, "correction" | "balance" | "share" | "start"))
            .count()
    ));
    let split = split_transfers(&store, &inbox.txns, &plan).len();
    if split > 0 {
        out.push_str(&format!(
            "{split} transfers between your accounts sit in MoneyWiz as a plain expense or income: `bin/cashcast moneywiz edit --fixes` deletes the plain rows, and the next sync adds each pair as one transfer (their bank rows that MoneyWiz lacks wait for that).\n"
        ));
    }
    let mut moves = find_moves(&store, &inbox.txns, &plan, None);
    if moves.candidates.iter().any(|c| c.why == Why::NoRate) {
        // Two currencies with no rate yet: ask the Bank of Canada (the rates
        // `moneywiz history` uses) for the currencies and days involved.
        let currencies: BTreeSet<String> = moves
            .candidates
            .iter()
            .filter(|c| c.why == Why::NoRate)
            .flat_map(|c| [c.a.account, c.b.account])
            .filter_map(|a| store.account(a))
            .map(|a| a.currency.trim().to_uppercase())
            .collect();
        let from = moves
            .candidates
            .iter()
            .map(|c| c.a.date.min(c.b.date))
            .min()
            .unwrap_or(today);
        let home = cfg.currencies.base.clone().unwrap_or_else(|| "CAD".into());
        let rates = crate::fx_rates::load(&home, &currencies, from, today);
        moves = find_moves(&store, &inbox.txns, &plan, Some(&rates));
    }
    out.push_str(&own_moves_report(&store, &moves));
    if total_fix > 0 {
        out.push_str(if mode == "adjust" {
            "Amounts that differ get a correction transaction (memo \"cashcast fix\").\n"
        } else if mode == "edit" {
            "Amounts that differ are edited in place after the sync ([moneywiz] fixes = \"edit\", `moneywiz edit --fixes`).\n"
        } else {
            "Amounts that differ are listed in out/moneywiz-fixes.md for the owner ([moneywiz] fixes = \"list\"). Remove that line to have them corrected automatically.\n"
        });
    }
    let offsets = links.iter().filter(|l| l.kind == "reconcile").count();
    let stand_ins: usize = plan.accounts.iter().map(|ap| ap.stand_in.len()).sum();
    if offsets > 0 {
        out.push_str(&format!(
            "{} reconcile rows and {stand_ins} rows with no bank row in the synced periods get an offset (memo \"{FIX_MEMO}<row>\"): the rows they stood in for are now added. Rows with no bank row are offset only where the bank balance shows they stood in.\n",
            offsets - stand_ins.min(offsets)
        ));
    }
    let shares = links.iter().filter(|l| l.kind == "share").count();
    let starts = links.iter().filter(|l| l.kind == "start").count();
    if shares + starts > 0 {
        out.push_str(&format!(
            "Stock plan accounts: {shares} buy and sell rows get an offset (memo \"{FIX_MEMO}<row>\"): they move shares, and the statements hold the cash. {starts} start corrections (memo \"{START_MEMO}\") set the cash before the first statement row to what the statements show.\n"
        ));
    }
    let balance: Vec<String> = links
        .iter()
        .filter(|l| l.kind == "balance")
        .filter_map(|l| {
            let mut parts = l.id.splitn(3, '|').skip(1);
            let (account, cents) = (parts.next()?, parts.next()?.parse::<i64>().ok()?);
            Some(format!("{account} {}", fmt_cents(cents)))
        })
        .collect();
    let spans: Vec<String> = links
        .iter()
        .filter(|l| l.kind == "span")
        .filter_map(|l| {
            let mut parts = l.id.splitn(4, '|').skip(1);
            let (account, day) = (parts.next()?, parts.next()?);
            let cents = parts.next()?.parse::<i64>().ok()?;
            Some(format!("{account} {} on {day}", fmt_cents(cents)))
        })
        .collect();
    if !spans.is_empty() {
        out.push_str(&format!(
            "{} statement corrections (memo \"{SPAN_MEMO}\"), on the last day of a month the bank never issued or on a statement day of an account with statements and no rows, make MoneyWiz match the statements: {}.\n",
            spans.len(),
            spans.join(", ")
        ));
    }
    if !balance.is_empty() {
        out.push_str(&format!(
            "{} balance corrections (memo \"{BALANCE_MEMO}\"), the day before each period, make MoneyWiz match the bank's balance: {}.\n",
            balance.len(),
            balance.join(", ")
        ));
    }
    if total_fix + total_only > 0 {
        out.push_str(
            "The owner's list of rows to check: out/moneywiz-fixes.md (agents must not open it).\n",
        );
    }
    let conflicts: usize = plan.accounts.iter().map(|a| a.conflicts.len()).sum();
    if conflicts > 0 {
        out.push_str(&format!(
            "{conflicts} conflicts: bank rows that match more than one MoneyWiz row equally well. Nothing is added or fixed for them; pick the right row in out/moneywiz-fixes.md.\n"
        ));
    }
    if !inbox.moneywiz_files.is_empty() {
        out.push_str(&format!(
            "Not compared: {} MoneyWiz export(s) in the inbox. MoneyWiz is what the sync fills, not a bank.\n",
            inbox.moneywiz_files.len()
        ));
    }
    if waiting > 0 {
        out.push_str(&format!(
            "{waiting} links were sent today already and are not sent again until tomorrow.\n"
        ));
    }
    if !gone.is_empty() {
        out.push_str(&format!(
            "{} links were sent on an earlier day, but MoneyWiz does not hold them now (deleted or changed there?). They are not sent again; see out/moneywiz-fixes.md. To send them again, run `bin/cashcast moneywiz sync --resend`.\n",
            gone.len()
        ));
    }
    let to_categorize = uncategorized(&store, &plan);
    if to_categorize.is_empty() {
        out.push_str("Categories: every synced row has one.\n");
    } else {
        out.push_str(&format!(
            "Categories to fix: {} synced rows have no category ({}). Set them in MoneyWiz; the list is in out/moneywiz-fixes.md.\n",
            to_categorize.len(),
            guess_counts(&to_categorize)
        ));
    }
    if apply {
        out.push_str(&format!("\nSent {sent_now} links to MoneyWiz.\n"));
        if let Some((saved, total, blocked)) = confirmed {
            out.push_str(&format!("MoneyWiz saved {saved} of {total}.\n"));
            if let Some(n) = blocked {
                out.push_str(&format!(
                    "Stopped: MoneyWiz has saved none of the last {n} links yet. It may show a dialog (a negative-balance alert, for example), or be slow in the background. Close any dialog, keep MoneyWiz in front a minute, then check with `bin/cashcast moneywiz sync --dry-run`. Run with `--resend` only if those rows are still missing, and not right away (MoneyWiz may still save them). Note: `--resend` also sends again rows you deleted in MoneyWiz.\n"
                ));
            } else if saved < total {
                out.push_str("Some are not in the database yet. Keep MoneyWiz open a minute and run `bin/cashcast moneywiz sync --dry-run` to check.\n");
            }
        }
    } else {
        out.push_str("\nDry run: nothing was sent. Run `bin/cashcast moneywiz sync` to apply.\n");
    }

    // The ledger: every bank row's status and dates, and this run.
    let statuses = crate::moneywiz_ledger::statuses(&sent, inbox, &plan, &held, &sent_rows);
    ledger.update(&statuses, today);
    let mut accounts = serde_json::Map::new();
    for ap in &plan.accounts {
        let name = store
            .account(ap.mw)
            .map(|a| a.name.clone())
            .unwrap_or_default();
        accounts.insert(
            name,
            serde_json::json!({
                "bank_rows": ap.bank_rows,
                "matched": ap.matched,
                "fix": ap.fix.len(),
                "add": ap.add.len(),
                "conflicts": ap.conflicts.len(),
                "only_in_moneywiz": ap.only_in_moneywiz.len(),
                "from": ap.from.map(|d| d.to_string()),
                "to": ap.to.map(|d| d.to_string()),
                "held": held.get(&ap.mw),
            }),
        );
    }
    ledger.add_run(serde_json::json!({
        "at": chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
        "day": today.to_string(),
        "apply": apply,
        "sent": sent_now,
        "accounts": accounts,
    }));
    if apply {
        // Keep the windows of held accounts: nothing was sent there yet.
        let mut kept = Vec::new();
        for w in ledger.recheck.drain(..) {
            match &w.account {
                Some(a) if held_exports.contains(a.as_str()) => kept.push(w),
                Some(_) => {}
                None => kept.extend(held_exports.iter().map(|e| crate::moneywiz_ledger::Window {
                    account: Some(e.to_string()),
                    ..w.clone()
                })),
            }
        }
        ledger.recheck = kept;
    }
    // A dry run after an apply must look again: MoneyWiz changed.
    ledger.inputs = if apply { String::new() } else { inputs };
    if !held.is_empty() {
        out.push_str(&format!(
            "\nHeld ({held_links} links not sent): the plan for these accounts looks wrong, so nothing changes there until it is fixed.\n"
        ));
        for ap in &plan.accounts {
            if let Some(r) = held.get(&ap.mw) {
                let name = store.account(ap.mw).map(|a| a.name.as_str()).unwrap_or("");
                out.push_str(&format!("- {name}: {r}\n"));
            }
        }
        // A transfer with one side in a held account waits with it.
        let mut along: BTreeMap<&str, usize> = BTreeMap::new();
        for l in links.iter().filter(|l| is_held(l)) {
            for &i in &l.rows {
                let a = inbox.txns[i].account.as_str();
                if !held_exports.contains(a) {
                    *along.entry(a).or_default() += 1;
                }
            }
        }
        if !along.is_empty() {
            let list: Vec<String> = along.iter().map(|(a, n)| format!("{a} ({n})")).collect();
            out.push_str(&format!(
                "- Rows of other accounts in a transfer with a held account wait too: {}.\n",
                list.join(", ")
            ));
        }
    }
    let rows = ledger.rows.len();
    out.push_str(&format!(
        "Ledger: {rows} bank rows tracked in data/{} (status and the days each was first seen, checked and changed).\n",
        crate::moneywiz_ledger::LEDGER_FILE
    ));
    ledger.write(&data)?;
    crate::write_private(&data.join(crate::moneywiz_ledger::REPORT_FILE), &out)?;
    Ok(SyncResult {
        report: out,
        fixes_md: render_fixes(&store, inbox, &plan, &gone),
        sent: sent_now,
    })
}

/// MoneyWiz rows in the synced accounts' windows with no category (transfers
/// excluded): the owner's category fixes.
/// (rows with a category, rows that need one) in the compared windows.
pub fn category_coverage(store: &Store, plan: &Plan) -> (usize, usize) {
    let mut out = (0, 0);
    for ap in &plan.accounts {
        let (Some(from), Some(to), None) = (ap.from, ap.to, &ap.note) else {
            continue;
        };
        for t in store.txns.iter().filter(|t| t.account == ap.mw) {
            if t.date < from
                || t.date > to
                || t.cents == 0
                || !t.is_cash()
                || t.is_correction()
                || t.other_account.is_some()
            {
                continue;
            }
            out.1 += 1;
            out.0 += usize::from(!t.category.is_empty());
        }
    }
    out
}

pub fn uncategorized<'a>(store: &'a Store, plan: &Plan) -> Vec<(&'a MwTxn, i64)> {
    let mut rows = Vec::new();
    for ap in &plan.accounts {
        // Only accounts the sync compared: a note means it skipped this one.
        let (Some(from), Some(to), None) = (ap.from, ap.to, &ap.note) else {
            continue;
        };
        for t in store.txns.iter().filter(|t| t.account == ap.mw) {
            let inside = t.date >= from && t.date <= to;
            // Zero rows, cashcast's own corrections and non-cash rows need
            // no category.
            let needs = t.cents != 0 && t.is_cash() && !t.is_correction();
            if inside && needs && t.category.is_empty() && t.other_account.is_none() {
                rows.push((t, ap.mw));
            }
        }
    }
    rows.sort_by_key(|(t, _)| (t.date, t.pk));
    rows
}

/// "Groceries ×2, no guess ×1": counts by the engine's guess, most first.
fn guess_counts(rows: &[(&MwTxn, i64)]) -> String {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for (t, _) in rows {
        let g = guessed_category(t).unwrap_or("no guess").to_string();
        match counts.iter_mut().find(|(k, _)| *k == g) {
            Some(c) => c.1 += 1,
            None => counts.push((g, 1)),
        }
    }
    counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    counts
        .iter()
        .map(|(k, n)| format!("{k} ×{n}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Re-reads the database until MoneyWiz has saved the links, or time runs out.
/// Returns (saved, sent).
fn confirm(
    db: &Path,
    inbox: &Inbox,
    cfg: &crate::config::Config,
    home: &Path,
    sent: &HashSet<String>,
    mode: &str,
) -> Result<(usize, usize, Vec<Link>), String> {
    let total = sent.len();
    let wait = std::env::var("CASHCAST_MONEYWIZ_WAIT_S")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(30u64);
    let start = std::time::Instant::now();
    loop {
        let store = open(db)?;
        let mut plan = plan(&store, inbox, cfg.moneywiz.as_ref())?;
        // The same trades as the sent plan, so balance link ids match.
        add_pending_trades(&mut plan, &store, inbox, cfg, home);
        let missing = links_for(&store, inbox, &plan, mode);
        let left = missing.iter().filter(|l| sent.contains(&l.id)).count();
        if left == 0 || start.elapsed().as_secs() >= wait {
            return Ok((total.saturating_sub(left), total, missing));
        }
        std::thread::sleep(Duration::from_millis(1000));
    }
}

fn render_fixes(store: &Store, inbox: &Inbox, plan: &Plan, gone: &[&Link]) -> String {
    let amounts = corrected(store);
    let mut out = String::from(
        "# MoneyWiz: rows to check\n\nPrivate: for the owner only. Agents must not open this file.\n\n## Amounts that differ from the bank\n\n| Date | Account | MoneyWiz | MoneyWiz amount | Bank | Bank amount |\n|---|---|---|---|---|---|\n",
    );
    for ap in &plan.accounts {
        let a = store.account(ap.mw).expect("linked account exists");
        for &(pk, i) in &ap.fix {
            let m = store.txns.iter().find(|t| t.pk == pk).expect("row exists");
            let b = &inbox.txns[i];
            out.push_str(&format!(
                "| {} | {} | {} | {} | {} | {} |\n",
                m.date,
                a.name,
                cell(&m.text),
                fmt_cents(amounts[&pk]),
                cell(&b.text),
                fmt_cents(b.cents)
            ));
        }
    }
    out.push_str("\n## In MoneyWiz, not at the bank (a duplicate, or not posted yet)\n\n| Date | Account | MoneyWiz | Amount |\n|---|---|---|---|\n");
    for ap in &plan.accounts {
        let a = store.account(ap.mw).expect("linked account exists");
        for pk in &ap.only_in_moneywiz {
            let m = store.txns.iter().find(|t| t.pk == *pk).expect("row exists");
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                m.date,
                a.name,
                cell(&m.text),
                fmt_cents(amounts[pk])
            ));
        }
    }
    out.push_str("\n## Conflicts: a bank row matches more than one MoneyWiz row\n\nNothing was added or fixed for these. Fix the right MoneyWiz row by hand (or delete a duplicate), then sync again.\n\n| Account | Bank rows | MoneyWiz rows |\n|---|---|---|\n");
    for ap in &plan.accounts {
        let a = store.account(ap.mw).expect("linked account exists");
        for c in &ap.conflicts {
            let bank: Vec<String> = c
                .rows
                .iter()
                .map(|&i| {
                    let b = &inbox.txns[i];
                    format!("{} {} {}", b.date, cell(&b.text), fmt_cents(b.cents))
                })
                .collect();
            let mw: Vec<String> = c
                .candidates
                .iter()
                .filter_map(|pk| store.txns.iter().find(|t| t.pk == *pk))
                .map(|m| format!("{} {} {}", m.date, cell(&m.text), fmt_cents(amounts[&m.pk])))
                .collect();
            out.push_str(&format!(
                "| {} | {} | {} |\n",
                a.name,
                bank.join("; "),
                mw.join("; ")
            ));
        }
    }
    out.push_str("\n## No category yet\n\nSet a category in MoneyWiz. The guess is cashcast's; it changes nothing.\n\n| Date | Account | MoneyWiz | Amount | Guess |\n|---|---|---|---|---|\n");
    for (t, acct) in uncategorized(store, plan) {
        let a = store.account(acct).expect("linked account exists");
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            t.date,
            a.name,
            cell(&t.text),
            fmt_cents(amounts.get(&t.pk).copied().unwrap_or(t.cents)),
            guessed_category(t).unwrap_or("")
        ));
    }
    out.push_str("\n## Sent before, not in MoneyWiz now (deleted or changed there?)\n\nNot sent again. If you deleted them on purpose, nothing to do. To send them again: `bin/cashcast moneywiz sync --resend`.\n\n| Kind | Date | Bank row | Amount |\n|---|---|---|---|\n");
    for l in gone {
        for &i in &l.rows {
            let b = &inbox.txns[i];
            out.push_str(&format!(
                "| {} | {} | {} | {} |\n",
                l.kind,
                b.date,
                cell(&b.text),
                fmt_cents(b.cents)
            ));
        }
        if l.rows.is_empty() {
            out.push_str(&format!("| {} | | | |\n", l.kind));
        }
    }
    out
}

fn cell(text: &str) -> String {
    clean_text(text).replace('|', "/")
}

// --- MoneyWiz as an import source -----------------------------------------

/// The MoneyWiz accounts that no export follows (cash, for example), as one
/// export for `import`. None when there is no `[moneywiz]` section, it says
/// `import = false`, or the inbox already holds a MoneyWiz CSV.
pub fn import_source(cfg: &Config, files: &mut Vec<Export>) -> Option<Result<Export, String>> {
    let mw = cfg.moneywiz.as_ref()?;
    if mw.import == Some(false) {
        return None;
    }
    if files.iter().any(|f| f.format == "MoneyWiz CSV") {
        return fresher_than_csv(cfg, mw, files).map(Ok);
    }
    Some(find_db(Some(mw)).and_then(|db| open(&db)).map(|store| {
        let mut accounts: Vec<String> = files
            .iter()
            .flat_map(|f| f.txns.iter().map(|t| t.account.clone()))
            .collect();
        accounts.sort();
        accounts.dedup();
        let links = links(&store, Some(mw), &accounts);
        // Only cash: a bank or card account here usually has its own export
        // under another name, and importing both would count it twice.
        to_export(&store, mw, |a| {
            !links.contains_key(&a.pk) && a.kind == "CashAccount"
        })
    }))
}

/// A MoneyWiz CSV export is a snapshot: once the database holds newer rows,
/// the CSV would stop the forecast at its last day (2026-12-06). Then the
/// database replaces it, for the same accounts plus those the forecast's
/// `[accounts]` names (not excluded): an account renamed in MoneyWiz after
/// the export keeps its rows. With no readable database, or one no newer
/// than the CSV, the CSV stays.
fn fresher_than_csv(cfg: &Config, mw: &MoneyWiz, files: &mut Vec<Export>) -> Option<Export> {
    let store = find_db(Some(mw)).and_then(|db| open(&db)).ok()?;
    let csv = || files.iter().filter(|f| f.format == "MoneyWiz CSV");
    let csv_last = csv().flat_map(|f| f.txns.iter().map(|t| t.date)).max()?;
    let named = cfg
        .accounts
        .iter()
        .filter(|(_, class)| class.as_str() != "excluded")
        .map(|(name, _)| name.clone());
    let accounts: HashSet<String> = csv()
        .flat_map(|f| f.txns.iter().map(|t| t.account.clone()))
        .chain(named)
        .collect();
    let db_last = store
        .txns
        .iter()
        .filter(|t| {
            store
                .account(t.account)
                .is_some_and(|a| accounts.contains(&a.name))
        })
        .map(|t| t.date)
        .max()?;
    if db_last <= csv_last {
        mark_csv_gifts(files, &store, mw);
        return None;
    }
    files.retain(|f| f.format != "MoneyWiz CSV");
    Some(to_export(&store, mw, |a| accounts.contains(&a.name)))
}

/// The fingerprint of the inbox row `to_export` makes from a MoneyWiz row:
/// the row's identity in the import (`leftover_report` joins on it).
fn mw_fingerprint(pk: i64) -> u64 {
    let mut h = DefaultHasher::new();
    ("moneywiz", pk).hash(&mut h);
    h.finish()
}

/// Exact owner-confirmed gifts in this read of MoneyWiz, keyed by deposit.
/// Reports apply a decision from its confirmation day. A link on a withdrawal
/// is never evidence that the withdrawal went to the same destination.
pub(crate) fn confirmed_investment_gifts(
    store: &Store,
    cfg: Option<&MoneyWiz>,
) -> HashMap<i64, NaiveDate> {
    confirmed_gift_pairs(store, cfg)
        .into_iter()
        .map(|(deposit, _, day)| (deposit, day))
        .collect()
}

/// Keep the exact linked withdrawal for review. An equal amount elsewhere
/// cannot identify the destination of a withdrawal with a broken link.
fn confirmed_gift_pairs(store: &Store, cfg: Option<&MoneyWiz>) -> Vec<(i64, i64, NaiveDate)> {
    let Some(mw) = cfg.filter(|m| !m.investment_gifts.is_empty()) else {
        return Vec::new();
    };
    let Ok(links) = find_db(cfg).and_then(|db| transfer_links(&db, store)) else {
        return Vec::new();
    };
    gifts_with_links(store, mw, &links)
        .into_iter()
        .filter_map(|(pk, day)| match links.get(&pk) {
            Some(LinkState::To(debit)) => Some((pk, *debit, day)),
            _ => None,
        })
        .collect()
}

pub(crate) fn gifts_with_links(
    store: &Store,
    cfg: &MoneyWiz,
    links: &HashMap<i64, LinkState>,
) -> HashMap<i64, NaiveDate> {
    let mut gifts = HashMap::new();
    if cfg.investment_gifts.is_empty() {
        return gifts;
    }
    let amounts = corrected(store);
    let clean = |t: &MwTxn| {
        !t.pending
            && !t.split
            && !t.fixed_amount
            && !t.is_correction()
            && !store.txns.iter().any(|r| r.fixes() == Some(t.pk))
    };
    let only_link = |pk| links.values().filter(|l| **l == LinkState::To(pk)).count() == 1;
    let account = |name: &str| {
        let mut matches = store.accounts.iter().filter(|a| a.name == name);
        let a = matches.next()?;
        (!name.trim().is_empty() && a.currency == "CAD" && matches.next().is_none()).then_some(a.pk)
    };
    for gift in &cfg.investment_gifts {
        let (Some(to), Some(from), Ok(day), Ok(confirmed)) = (
            account(&gift.account),
            account(&gift.prior_account),
            gift.date.parse::<NaiveDate>(),
            gift.confirmed_on.parse::<NaiveDate>(),
        ) else {
            continue;
        };
        if !gift.owner_confirmed
            || to == from
            || gift.currency != "CAD"
            || gift.cents <= 0
            || confirmed < day
            || day.to_string() != gift.date
            || confirmed.to_string() != gift.confirmed_on
            || cfg.not_tracked.contains_key(&gift.account)
            || cfg
                .investment_gifts
                .iter()
                .filter(|g| {
                    g.account == gift.account && g.date == gift.date && g.cents == gift.cents
                })
                .count()
                != 1
        {
            continue;
        }
        let mut rows = store.txns.iter().filter(|t| {
            t.account == to
                && t.date == day
                && (t.cents == gift.cents || amounts.get(&t.pk) == Some(&gift.cents))
        });
        if let Some(t) = rows.next()
            && rows.next().is_none()
            && t.entity == "TransferDepositTransaction"
            && t.other_account == Some(from)
            && clean(t)
            && let Some(LinkState::To(pk)) = links.get(&t.pk)
            && links.get(pk) == Some(&LinkState::To(t.pk))
            && only_link(t.pk)
            && only_link(*pk)
            && let Some(debit) = store.txns.iter().find(|d| d.pk == *pk)
            && debit.entity == "TransferWithdrawTransaction"
            && debit.account == from
            && debit.other_account == Some(to)
            && debit.cents < 0
            && debit.cents != -gift.cents
            && clean(debit)
        {
            gifts.insert(t.pk, confirmed);
        }
    }
    gifts
}

/// Keep a current CSV. Carry the decision over only if a single CSV row
/// agrees with the proven database deposit and its prior account.
fn mark_csv_gifts(files: &mut [Export], store: &Store, mw: &MoneyWiz) {
    for (pk, debit, confirmed) in confirmed_gift_pairs(store, Some(mw)) {
        let Some(t) = store.txns.iter().find(|t| t.pk == pk) else {
            continue;
        };
        let (Some(to), Some(from)) = (
            store.account(t.account),
            t.other_account.and_then(|id| store.account(id)),
        ) else {
            continue;
        };
        let mut matches = files
            .iter_mut()
            .filter(|f| f.format == "MoneyWiz CSV")
            .flat_map(|f| f.txns.iter_mut())
            .filter(|r| r.account == to.name && r.date == t.date && r.cents == t.cents);
        if let Some(row) = matches.next()
            && matches.next().is_none()
            && row.transfer == from.name
            && row.currency == "CAD"
        {
            row.hint = text::Hint::ConfirmedInvestmentGift(confirmed);
            if let Some(d) = store.txns.iter().find(|t| t.pk == debit) {
                for r in files.iter_mut().filter(|f| f.format == "MoneyWiz CSV")
                    .flat_map(|f| f.txns.iter_mut())
                    .filter(|r| r.account == from.name && r.transfer == to.name
                        && r.date == d.date && r.cents == d.cents && r.currency == "CAD")
                {
                    r.hint = text::Hint::GiftLinkedWithdrawal(confirmed);
                }
            }
        }
    }
}

fn to_export(store: &Store, mw: &MoneyWiz, include: impl Fn(&Account) -> bool) -> Export {
    let mut gifts = HashMap::new();
    for (deposit, debit, day) in confirmed_gift_pairs(store, Some(mw)) {
        gifts.insert(deposit, text::Hint::ConfirmedInvestmentGift(day));
        gifts.insert(debit, text::Hint::GiftLinkedWithdrawal(day));
    }
    let mut export = Export::empty("MoneyWiz database", "MoneyWiz database");
    let keep: HashMap<i64, &Account> = store
        .accounts
        .iter()
        .filter(|a| include(a))
        .map(|a| (a.pk, a))
        .collect();
    // Exclude both the adjustment and any offset from an earlier sync.
    // The closing balance below still uses the complete ledger.
    let adjustments: HashSet<_> = store
        .txns
        .iter()
        .filter(|t| t.is_balance_adjustment())
        .map(|t| t.pk)
        .collect();
    for t in &store.txns {
        if t.is_balance_adjustment() || t.fixes().is_some_and(|pk| adjustments.contains(&pk)) {
            continue;
        }
        let Some(a) = keep.get(&t.account) else {
            continue;
        };
        let derived = text::derive(&t.text, t.cents);
        let transfer = t
            .other_account
            .and_then(|o| store.account(o))
            .map(|o| o.name.clone())
            .unwrap_or_default();
        let mut category = t.category.clone();
        if category.is_empty()
            && transfer.is_empty()
            && let Some(guess) = derived.category
        {
            category = vec![guess.to_string()];
        }
        export.txns.push(Txn {
            file: 0,
            account: a.name.clone(),
            transfer,
            category_from_file: !t.category.is_empty(),
            category,
            hint: if let Some(&hint) = gifts.get(&t.pk) {
                hint
            } else if t.other_account.is_none() && crate::moneywiz_history::outside_investment(t) {
                crate::text::Hint::OutsideInvestment
            } else {
                derived.hint
            },
            payee_key: derived.payee_key,
            date: t.date,
            cents: t.cents,
            currency: a.currency.clone(),
            fingerprint: mw_fingerprint(t.pk),
            proof: 0,
            text: t.text.clone(),
        });
    }
    for a in keep.values() {
        export.balances.insert(
            a.name.clone(),
            Balance {
                cents: store.balance(a.pk),
                as_of: None,
                source: "MoneyWiz balance",
            },
        );
        // Only MoneyWiz's bank and card types say what an account is: a
        // wallet or a broker account goes by its name and `[accounts]`.
        let kind = match a.kind.as_str() {
            _ if a.is_card() => Some(AccountKind::Card),
            "BankChequeAccount" | "BankSavingAccount" => Some(AccountKind::Bank),
            _ => None,
        };
        if let Some(kind) = kind {
            export.account_kinds.insert(a.name.clone(), kind);
        }
    }
    export.notes.push(format!(
        "{} MoneyWiz accounts recorded by hand, read from the MoneyWiz database",
        keep.len()
    ));
    export
}

#[cfg(test)]
mod tests {
    #[test]
    fn held_statement_correction_stays_out_of_the_ready_batch() {
        let held = HashSet::from(["CANARY"]);
        let inbox = Inbox::merge(vec![], vec![]);
        let links = [Link {
            correction: Some(("CANARY".into(), NaiveDate::from_ymd_opt(2026,1,1).unwrap(), 10)),
            url: String::new(),
            rows: vec![],
            kind: "span",
            id: "span|CANARY|day|amount".into(),
        }];
        let filter = hold_filter(&held, &inbox, &links);
        assert!(filter(&links[0]));
    }
    /// A rebuilt engine (same size, new time) misses the sync report cache.
    #[test]
    fn a_rebuilt_engine_changes_the_build_stamp() {
        let f = std::env::temp_dir().join(format!("cashcast-stamp-{}", std::process::id()));
        std::fs::write(&f, "engine").unwrap();
        let old = std::time::SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let file = std::fs::File::options().write(true).open(&f).unwrap();
        file.set_modified(old).unwrap();
        let before = build_stamp(&f);
        file.set_modified(old + Duration::from_secs(60)).unwrap();
        assert_ne!(build_stamp(&f), before);
        assert!(build_stamp(&f.with_extension("gone")).is_empty());
        let _ = std::fs::remove_file(&f);
    }

    /// A new download that repeats rows an older file already holds still
    /// counts as the account's newest download: the duplicate check keeps the
    /// older copy of each row, so the download day comes from every file
    /// that held the account's rows.
    #[test]
    fn a_repeat_download_refreshes_the_download_day() {
        let dir = std::env::temp_dir().join(format!("cashcast-saved-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let day = |m, d| NaiveDate::from_ymd_opt(2026, m, d).unwrap();
        let file = |name: &str, saved: NaiveDate| {
            let mut e = Export::empty(name, "canary-format");
            e.txns.push(Txn {
                file: 0,
                account: "canary-account".into(),
                transfer: String::new(),
                category: Vec::new(),
                category_from_file: false,
                hint: text::Hint::None,
                payee_key: 0,
                date: day(9, 25),
                cents: -100,
                currency: "CAD".into(),
                fingerprint: 42,
                proof: 0,
                text: "canary-row".into(),
            });
            let path = dir.join(name);
            std::fs::write(&path, "x").unwrap();
            let at = Local
                .from_local_datetime(&saved.and_hms_opt(12, 0, 0).unwrap())
                .unwrap();
            let f = std::fs::File::options().write(true).open(&path).unwrap();
            f.set_modified(at.into()).unwrap();
            e
        };
        let old = file("a-old.csv", day(10, 19));
        let new = file("b-new.csv", day(11, 16));
        let inbox = Inbox::merge(vec![old, new], Vec::new());
        assert_eq!(inbox.txns.len(), 1, "the repeated row is kept once");
        let saved = export_saved(&dir, &inbox, day(11, 16));
        assert_eq!(saved.get("canary-account"), Some(&day(11, 16)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An account only crypto-only formats fill gets the crypto limit; one
    /// a bank file also fills keeps the bank limit.
    #[test]
    fn only_accounts_of_crypto_only_files_are_crypto() {
        let row = |account: &str, fingerprint| Txn {
            file: 0,
            account: account.into(),
            transfer: String::new(),
            category: Vec::new(),
            category_from_file: false,
            hint: text::Hint::None,
            payee_key: 0,
            date: NaiveDate::from_ymd_opt(2026, 10, 5).unwrap(),
            cents: -100,
            currency: "CAD".into(),
            fingerprint,
            proof: 0,
            text: "canary-crypto".into(),
        };
        let mut coins = Export::empty("coins.csv", "canary-coin-csv");
        coins.txns = vec![row("Canary Coins", 1), row("Canary Mixed", 2)];
        let mut bank = Export::empty("bank.csv", "canary-bank-csv");
        bank.txns = vec![row("Canary Mixed", 3), row("Canary Bank", 4)];
        let inbox = Inbox::merge(vec![coins, bank], Vec::new());
        let crypto = accounts_only(&inbox, &["canary-coin-csv".to_string()]);
        assert_eq!(
            crypto.into_iter().collect::<Vec<_>>(),
            vec!["Canary Coins".to_string()]
        );
    }

    #[test]
    fn an_export_is_old_only_when_its_rows_and_its_download_are() {
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        let today = d(11, 16);
        // No activity since Nov 3, downloaded today: current.
        assert!(!export_old(
            Some(d(11, 3)),
            Some(d(11, 16)),
            today,
            false,
            7
        ));
        // Old rows and an old download: refresh it.
        assert!(export_old(Some(d(11, 3)), Some(d(11, 8)), today, false, 7));
        // No download date known: the rows decide, as before.
        assert!(export_old(Some(d(11, 3)), None, today, false, 7));
        assert!(!export_old(Some(d(11, 12)), None, today, false, 7));
        assert!(export_old(None, None, today, false, 7));
        // An emptied account read from statements only: never old.
        assert!(!export_old(None, Some(d(11, 1)), today, true, 7));
        // The owner's limit decides: 7 days old passes 7 and fails 6.
        assert!(!export_old(Some(d(11, 9)), Some(d(11, 9)), today, false, 7));
        assert!(export_old(Some(d(11, 9)), Some(d(11, 9)), today, false, 6));
        assert!(!export_old(
            Some(d(11, 10)),
            Some(d(11, 10)),
            today,
            false,
            6
        ));
    }

    #[test]
    fn uncategorized_counts_only_compared_windows() {
        let d = |m, day| NaiveDate::from_ymd_opt(2026, m, day).unwrap();
        let row = |pk, account, date, category: &[&str], other| MwTxn {
            pk,
            account,
            entity: "WithdrawTransaction".into(),
            date,
            cents: -100,
            text: "CANARY".into(),
            memo: String::new(),
            category: category.iter().map(|c| c.to_string()).collect(),
            category_kind: None,
            fixed_amount: false,
            split: false,
            other_account: other,
            holding: None,
            gid: String::new(),
            pending: false,
        };
        let store = Store {
            file_name: String::new(),
            layout: String::new(),
            accounts: Vec::new(),
            txns: vec![
                row(1, 1, d(9, 10), &[], None),       // counted
                row(2, 1, d(9, 11), &["Food"], None), // has a category
                row(3, 1, d(9, 12), &[], Some(2)),    // a transfer
                row(4, 1, d(1, 5), &[], None),        // before the window
                row(5, 2, d(9, 10), &[], None),       // account with no bank rows
                row(6, 3, d(9, 10), &[], None),       // skipped (currency)
            ],
            trades: HashMap::new(),
            categories: Vec::new(),
            category_types: HashMap::new(),
            category_nodes: Default::default(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            holdings: Vec::new(),
        };
        let window = |mw, note: Option<&str>, w: bool| AccountPlan {
            mw,
            from: w.then(|| d(9, 1)),
            to: w.then(|| d(9, 30)),
            note: note.map(String::from),
            ..Default::default()
        };
        let plan = Plan {
            accounts: vec![
                window(1, None, true),
                window(2, Some("no bank rows in the period"), false),
                window(3, Some("skipped: MoneyWiz uses USD, the export CAD"), true),
            ],
            untouched: Vec::new(),
            unlinked_exports: Vec::new(),
            file_named: Vec::new(),
            gift: HashMap::new(),
            skip_repair: HashSet::new(),
        };
        let pks: Vec<i64> = uncategorized(&store, &plan)
            .iter()
            .map(|(t, _)| t.pk)
            .collect();
        assert_eq!(pks, vec![1]);
    }

    #[test]
    fn snapshot_folders_are_unique_even_within_one_clock_tick() {
        // macOS clocks move in microseconds: two snapshots in one tick once shared a folder,
        // and one test's cleanup deleted the other's copy.
        let root = std::env::temp_dir();
        let names: std::collections::HashSet<_> = (0..1000).map(|_| snapshot_dir(&root)).collect();
        assert_eq!(names.len(), 1000);
    }

    struct SnapshotTestRoot(PathBuf);

    impl SnapshotTestRoot {
        fn new() -> Self {
            let root = snapshot_dir(&std::env::temp_dir()).with_extension("test");
            std::fs::create_dir(&root).unwrap();
            Self(root)
        }
    }

    impl Drop for SnapshotTestRoot {
        fn drop(&mut self) {
            std::fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn snapshot_copy_error_leaves_no_partial_copy() {
        let test = SnapshotTestRoot::new();
        let db = test.0.join("fixture.sqlite");
        let wal = test.0.join("fixture.sqlite-wal");
        let root = test.0.join("copies");
        std::fs::create_dir(&root).unwrap();
        std::fs::write(&db, "CANARY-SNAPSHOT").unwrap();
        std::fs::write(&wal, "CANARY-WAL").unwrap();

        let result = snapshot_in(&db, &root, |from, to| {
            if from == wal {
                assert!(to.with_file_name("fixture.sqlite").is_file());
                std::fs::write(to, "CANARY-PARTIAL-WAL")?;
                return Err(std::io::Error::other("synthetic copy error"));
            }
            std::fs::copy(from, to)
        });
        assert!(matches!(result, Err(error) if error.contains("synthetic copy error")));
        assert_eq!(std::fs::read_dir(&root).unwrap().count(), 0);
    }

    #[cfg(unix)]
    #[test]
    fn snapshot_open_sweeps_only_dead_process_directories() {
        use std::os::unix::fs::symlink;

        let test = SnapshotTestRoot::new();
        let root = test.0.join("copies");
        let target = test.0.join("target");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep"), "CANARY-KEEP").unwrap();

        let mut child = Command::new("sleep").arg("60").spawn().unwrap();
        let pid = child.id();
        let dead = root.join(format!("cashcast-moneywiz-{pid}-1-0"));
        let live = root.join(format!("cashcast-moneywiz-{}-1-0", std::process::id()));
        let link = root.join(format!("cashcast-moneywiz-{pid}-2-0"));
        std::fs::create_dir(&dead).unwrap();
        std::fs::write(dead.join("fixture.sqlite"), "CANARY-SNAPSHOT").unwrap();
        std::fs::create_dir(&live).unwrap();
        symlink(&target, &link).unwrap();
        symlink(&target, dead.join("nested-link")).unwrap();
        assert!(open_in(&test.0.join("missing.sqlite"), &root).is_err());
        let kept_while_running = dead.is_dir();
        child.kill().unwrap();
        child.wait().unwrap();

        assert!(open_in(&test.0.join("missing.sqlite"), &root).is_err());
        assert!(kept_while_running);
        assert!(!dead.exists(), "the dead process's copy survived");
        assert!(live.is_dir());
        assert!(std::fs::symlink_metadata(link).unwrap().is_symlink());
        assert!(target.join("keep").is_file());
    }

    use super::*;

    #[test]
    fn encodes_query_values() {
        assert_eq!(encode("A b/c&d=é"), "A%20b%2Fc%26d%3D%C3%A9");
    }

    #[test]
    fn core_data_dates_count_from_2001() {
        // 2026-01-15 12:00 UTC is a 2026-01-15 date in every time zone from -11 to +11.
        let secs = (NaiveDate::from_ymd_opt(2026, 1, 15)
            .unwrap()
            .and_hms_opt(12, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp()
            - CORE_DATA_EPOCH) as f64;
        assert_eq!(core_data_date(secs), NaiveDate::from_ymd_opt(2026, 1, 15));
    }

    #[test]
    fn similar_needs_a_shared_word() {
        assert!(similar("GROCER CANARY 123", "Grocer"));
        assert!(!similar("GROCER", "PHONE CO"));
        assert!(!similar("", ""));
    }
}
