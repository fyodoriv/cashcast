//! In-place MoneyWiz edits: the plan the Core Data writer applies, and the
//! check that it did (decision 0007).
//!
//! The owner lists edits in `inbox/moneywiz-edits.toml` (agents never open
//! it); `moneywiz edit --fixes` adds the wrong amounts and opening balances
//! the sync found. Each row edit names the row as the owner sees it
//! (account, date, amount, part of the payee) and must match exactly one
//! MoneyWiz row, which the plan then names by its Core Data `GID`. The
//! writer checks the expected amount and date again before it changes
//! anything. Reports hold counts and edit numbers only.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::export::Txn;
use crate::moneywiz::{MwTxn, Plan, Store, corrected};

pub const CONTRACT: u32 = 1;
pub const EDITS_FILE: &str = "moneywiz-edits.toml";
pub const PLAN_FILE: &str = "moneywiz-plan.json";

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct EditsFile {
    #[serde(default)]
    pub row: Vec<RowSpec>,
    #[serde(default)]
    pub category: Vec<CategorySpec>,
    #[serde(default)]
    pub recategorize: Vec<RecategorizeSpec>,
    #[serde(default)]
    pub refund_match: Vec<RefundMatchSpec>,
    /// MoneyWiz pk → the paired bank row's text (`bank_text`). A row the
    /// owner typed under another payee still matches by the bank's name.
    #[serde(skip)]
    pub bank_text: HashMap<i64, String>,
    /// The bank proof a `relink_from` row needs. Empty: every relink is refused.
    #[serde(skip)]
    pub relink_proof: RelinkProof,
}

/// The bank's text for each MoneyWiz row the sync paired one to one.
pub fn bank_text(bank: &[Txn], sync: &Plan) -> HashMap<i64, String> {
    sync.accounts
        .iter()
        .flat_map(|ap| &ap.pairs)
        .filter_map(|&(pk, i)| bank.get(i).map(|b| (pk, b.text.clone())))
        .collect()
}

/// Move every plain row (expense, income, refund) whose payee or memo holds
/// one of `words`, from `since` on, to one category. Transfers stay.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecategorizeSpec {
    /// Case-insensitive parts of the payee, description or memo. May be empty
    /// when a selector below is given: every row the selectors pass then moves.
    #[serde(default)]
    pub words: Vec<String>,
    /// Match each word as a whole word ("vest" no longer matches "invest").
    #[serde(default)]
    pub whole_word: bool,
    /// Only rows in this MoneyWiz account (its name).
    pub account: Option<String>,
    /// Only rows now in this category path, or "none" for rows with none.
    pub from_category: Option<String>,
    /// Only money in ("in") or money out ("out").
    pub sign: Option<String>,
    /// Last day, YYYY-MM-DD (the day itself counts).
    pub until: Option<String>,
    /// Rows holding any of these stay as they are.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// First day, YYYY-MM-DD.
    pub since: String,
    /// A category path, such as "Work/AI", or "none" to clear the category.
    pub set_category: String,
}

/// Refunds filed under an income category (such as "Return") belong in the
/// expense category of the purchase they undo. For each such row, look for
/// the purchase: an earlier outflow within `window_days` that is as large or
/// larger. Payee words decide first; else the same account and the exact
/// amount. When all fitting purchases share one category, the refund moves
/// there. Any other row stays and is counted as "needs a choice".
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefundMatchSpec {
    /// The category the refunds sit in now. Default "Return".
    #[serde(default = "default_refund_from")]
    pub from_category: String,
    /// How many days before the refund the purchase may be. Default 120.
    #[serde(default = "default_refund_window")]
    pub window_days: i64,
    /// First refund day, YYYY-MM-DD. Default: every day.
    pub since: Option<String>,
}

fn default_refund_from() -> String {
    "Return".into()
}

fn default_refund_window() -> i64 {
    120
}

/// What one `[[refund_match]]` rule found. Counts and category names only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefundCount {
    pub rule: usize,
    pub from: String,
    pub rows: usize,
    pub clear: usize,
    /// Fitting purchases sit in more than one category.
    pub several: usize,
    /// No fitting purchase.
    pub none: usize,
    /// Target category → refunds moving there.
    pub targets: Vec<(String, usize)>,
}

/// Rows a bank row equals, and rows the files show to be missing.
#[derive(Default)]
pub struct RelinkProof {
    pub proven: HashSet<i64>,
    pub absent: HashSet<i64>,
}

/// One wrong link to move: all three rows by id, with what each must show.
#[derive(Serialize, Deserialize, Clone)]
pub struct Relink {
    /// The plain deposit that becomes the transfer's deposit side.
    pub gid: String,
    pub expect_amount: f64,
    pub expect_date: String,
    /// The transfer withdrawal that keeps its row and changes its recipient.
    pub sender_gid: String,
    pub sender_expect_amount: f64,
    pub sender_expect_date: String,
    /// The false transfer deposit, which is removed.
    pub false_gid: String,
    pub false_expect_date: String,
    /// The linked deposit is real money of its own, of this other amount. It
    /// stays and only loses the link (`moneywiz_split_link`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_amount: Option<f64>,
}

/// One row to change, as the owner sees it in MoneyWiz.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RowSpec {
    pub account: String,
    pub date: String,
    pub amount: f64,
    /// Part of the payee or description, when the date and amount are not enough.
    pub text: Option<String>,
    pub set_amount: Option<f64>,
    /// A category path, such as "Food/Groceries".
    pub set_category: Option<String>,
    /// The category as its exact path parts, for a name that holds a slash.
    pub set_category_path: Option<Vec<String>>,
    /// "expense" or "income": which of two categories with the same path.
    pub set_category_kind: Option<String>,
    pub set_payee: Option<String>,
    pub set_memo: Option<String>,
    /// A new day, YYYY-MM-DD.
    pub set_date: Option<String>,
    /// Which of several identical rows (same day, amount and text), from 1
    /// in MoneyWiz's own order: one block per row gives each its edit.
    pub nth: Option<usize>,
    /// Remove the row (one the owner decided no bank row backs). Alone: no
    /// `set_*` with it, and never a transfer (its other side would stay).
    #[serde(default)]
    pub delete: bool,
    /// Join this row with its equal and opposite plain row in the named
    /// account (at most `LINK_DAYS` apart) into one real transfer. Alone: no
    /// `set_*` or `delete` with it. No such row: the edit is refused.
    pub transfer_with: Option<String>,
    /// With `transfer_with`: the exact other row (its `GID`). The edit uses
    /// that row or is refused; it never picks another.
    pub other_gid: Option<String>,
    /// Move a wrong transfer link to this row (a plain deposit). Names the
    /// account the money left. Needs `gid` (this row), `other_gid` (the
    /// withdrawal there) and `false_gid` (the deposit it is linked to now,
    /// which goes). Refused without bank proof here and none there.
    pub relink_from: Option<String>,
    /// The exact row, when more than one matches.
    pub gid: Option<String>,
    pub false_gid: Option<String>,
    /// With `delete`: the row this one is a second copy of (the page writes
    /// it). The delete is refused unless the bank files still hold that row
    /// and not this one. A delete written by hand has none.
    pub copy_of: Option<String>,
}

/// The most days apart two plain rows may be and still be one move.
pub const LINK_DAYS: i64 = 4;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CategorySpec {
    pub add: Option<String>,
    pub rename: Option<String>,
    pub to: Option<String>,
    pub delete: Option<String>,
    /// Where rows in a deleted category go.
    pub move_to: Option<String>,
    /// add: "expense" or "income", when the parent's name is both (such as
    /// an expense and an income "Travel"). delete: which of two categories
    /// of one path goes.
    pub kind: Option<String>,
    /// delete by exact parts, for a name that holds a slash.
    pub delete_path: Option<Vec<String>>,
    /// move_to by exact parts.
    pub move_to_path: Option<Vec<String>>,
    /// move_to: "expense" or "income", when two categories share its path.
    pub move_kind: Option<String>,
}

#[derive(Serialize, Deserialize, Default)]
pub struct WriterPlan {
    pub contract: u32,
    pub rows: Vec<RowEdit>,
    pub accounts: Vec<AccountEdit>,
    pub categories: Vec<CategoryOp>,
    /// A category migration's tree after the plan (`moneywiz_categories::fingerprint`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_tree: Option<String>,
    /// Broker trades to add to MoneyWiz investment accounts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trades: Vec<TradeAdd>,
    /// Resolve these only after the broker checks have selected the trades.
    #[serde(skip)]
    pub pending_openings: HashMap<i64, PendingOpening>,
    /// Holdings whose opening shares change (to 0 when the broker file
    /// holds every trade).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holdings: Vec<HoldingEdit>,
    /// Accounts to archive or show again (`edit --account NAME --archived
    /// yes|no`): MoneyWiz drops links sent to an archived account.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub archive: Vec<ArchiveEdit>,
    /// Accounts whose "Include in Net Worth" flag changes (`--net-worth`,
    /// `--accounts-file`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_worth: Vec<NetWorthEdit>,
    /// Rows MoneyWiz shows as pending, to mark cleared (with `fixes`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clear: Vec<ClearEdit>,
    /// Budgets to tick more categories in, or to delete (`budgets --fix`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub budgets: Vec<BudgetEdit>,
    /// Cash accounts to create, out of net worth (`payroll_clearing`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub new_accounts: Vec<NewAccount>,
    /// Plain deposits to turn into transfers from another account.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_transfers: Vec<ToTransfer>,
    /// Wrong transfer links to move to the row the bank proves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relinks: Vec<Relink>,
    /// The edits file's row number per MoneyWiz id: the writer names it when it refuses.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub numbers: BTreeMap<String, usize>,
}

impl WriterPlan {
    /// The ids of every row a planned transfer or moved link uses. No other
    /// rule may change these rows or use them as evidence.
    pub fn transfer_gids(&self) -> impl Iterator<Item = &str> {
        self.to_transfers
            .iter()
            .flat_map(|t| std::iter::once(t.gid.as_str()).chain(t.from_gid.as_deref()))
            .chain(self.relinks.iter().flat_map(|r| {
                [r.gid.as_str(), r.sender_gid.as_str(), r.false_gid.as_str()]
            }))
    }
}

/// A cash account to create, counted out of net worth. Skipped when an
/// account of that name exists.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NewAccount {
    pub name: String,
    pub currency: String,
}

/// A plain deposit that becomes a transfer from the account `from_name`:
/// the same day and amount, so its own account's balance does not change.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ToTransfer {
    pub gid: String,
    pub expect_amount: f64,
    pub expect_date: String,
    pub from_name: String,
    /// The receiving account's name: `verify` looks for the transfer there.
    #[serde(default)]
    pub account_name: String,
    /// The row that becomes the withdrawal side (`GID`), kept with its own
    /// date, payee, description, notes and ids: a one-sided transfer
    /// withdrawal (reused and linked) or a plain withdrawal (rebuilt as a
    /// transfer withdrawal, then deleted by the writer). Absent: the
    /// withdrawal copies the plain deposit. `from_name` names its account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_gid: Option<String>,
    /// The writer's guard for the `from_gid` row: its amount and day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_expect_amount: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_expect_date: Option<String>,
    /// Two currencies: the writer keeps `from_expect_amount` (a, sent) and
    /// `expect_amount` (b, received) and fills MoneyWiz's two-currency fields.
    /// Needs `from_gid`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx: Option<FxLayout>,
}

/// The two-currency transfer layout the owner's own transfers use: a sent in
/// `from_currency`, b received in `to_currency`, `rate` = b / a.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FxLayout {
    pub from_currency: String,
    pub to_currency: String,
    pub from_amount: f64,
    pub to_amount: f64,
    pub rate: f64,
}

/// One budget, found by name: tick these category paths, or delete it.
/// `expect_categories` is how many it ticked when the plan was made.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct BudgetEdit {
    pub name: String,
    pub expect_categories: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tick: Vec<Vec<String>>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delete: bool,
}

/// A pending row to mark cleared (MoneyWiz status 2).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ClearEdit {
    pub entity: String,
    pub gid: String,
}

/// An account's `archived` flag, checked first.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct ArchiveEdit {
    pub gid: String,
    pub expect: bool,
    pub archived: bool,
}

/// An account's "Include in Net Worth" flag, checked first.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct NetWorthEdit {
    pub gid: String,
    pub expect: bool,
    pub net_worth: bool,
}

/// The one MoneyWiz account named `name` that the writer can find, or why
/// there is none: no such account, two of that name, or no Core Data id.
fn one_account<'a>(store: &'a Store, name: &str) -> Result<&'a crate::moneywiz::Account, String> {
    let found: Vec<_> = store
        .accounts
        .iter()
        .filter(|a| a.name == name.trim())
        .collect();
    match found[..] {
        [] => Err(format!("no MoneyWiz account named \"{name}\"")),
        [a] if a.gid.is_empty() => Err(format!("\"{name}\" has no Core Data id")),
        [a] => Ok(a),
        _ => Err(format!(
            "{} MoneyWiz accounts are named \"{name}\"",
            found.len()
        )),
    }
}

/// The change that archives (or shows again) the account `name`, or why
/// there is none: no such account, two of that name, or already so.
pub fn archive_edit(store: &Store, name: &str, archived: bool) -> Result<ArchiveEdit, String> {
    let a = one_account(store, name)?;
    if a.archived == archived {
        return Err(format!(
            "\"{name}\" is already {}",
            if archived { "archived" } else { "shown" }
        ));
    }
    Ok(ArchiveEdit {
        gid: a.gid.clone(),
        expect: a.archived,
        archived,
    })
}

/// The change that counts the account `name` in net worth (or leaves it
/// out), or why there is none: no such account, two of that name, or
/// already so.
pub fn net_worth_edit(store: &Store, name: &str, net_worth: bool) -> Result<NetWorthEdit, String> {
    let a = one_account(store, name)?;
    if a.net_worth == net_worth {
        return Err(format!(
            "\"{name}\" is already {} net worth",
            if net_worth { "in" } else { "out of" }
        ));
    }
    Ok(NetWorthEdit {
        gid: a.gid.clone(),
        expect: a.net_worth,
        net_worth,
    })
}

/// `moneywiz edit --accounts-file PATH`: account flags to set in one write.
#[derive(Deserialize, Default, Debug)]
#[serde(deny_unknown_fields)]
pub struct AccountsFile {
    #[serde(default)]
    pub account: Vec<AccountFlags>,
}

/// One `[[account]]`: its exact MoneyWiz name and the flags it should have.
#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct AccountFlags {
    pub name: String,
    pub net_worth: Option<bool>,
    pub archived: Option<bool>,
}

/// Reads an accounts file. The parse error names the line, not its text.
pub fn load_accounts(path: &Path) -> Result<AccountsFile, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read the accounts file {}: {e}", path.display()))?;
    parse_accounts(&text)
}

/// Parses an accounts file: `[[account]]` tables with `name` and at least
/// one of `net_worth` and `archived` (true or false). Unknown keys fail.
pub fn parse_accounts(text: &str) -> Result<AccountsFile, String> {
    toml::from_str(text).map_err(|e| {
        let line = e
            .span()
            .map(|s| format!(" (line {})", text[..s.start].matches('\n').count() + 1))
            .unwrap_or_default();
        format!(
            "the accounts file is not valid{line}: each [[account]] takes name, and net_worth and archived (true or false); no other keys"
        )
    })
}

/// The flag changes an accounts file asks for. Entries already in the
/// wanted state are counted, not changed. Any bad entry (no such account,
/// two of that name, no Core Data id, a name listed twice, no flag) fails
/// the whole file, so a typo never leaves half the changes out.
pub fn account_flag_edits(
    store: &Store,
    file: &AccountsFile,
) -> Result<(Vec<ArchiveEdit>, Vec<NetWorthEdit>, usize), String> {
    let mut archive = Vec::new();
    let mut net_worth = Vec::new();
    let mut already = 0;
    let mut problems = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (n, e) in file.account.iter().enumerate() {
        let n = n + 1;
        if !seen.insert(e.name.trim().to_string()) {
            problems.push(format!("account #{n}: \"{}\" is listed twice", e.name));
            continue;
        }
        if e.net_worth.is_none() && e.archived.is_none() {
            problems.push(format!("account #{n}: set net_worth or archived"));
            continue;
        }
        let a = match one_account(store, &e.name) {
            Ok(a) => a,
            Err(p) => {
                problems.push(format!("account #{n}: {p}"));
                continue;
            }
        };
        for (want, now) in [(e.net_worth, a.net_worth), (e.archived, a.archived)] {
            if want == Some(now) {
                already += 1;
            }
        }
        if let Some(v) = e.net_worth.filter(|v| *v != a.net_worth) {
            net_worth.push(NetWorthEdit {
                gid: a.gid.clone(),
                expect: a.net_worth,
                net_worth: v,
            });
        }
        if let Some(v) = e.archived.filter(|v| *v != a.archived) {
            archive.push(ArchiveEdit {
                gid: a.gid.clone(),
                expect: a.archived,
                archived: v,
            });
        }
    }
    if problems.is_empty() {
        Ok((archive, net_worth, already))
    } else {
        Err(format!(
            "the accounts file has {} problems; nothing was planned:\n- {}",
            problems.len(),
            problems.join("\n- ")
        ))
    }
}

/// A holding's opening shares (`openningNumberOfShares`) and price per
/// share, each checked first.
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct HoldingEdit {
    pub gid: String,
    pub expect_opening: f64,
    pub opening: f64,
    /// A market price to set, with the price MoneyWiz has now.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub price: Option<f64>,
    #[serde(default)]
    pub expect_price: f64,
    /// A new symbol, so MoneyWiz's own quote is right (`quote_symbol`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symbol: Option<String>,
}

/// A buy or sell row to add, with its holding (made when missing).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TradeAdd {
    pub account_gid: String,
    pub sell: bool,
    pub date: String,
    pub symbol: String,
    pub shares: f64,
    pub price: f64,
    /// Cash moved: below zero for a buy.
    pub amount: f64,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RowEdit {
    pub entity: String,
    pub gid: String,
    pub expect_amount: f64,
    pub expect_date: String,
    pub amount: Option<f64>,
    pub category: Option<Vec<String>>,
    /// The category's type (1 expense, 2 income) when its path is shared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category_kind: Option<i64>,
    pub payee: Option<String>,
    pub memo: Option<String>,
    /// A new day (YYYY-MM-DD), the time of day kept: the bank's day for a
    /// row the owner typed a few days off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    /// Remove the row: a cashcast correction folded into the row it fixed,
    /// or a reconcile row and the offset that cancels it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub delete: bool,
    /// Move the row to this account (its `GID`): `[moneywiz.merge]`. The
    /// other side of a transfer then points at the new account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// With `delete`, on a coin transfer: the other side's account keeps the
    /// coins moving as a plain buy or sell with no cash, and both sides go.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unlink: bool,
}

pub struct PendingOpening {
    day: NaiveDate,
    cents: i64,
    legs: Vec<(NaiveDate, i64)>,
}

impl PendingOpening {
    // Each pending cash leg needs a distinct buy or sell in this account.
    fn covered(&self, trades: &[TradeAdd], gid: &str, day: NaiveDate) -> bool {
        let mut available: Vec<_> = trades.iter().filter(|t| t.account_gid == gid).collect();
        for &(date, amount) in self.legs.iter().filter(|(d, _)| *d <= day) {
            let date = date.to_string();
            let Some(i) = available
                .iter()
                .position(|t| t.date == date && cents(t.amount) == amount)
            else {
                return false;
            };
            available.swap_remove(i);
        }
        true
    }
}

#[derive(Serialize, Deserialize)]
pub struct AccountEdit {
    pub gid: String,
    pub expect_opening: f64,
    pub opening: f64,
}

/// Applied in this order: add, rename, then (after the row edits) delete.
#[derive(Serialize, Deserialize)]
pub struct CategoryOp {
    /// A rename of one particular branch, also checked by path and user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub op: String,
    pub path: Vec<String>,
    pub to: Option<String>,
    pub move_to: Option<Vec<String>>,
    /// add: a top-level category whose settings (income or expense) to copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub like: Option<Vec<String>>,
    /// add: 1 expense or 2 income, to pick between two parents of one name.
    /// delete: which of two categories of one path goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<i64>,
    /// delete: the type of `move_to`, when two categories share its path.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub move_kind: Option<i64>,
}

/// What one `[[recategorize]]` rule matched. Counts and account names only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleCount {
    /// 1-based rule number in the file.
    pub rule: usize,
    pub rows: usize,
    pub accounts: Vec<(String, usize)>,
}

/// `text` holds `word` with no letter or digit right before or after it.
fn has_whole_word(text: &str, word: &str) -> bool {
    text.match_indices(word).any(|(i, m)| {
        let before = text[..i].chars().next_back();
        let after = text[i + m.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

pub struct Resolved {
    pub plan: WriterPlan,
    /// Problems by edit number. No payees, no amounts.
    pub problems: Vec<String>,
    /// Category adds that already exist.
    pub already: usize,
    /// Row edits MoneyWiz already shows (a second run plans nothing for them).
    pub rows_already: usize,
    /// Transfers between linked accounts that sit in MoneyWiz as plain rows:
    /// those rows go, and the next sync adds each pair as one transfer.
    pub transfers: usize,
    /// Per `[[recategorize]]` word: rows it matched. Counts only.
    pub matched: Vec<(String, usize)>,
    /// Per `[[recategorize]]` rule: rows matched and the accounts they sit in.
    pub rules: Vec<RuleCount>,
    /// Per `[[refund_match]]` rule: how many refunds found their purchase.
    pub refunds: Vec<RefundCount>,
    /// Account flags (net worth, archived) already as asked.
    pub flags_already: usize,
}

pub fn load(path: &Path) -> Result<EditsFile, String> {
    if !path.exists() {
        return Ok(EditsFile::default());
    }
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("cannot read {EDITS_FILE}: {e}"))?;
    parse_edits(&text)
}

/// A card-only run may not hide an owner's staged instructions, including
/// when another edits file has been selected.
pub fn check_no_pending_edits(inbox: &Path) -> Result<(), String> {
    if std::env::var_os("CASHCAST_MONEYWIZ_EDITS").is_some() {
        return Err("Card payments cannot use an alternate edits file.".into());
    }
    let path = inbox.join(EDITS_FILE);
    match std::fs::read_to_string(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Ok(text) if text.parse::<toml::Table>().is_ok_and(|t| t.is_empty()) => Ok(()),
        _ => Err("Review the pending edits before repairing card payments.".into()),
    }
}

/// A short name for the exact contents of the edits and accounts files.
fn digest(edits: Option<&str>, accounts: Option<&str>) -> String {
    let mut h = DefaultHasher::new();
    (edits, accounts).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// The digest of the files as they are now. A missing file is not an empty one.
pub fn file_digest(edits: &Path, accounts: Option<&Path>) -> String {
    let text = |p: &Path| std::fs::read_to_string(p).ok();
    digest(text(edits).as_deref(), accounts.and_then(text).as_deref())
}

/// Reads both files once and refuses them unless they are the previewed ones,
/// so what is parsed is exactly what was checked.
pub fn load_previewed(
    edits: &Path,
    accounts: Option<&Path>,
    expect: &str,
) -> Result<(EditsFile, Option<AccountsFile>), String> {
    let text = |p: &Path| std::fs::read_to_string(p).ok();
    let (rows, flags) = (text(edits), accounts.and_then(text));
    if digest(rows.as_deref(), flags.as_deref()) != expect {
        return Err(
            "the edits file is not the one you previewed: nothing was changed. Preview the changes again."
                .into(),
        );
    }
    let file = rows.map_or_else(|| Ok(EditsFile::default()), |t| parse_edits(&t))?;
    Ok((file, flags.map(|t| parse_accounts(&t)).transpose()?))
}

fn parse_edits(text: &str) -> Result<EditsFile, String> {
    // The parse error can quote a line of the file, so it is not shown.
    toml::from_str(text).map_err(|_| {
        format!("{EDITS_FILE} is not valid: each [[row]] needs account, date, amount and a set_ field; each [[category]] one of add, rename (with to) or delete")
    })
}

/// MoneyWiz's category type: 1 expense, 2 income.
fn kind_code(text: Option<&str>) -> Option<i64> {
    match text {
        Some("expense") => Some(1),
        Some("income") => Some(2),
        _ => None,
    }
}

fn split_path(text: &str) -> Vec<String> {
    text.split('/')
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .collect()
}

pub(crate) fn dollars(cents: i64) -> f64 {
    cents as f64 / 100.0
}

fn cents(x: f64) -> i64 {
    (x * 100.0).round() as i64
}

/// The plan for the writer: the owner's edits, plus with `fixes` the wrong
/// amounts and opening balances one sync found.
/// The value `by_gid` holds for a row a transfer pick uses: the row is taken, but no
/// `plan.rows` entry belongs to it, so it is never an index.
const IN_TRANSFER: usize = usize::MAX;

/// Accounts a link must not name: the owner does not track them, they are gift accounts,
/// or MoneyWiz leaves them out of net worth and the owner did not choose to count them. A
/// transfer there would be spending that the page calls "neither income nor spending".
pub fn link_blocked(store: &Store, cfg: Option<&crate::config::MoneyWiz>) -> HashSet<i64> {
    let Some(c) = cfg else {
        return store
            .accounts
            .iter()
            .filter(|a| !a.net_worth)
            .map(|a| a.pk)
            .collect();
    };
    store
        .accounts
        .iter()
        .filter(|a| {
            c.not_tracked.contains_key(&a.name)
                || c.gift_accounts.contains_key(&a.name)
                || (!a.net_worth && !c.accepted_accounts.contains_key(&a.name))
        })
        .map(|a| a.pk)
        .collect()
}

pub fn resolve(store: &Store, file: &EditsFile, fixes: Option<(&[Txn], &Plan)>) -> Resolved {
    resolve_with(store, file, fixes, &HashSet::new())
}

/// `resolve`, refusing a link whose accounts are in `blocked` (`link_blocked`).
pub fn resolve_with(
    store: &Store,
    file: &EditsFile,
    fixes: Option<(&[Txn], &Plan)>,
    blocked: &HashSet<i64>,
) -> Resolved {
    resolve_full(store, file, fixes, blocked, &HashSet::new())
}

/// `resolve_with`, and the accounts whose rows are no evidence for a refund
/// match (untracked and gift accounts, `moneywiz_refund_fix::no_evidence_accounts`).
pub fn resolve_full(
    store: &Store,
    file: &EditsFile,
    fixes: Option<(&[Txn], &Plan)>,
    blocked: &HashSet<i64>,
    no_evidence: &HashSet<i64>,
) -> Resolved {
    let mut problems = Vec::new();
    let mut plan = WriterPlan {
        contract: CONTRACT,
        ..Default::default()
    };
    let mut already = 0;
    let mut rows_already = 0;

    // Compare whole display paths too. A slash inside a name can look like a subcategory.
    let collides =
        |paths: &BTreeSet<Vec<String>>, path: &[String], except: Option<&Vec<String>>| {
            let key = crate::moneywiz_categories::category_key(&path.join("/"));
            paths.iter().any(|other| {
                Some(other) != except
                    && crate::moneywiz_categories::category_key(&other.join("/")) == key
            })
        };
    // Categories first: rows may use a category added or renamed here.
    let mut paths: BTreeSet<Vec<String>> = store.categories.iter().cloned().collect();
    let mut deletes = Vec::new();
    for (n, spec) in file.category.iter().enumerate() {
        let n = n + 1;
        // A delete names its category by text or by exact parts.
        let delete = spec
            .delete
            .as_deref()
            .map(split_path)
            .or_else(|| spec.delete_path.clone());
        let move_to = spec
            .move_to
            .as_deref()
            .map(split_path)
            .or_else(|| spec.move_to_path.clone());
        match (&spec.add, &spec.rename, &delete) {
            (Some(add), None, None) => {
                let mut path = split_path(add);
                if let Some((parent, leaf)) = add.rsplit_once('/') {
                    let mut matching = paths.iter().filter(|p| p.join("/") == parent.trim());
                    if let Some(p) = matching.next() {
                        if matching.next().is_some() {
                            problems.push(format!("category #{n}: ambiguous parent name"));
                            continue;
                        }
                        path = p.clone();
                        path.push(leaf.trim().to_string());
                    }
                }
                let kind = kind_code(spec.kind.as_deref());
                let ambiguous = |parts: &[String]| {
                    store.path_kinds.get(parts).is_some_and(|ks| {
                        kind.map_or(ks.len() != 1, |k| {
                            ks.iter().filter(|&&x| x == k).count() != 1
                        })
                    })
                };
                if path.is_empty() {
                    problems.push(format!("category #{n}: empty path"));
                } else if spec.kind.is_some() && kind.is_none() || ambiguous(&path) {
                    problems.push(format!("category #{n}: choose one matching category type"));
                } else if paths.contains(&path) {
                    already += 1;
                } else if collides(&paths, &path, None) {
                    problems.push(format!(
                        "category #{n}: that name already exists. Pick the existing category"
                    ));
                } else if path.len() > 1 && ambiguous(&path[..path.len() - 1]) {
                    problems.push(format!("category #{n}: choose the type of its parent"));
                } else if path.len() > 1 && !paths.contains(&path[..path.len() - 1]) {
                    problems.push(format!("category #{n}: its parent category does not exist"));
                } else {
                    // A root must copy a template of the chosen type. The writer otherwise
                    // copies the first root, which could reverse income and expense.
                    let mut like = None;
                    if path.len() == 1
                        && let Some(k) = kind
                    {
                        like = paths
                            .iter()
                            .find(|p| {
                                p.len() == 1
                                    && store
                                        .path_kinds
                                        .get(*p)
                                        .is_some_and(|ks| ks.as_slice() == [k])
                            })
                            .cloned();
                        if like.is_none() {
                            problems.push(format!(
                                "category #{n}: no unique top-level category of this type to copy"
                            ));
                            continue;
                        }
                    }
                    paths.insert(path.clone());
                    plan.categories.push(CategoryOp {
                        source_id: None,
                        op: "add".into(),
                        path,
                        to: None,
                        move_to: None,
                        like,
                        kind,
                        move_kind: None,
                    });
                }
            }
            (None, Some(old), None) => {
                let path = split_path(old);
                let to = spec.to.as_deref().unwrap_or("").trim().to_string();
                let mut new = path.clone();
                new.pop();
                new.push(to.clone());
                if !paths.contains(&path) {
                    problems.push(format!("category #{n}: no such category"));
                } else if to.is_empty() || to.contains('/') {
                    problems.push(format!("category #{n}: `to` must be a new name without /"));
                } else if collides(&paths, &new, Some(&path)) {
                    problems.push(format!(
                        "category #{n}: a category with the new name exists"
                    ));
                } else {
                    let moved: Vec<Vec<String>> = paths
                        .iter()
                        .filter(|p| p.starts_with(&path))
                        .cloned()
                        .collect();
                    for p in moved {
                        paths.remove(&p);
                        let mut q = new.clone();
                        q.extend_from_slice(&p[path.len()..]);
                        paths.insert(q);
                    }
                    plan.categories.push(CategoryOp {
                        source_id: None,
                        op: "rename".into(),
                        path,
                        to: Some(to),
                        move_to: None,
                        like: None,
                        kind: None,
                        move_kind: None,
                    });
                }
            }
            (None, None, Some(del)) => deletes.push((
                n,
                del.clone(),
                move_to,
                kind_code(spec.kind.as_deref()),
                kind_code(spec.move_kind.as_deref()),
            )),
            _ => problems.push(format!(
                "category #{n}: use exactly one of add, rename or delete"
            )),
        }
    }

    // Rows.
    let mut by_gid: HashMap<String, usize> = HashMap::new();
    for (n, spec) in file.row.iter().enumerate() {
        let n = n + 1;
        if spec.relink_from.is_some() {
            match relink(store, spec, blocked, &file.relink_proof) {
                Ok(None) => rows_already += 1,
                Ok(Some(r)) => {
                    let ids = [&r.gid, &r.sender_gid, &r.false_gid];
                    if ids.iter().any(|g| by_gid.contains_key(*g)) {
                        problems.push(format!("row #{n}: another edit already changes these rows"));
                    } else {
                        by_gid.extend(ids.map(|g| (g.clone(), IN_TRANSFER)));
                        plan.numbers.insert(r.gid.clone(), n);
                        plan.relinks.push(r);
                    }
                }
                Err(e) => problems.push(format!("row #{n}: {e}")),
            }
            continue;
        }
        if spec.transfer_with.is_some() {
            match transfer_join(store, spec, blocked) {
                Ok(to) => {
                    let gone = to.from_gid.clone().unwrap_or_default();
                    if by_gid.contains_key(&to.gid) || by_gid.contains_key(&gone) {
                        problems.push(format!(
                            "row #{n}: the other row is already used by another edit"
                        ));
                    } else {
                        by_gid.insert(to.gid.clone(), IN_TRANSFER);
                        by_gid.insert(gone, IN_TRANSFER);
                        plan.numbers.insert(to.gid.clone(), n);
                        plan.to_transfers.push(to);
                    }
                }
                Err(e) => problems.push(format!("row #{n}: {e}")),
            }
            continue;
        }
        if spec.copy_of.is_some()
            && let Err(e) = second_copy(store, spec, &file.relink_proof)
        {
            problems.push(format!("row #{n}: {e}"));
            continue;
        }
        match row_edit(store, spec, &paths) {
            Ok(None) => rows_already += 1,
            Ok(Some(edit)) => {
                if by_gid.contains_key(&edit.gid) {
                    problems.push(format!("row #{n}: another edit already changes this row"));
                } else {
                    by_gid.insert(edit.gid.clone(), plan.rows.len());
                    plan.numbers.insert(edit.gid.clone(), n);
                    plan.rows.push(edit);
                }
            }
            Err(e) => problems.push(format!("row #{n}: {e}")),
        }
    }
    let mut matched = Vec::new();
    let mut rules = Vec::new();
    for (n, spec) in file.recategorize.iter().enumerate() {
        let n = n + 1;
        let Ok(since) = NaiveDate::parse_from_str(spec.since.trim(), "%Y-%m-%d") else {
            problems.push(format!("recategorize #{n}: since must be YYYY-MM-DD"));
            continue;
        };
        let until = match spec.until.as_deref().map(str::trim) {
            None => None,
            Some(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                Ok(d) => Some(d),
                Err(_) => {
                    problems.push(format!("recategorize #{n}: until must be YYYY-MM-DD"));
                    continue;
                }
            },
        };
        let clear = spec.set_category.trim().eq_ignore_ascii_case("none");
        let path = if clear {
            Vec::new()
        } else {
            split_path(&spec.set_category)
        };
        if !clear && !paths.contains(&path) {
            problems.push(format!(
                "recategorize #{n}: set_category names no category (add it in a [[category]] block)"
            ));
            continue;
        }
        if store.path_kinds.get(&path).is_some_and(|k| k.len() > 1) {
            problems.push(format!(
                "recategorize #{n}: set_category names an income and an expense category; rename one"
            ));
            continue;
        }
        let account = match spec.account.as_deref().map(str::trim) {
            None => None,
            Some(name) => match store.accounts.iter().find(|a| a.name == name) {
                Some(a) => Some(a.pk),
                None => {
                    problems.push(format!(
                        "recategorize #{n}: no MoneyWiz account with that name"
                    ));
                    continue;
                }
            },
        };
        // None: any category. Some(None): rows with no category. Some(Some(p)): that path.
        let from: Option<Option<Vec<String>>> = match spec.from_category.as_deref().map(str::trim) {
            None => None,
            Some(t) if t.eq_ignore_ascii_case("none") => Some(None),
            Some(t) => {
                let split = split_path(t);
                let whole = paths.iter().find(|p| p.join("/") == t).cloned();
                match whole.or_else(|| paths.contains(&split).then_some(split)) {
                    Some(p) => Some(Some(p)),
                    None => {
                        problems.push(format!(
                            "recategorize #{n}: from_category names no category"
                        ));
                        continue;
                    }
                }
            }
        };
        let sign = match spec.sign.as_deref().map(str::trim) {
            None => None,
            Some("in") => Some(true),
            Some("out") => Some(false),
            Some(_) => {
                problems.push(format!("recategorize #{n}: sign must be \"in\" or \"out\""));
                continue;
            }
        };
        let lower = |v: &[String]| -> Vec<String> {
            v.iter()
                .map(|w| w.trim().to_lowercase())
                .filter(|w| !w.is_empty())
                .collect()
        };
        let words = lower(&spec.words);
        let exclude = lower(&spec.exclude);
        if words.is_empty() && !spec.words.is_empty() {
            problems.push(format!("recategorize #{n}: words holds only blank entries"));
            continue;
        }
        let selected = account.is_some() || from.is_some() || sign.is_some() || until.is_some();
        if words.is_empty() && !selected {
            problems.push(format!(
                "recategorize #{n}: add words, or a selector (account, from_category, sign, until)"
            ));
            continue;
        }
        let mut counts = vec![0usize; words.len()];
        let mut rule_rows = 0usize;
        let mut by_account: BTreeMap<String, usize> = BTreeMap::new();
        for t in &store.txns {
            // A row split over several categories cannot change category in place.
            if t.date < since || !is_plain(&t.entity) || t.gid.is_empty() || t.split {
                continue;
            }
            if until.is_some_and(|u| t.date > u)
                || account.is_some_and(|a| t.account != a)
                || sign.is_some_and(|s| (t.cents > 0) != s)
                || from.as_ref().is_some_and(|f| match f {
                    None => !t.category.is_empty(),
                    Some(p) => t.category != *p,
                })
            {
                continue;
            }
            let bank = file.bank_text.get(&t.pk).map_or("", String::as_str);
            let text = format!("{} {} {bank}", t.text, t.memo).to_lowercase();
            let found = |w: &String| {
                if spec.whole_word {
                    has_whole_word(&text, w)
                } else {
                    text.contains(w.as_str())
                }
            };
            let hit = if words.is_empty() {
                None
            } else {
                match words.iter().position(found) {
                    Some(w) => Some(w),
                    None => continue,
                }
            };
            if exclude.iter().any(|x| text.contains(x.as_str())) {
                continue;
            }
            if let Some(w) = hit {
                counts[w] += 1;
            }
            rule_rows += 1;
            let name = store
                .accounts
                .iter()
                .find(|a| a.pk == t.account)
                .map_or("?", |a| a.name.as_str());
            *by_account.entry(name.to_string()).or_default() += 1;
            // An earlier edit of the row wins: a [[row]] category or an
            // earlier [[recategorize]] block. One with no category takes it.
            if let Some(&j) = by_gid.get(&t.gid) {
                if let Some(e) = plan.rows.get_mut(j)
                    && e.category.is_none()
                    && t.category != path
                {
                    e.category = Some(path.clone());
                }
                continue;
            }
            if t.category == path {
                rows_already += 1;
                continue;
            }
            by_gid.insert(t.gid.clone(), plan.rows.len());
            plan.rows.push(RowEdit {
                entity: t.entity.clone(),
                gid: t.gid.clone(),
                expect_amount: dollars(t.cents),
                expect_date: t.date.to_string(),
                amount: None,
                category: Some(path.clone()),
                category_kind: None,
                payee: None,
                memo: None,
                date: None,
                delete: false,
                account: None,
                unlink: false,
            });
        }
        matched.extend(words.into_iter().zip(counts));
        rules.push(RuleCount {
            rule: n,
            rows: rule_rows,
            accounts: by_account.into_iter().collect(),
        });
    }

    let mut refunds = Vec::new();
    for (n, spec) in file.refund_match.iter().enumerate() {
        let n = n + 1;
        let from = spec.from_category.trim();
        let from_path = match paths.iter().find(|p| p.join("/") == from) {
            Some(p) => p.clone(),
            None => {
                problems.push(format!(
                    "refund_match #{n}: from_category names no category"
                ));
                continue;
            }
        };
        let since = match spec.since.as_deref().map(str::trim) {
            None => None,
            Some(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                Ok(d) => Some(d),
                Err(_) => {
                    problems.push(format!("refund_match #{n}: since must be YYYY-MM-DD"));
                    continue;
                }
            },
        };
        let text_of = |t: &MwTxn| {
            let bank = file.bank_text.get(&t.pk).map_or("", String::as_str);
            format!("{} {} {bank}", t.text, t.memo)
        };
        // The one matcher the check and the automatic fixes use.
        let ev = crate::moneywiz_refund_fix::Evidence::with(
            store,
            None,
            spec.window_days,
            Box::new(text_of),
            no_evidence,
            &Default::default(),
        );
        let mut rec = RefundCount {
            rule: n,
            from: from.to_string(),
            rows: 0,
            clear: 0,
            several: 0,
            none: 0,
            targets: Vec::new(),
        };
        let mut targets: BTreeMap<String, usize> = BTreeMap::new();
        for t in &store.txns {
            if !is_plain(&t.entity)
                || t.cents <= 0
                || t.gid.is_empty()
                || t.category != from_path
                || since.is_some_and(|d| t.date < d)
            {
                continue;
            }
            rec.rows += 1;
            // A split row cannot change category in place: the owner decides.
            if t.split {
                rec.several += 1;
                continue;
            }
            let (path, kind) = match ev.refund(t) {
                crate::moneywiz_refund_fix::Decision::Set { path, kind, .. } => (path, kind),
                crate::moneywiz_refund_fix::Decision::Hold(r)
                    if r == crate::moneywiz_refund_fix::SEVERAL =>
                {
                    rec.several += 1;
                    continue;
                }
                _ => {
                    rec.none += 1;
                    continue;
                }
            };
            let path = &path;
            rec.clear += 1;
            *targets.entry(path.join("/")).or_default() += 1;
            if by_gid.contains_key(&t.gid) {
                continue;
            }
            by_gid.insert(t.gid.clone(), plan.rows.len());
            plan.rows.push(RowEdit {
                entity: t.entity.clone(),
                gid: t.gid.clone(),
                expect_amount: dollars(t.cents),
                expect_date: t.date.to_string(),
                amount: None,
                category: Some(path.clone()),
                category_kind: kind,
                payee: None,
                memo: None,
                date: None,
                delete: false,
                account: None,
                unlink: false,
            });
        }
        rec.targets = targets.into_iter().collect();
        refunds.push(rec);
    }

    let mut transfers = 0;
    if let Some((bank, sync)) = fixes {
        fix_edits(store, bank, sync, &mut plan, &mut by_gid);
        transfers = transfer_edits(store, bank, sync, &mut plan, &mut by_gid);
        gift_edits(store, bank, sync, &mut plan, &mut by_gid);
        fold_edits(store, sync, &mut plan, &mut by_gid);
        date_kept_corrections(store, sync, &mut plan, &mut by_gid);
        // The bank is the record: a row it holds is not pending. MoneyWiz
        // lists pending rows at the top of every register.
        plan.clear = store
            .txns
            .iter()
            .filter(|t| t.pending && !t.gid.is_empty())
            .map(|t| ClearEdit {
                entity: t.entity.clone(),
                gid: t.gid.clone(),
            })
            .collect();
    }

    // Deletes come last, after rows may have moved out of them.
    for (n, path, move_to, kind, move_kind) in deletes {
        let in_use = store.txns.iter().filter(|t| t.category == path).count();
        // Two categories share this path (an expense and an income one): the
        // paths here cannot tell their subcategories and rows apart, so the
        // writer checks them on the one `kind` names, and saves nothing if a
        // check fails.
        let shared = store.path_kinds.get(&path).is_some_and(|k| k.len() > 1);
        if (shared || move_to.as_ref().is_some_and(|m| *m == path)) && kind.is_none() {
            problems.push(format!(
                "category #{n}: two categories have this path; add kind"
            ));
        } else if !paths.contains(&path) {
            problems.push(format!("category #{n}: no such category"));
        } else if kind.is_some() {
            if !shared {
                paths.remove(&path);
            }
            plan.categories.push(CategoryOp {
                source_id: None,
                op: "delete".into(),
                path,
                to: None,
                move_to,
                like: None,
                kind,
                move_kind,
            });
        } else if paths
            .iter()
            .any(|p| p.len() > path.len() && p.starts_with(&path))
        {
            problems.push(format!(
                "category #{n}: delete or move its subcategories first"
            ));
        } else if move_to
            .as_ref()
            .is_some_and(|m| !paths.contains(m) || *m == path)
        {
            problems.push(format!(
                "category #{n}: move_to must be another existing category"
            ));
        } else if in_use > 0 && move_to.is_none() {
            problems.push(format!("category #{n}: {in_use} rows use it; add move_to"));
        } else {
            paths.remove(&path);
            plan.categories.push(CategoryOp {
                source_id: None,
                op: "delete".into(),
                path,
                to: None,
                move_to,
                like: None,
                kind: None,
                move_kind: None,
            });
        }
    }
    Resolved {
        plan,
        problems,
        already,
        rows_already,
        transfers,
        matched,
        rules,
        refunds,
        flags_already: 0,
    }
}

/// Deletes the plain rows that stand for one side of a transfer between
/// linked accounts (`moneywiz::split_transfers`). The next sync adds each
/// pair as one transfer, so every balance ends where it was. A date edit
/// planned for such a row gives way to the delete. Returns the pairs.
fn transfer_edits(
    store: &Store,
    bank: &[Txn],
    sync: &Plan,
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) -> usize {
    let pairs = crate::moneywiz::split_transfers(store, bank, sync);
    for &(a, b) in &pairs {
        for leg in [a, b] {
            let crate::moneywiz::Leg::Plain(pk, _) = leg else {
                continue;
            };
            let Some(t) = store.txns.iter().find(|t| t.pk == pk) else {
                continue;
            };
            let edit = RowEdit {
                entity: t.entity.clone(),
                gid: t.gid.clone(),
                expect_amount: dollars(t.cents),
                expect_date: t.date.to_string(),
                amount: None,
                category: None,
                category_kind: None,
                payee: None,
                memo: None,
                date: None,
                delete: true,
                account: None,
                unlink: false,
            };
            match by_gid.get(&t.gid) {
                Some(&j) if j < plan.rows.len() => plan.rows[j] = edit,
                Some(_) => {}
                None => {
                    by_gid.insert(t.gid.clone(), plan.rows.len());
                    plan.rows.push(edit);
                }
            }
        }
    }
    pairs.len()
}

/// Sets the gift category on the plain rows that stand for money moved to or
/// from a `[moneywiz.gift_accounts]` account (`Plan::gift`): an expense (or
/// an income, for money back) in that category, not a transfer side.
fn gift_edits(
    store: &Store,
    bank: &[Txn],
    sync: &Plan,
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) {
    for ap in sync.accounts.iter().filter(|ap| !ap.stock_plan) {
        for &(pk, i) in &ap.pairs {
            let (Some(path), Some(t)) = (sync.gift.get(&i), store.txns.iter().find(|t| t.pk == pk))
            else {
                continue;
            };
            if !crate::moneywiz::plain_mw_row(t) || t.cents != bank[i].cents || t.category == *path
            {
                continue;
            }
            let want = if t.cents < 0 { 1 } else { 2 };
            let kinds = store.path_kinds.get(path).map_or(&[][..], |k| &k[..]);
            if !kinds.is_empty() && !kinds.contains(&want) {
                continue;
            }
            let kind = (kinds.len() > 1).then_some(want);
            match by_gid.get(&t.gid) {
                Some(&j) => {
                    if let Some(e) = plan.rows.get_mut(j)
                        && !e.delete
                        && e.category.is_none()
                    {
                        e.category = Some(path.clone());
                        e.category_kind = kind;
                    }
                }
                None => {
                    by_gid.insert(t.gid.clone(), plan.rows.len());
                    plan.rows.push(RowEdit {
                        entity: t.entity.clone(),
                        gid: t.gid.clone(),
                        expect_amount: dollars(t.cents),
                        expect_date: t.date.to_string(),
                        amount: None,
                        category: Some(path.clone()),
                        category_kind: kind,
                        payee: None,
                        memo: None,
                        date: None,
                        delete: false,
                        account: None,
                        unlink: false,
                    });
                }
            }
        }
    }
}

/// A `relink_from` pick. `None`: the link is already where it belongs.
/// Why the row `t` may be deleted as a second copy of `kept`: `kept` is the
/// same money on a transfer in the bank files, and the files of `t`'s account
/// cover its day without it. The card and the writer's plan both ask this.
pub fn is_second_copy(t: &MwTxn, kept: &MwTxn, proof: &RelinkProof) -> bool {
    t.pk != kept.pk
        && !t.split
        && !t.entity.starts_with("Transfer")
        && kept.entity.starts_with("Transfer")
        && kept.cents == t.cents
        && (t.date - kept.date).num_days().abs() <= 2 * LINK_DAYS
        && proof.proven.contains(&kept.pk)
        && !proof.proven.contains(&t.pk)
        && proof.absent.contains(&t.pk)
}

fn second_copy(store: &Store, spec: &RowSpec, proof: &RelinkProof) -> Result<(), String> {
    let (true, Some(gid), Some(copy_of)) = (spec.delete, &spec.gid, &spec.copy_of) else {
        return Err("copy_of goes with delete = true and gid".into());
    };
    let row = |g: &str| store.txns.iter().find(|t| !g.is_empty() && t.gid == g);
    // Gone already: the delete below says so, or finds nothing to do.
    let Some(t) = row(gid) else { return Ok(()) };
    if row(copy_of).is_some_and(|k| is_second_copy(t, k, proof)) {
        return Ok(());
    }
    Err("no bank proof: the bank files must hold the kept row and cover this day without this one".into())
}

/// What the writer always refuses to move, so the card never offers it and the
/// preview says so: an investment or forex account (a coin account is one) and a
/// row on a holding.
pub fn never_moves(store: &Store, rows: &[&MwTxn]) -> Option<&'static str> {
    let investment = |t: &&MwTxn| {
        store
            .account(t.account)
            .is_some_and(|a| matches!(a.kind.as_str(), "InvestmentAccount" | "ForexAccount"))
    };
    if rows.iter().any(investment) {
        return Some("a link is not moved into or out of an investment account");
    }
    let held = rows.iter().any(|t| t.holding.is_some());
    held.then_some("a row with a holding is not moved")
}

fn relink(
    store: &Store,
    spec: &RowSpec,
    blocked: &HashSet<i64>,
    proof: &RelinkProof,
) -> Result<Option<Relink>, String> {
    if spec.delete
        || spec.transfer_with.is_some()
        || spec.set_amount.is_some()
        || spec.set_category.is_some()
        || spec.set_category_path.is_some()
        || spec.set_category_kind.is_some()
        || spec.set_payee.is_some()
        || spec.set_memo.is_some()
        || spec.set_date.is_some()
    {
        return Err(
            "relink_from goes alone: remove the set_*, delete and transfer_with lines".into(),
        );
    }
    let (Some(gid), Some(sender), Some(false_gid)) = (&spec.gid, &spec.other_gid, &spec.false_gid)
    else {
        return Err("relink_from needs gid, other_gid and false_gid".into());
    };
    let account = |name: &str| {
        let mut found = store.accounts.iter().filter(|a| a.name == name.trim());
        match (found.next(), found.next()) {
            (Some(a), None) => Ok(a),
            _ => Err("relink_from and account must each name one MoneyWiz account".to_string()),
        }
    };
    let here = account(&spec.account)?;
    let from = account(spec.relink_from.as_deref().unwrap_or_default())?;
    let date = NaiveDate::parse_from_str(spec.date.trim(), "%Y-%m-%d")
        .map_err(|_| "date must be YYYY-MM-DD".to_string())?;
    let amount = cents(spec.amount);
    let row = |g: &str| {
        let mut found = store.txns.iter().filter(|t| !g.is_empty() && t.gid == g);
        match (found.next(), found.next()) {
            (Some(t), None) => Some(t),
            _ => None,
        }
    };
    let Some(w) = row(sender).filter(|w| {
        w.entity == "TransferWithdrawTransaction" && w.account == from.pk && w.cents == -amount
    }) else {
        return Err("other_gid names no transfer withdrawal of that amount in relink_from".into());
    };
    let Some(t) = row(gid) else {
        // Done before: this row and the false one are gone, and the
        // withdrawal points here.
        let done = row(false_gid).is_none() && w.other_account == Some(here.pk);
        return if done {
            Ok(None)
        } else {
            Err("gid names no row".into())
        };
    };
    if t.entity != "DepositTransaction"
        || t.split
        || t.account != here.pk
        || t.date != date
        || t.cents != amount
        || amount <= 0
    {
        return Err("gid is not that plain deposit (account, date and amount)".into());
    }
    let Some(d) = row(false_gid).filter(|d| {
        d.entity == "TransferDepositTransaction"
            && d.cents == amount
            && d.other_account == Some(from.pk)
            && w.other_account == Some(d.account)
    }) else {
        return Err("false_gid is not the deposit that withdrawal is linked to".into());
    };
    if d.account == here.pk || from.pk == here.pk {
        return Err("the link already names this account".into());
    }
    if let Some(why) = never_moves(store, &[t, w, d]) {
        return Err(why.into());
    }
    let currency = |pk: i64| store.account(pk).map(|a| a.currency.as_str());
    if currency(here.pk) != currency(from.pk) || currency(here.pk) != currency(d.account) {
        return Err("a link moves only between accounts of one currency".into());
    }
    if (t.date - w.date).num_days().abs() > LINK_DAYS {
        return Err(format!("the two rows are more than {LINK_DAYS} days apart"));
    }
    if blocked.contains(&here.pk) || blocked.contains(&from.pk) {
        return Err("a link must not name one of these accounts".into());
    }
    if !proof.proven.contains(&t.pk) || !proof.absent.contains(&d.pk) {
        return Err(
            "no bank proof: a bank file must hold this row, and the files of the other account must cover the day without it"
                .into(),
        );
    }
    Ok(Some(Relink {
        gid: t.gid.clone(),
        expect_amount: dollars(t.cents),
        expect_date: t.date.to_string(),
        sender_gid: w.gid.clone(),
        sender_expect_amount: dollars(w.cents),
        sender_expect_date: w.date.to_string(),
        false_gid: d.gid.clone(),
        false_expect_date: d.date.to_string(),
        kept_amount: None,
    }))
}

/// `None` when MoneyWiz already shows every change the spec asks for.
/// A transfer pick: the plain row and its equal and opposite plain row in
/// `transfer_with` become one real transfer. The deposit side turns into a
/// transfer from the withdrawal's account (the writer's `plainToTransfer`),
/// and the plain withdrawal (`from_gid`) is rebuilt as the transfer's own
/// withdrawal side, so each balance changes once. Nothing is
/// planned when no such row exists: the owner's row stays open.
fn transfer_join(
    store: &Store,
    spec: &RowSpec,
    blocked: &HashSet<i64>,
) -> Result<ToTransfer, String> {
    if spec.delete
        || spec.set_amount.is_some()
        || spec.set_category.is_some()
        || spec.set_category_path.is_some()
        || spec.set_category_kind.is_some()
        || spec.set_payee.is_some()
        || spec.set_memo.is_some()
        || spec.set_date.is_some()
    {
        return Err("transfer_with goes alone: remove the set_* and delete lines".into());
    }
    let named = |name: &str| {
        let mut found = store.accounts.iter().filter(|a| a.name == name.trim());
        match (found.next(), found.next()) {
            (Some(a), None) => Ok(a),
            (None, _) => Err(format!("no MoneyWiz account named {}", name.trim())),
            _ => Err(format!("{} names several accounts", name.trim())),
        }
    };
    let (mine, other) = (
        named(&spec.account)?,
        named(spec.transfer_with.as_deref().unwrap_or_default())?,
    );
    let date = NaiveDate::parse_from_str(spec.date.trim(), "%Y-%m-%d")
        .map_err(|_| "date must be YYYY-MM-DD".to_string())?;
    let want = cents(spec.amount);
    let text = spec.text.as_deref().map(str::to_lowercase);
    let found: Vec<&MwTxn> = store
        .txns
        .iter()
        .filter(|t| t.account == mine.pk && t.date == date && t.cents == want)
        .filter(|t| spec.gid.as_ref().is_none_or(|g| t.gid == *g))
        .filter(|t| {
            text.as_ref()
                .is_none_or(|w| t.text.to_lowercase().contains(w.as_str()))
        })
        .collect();
    let [t] = found.as_slice() else {
        return Err(format!(
            "{} MoneyWiz rows in {} match that day, amount and text",
            found.len(),
            mine.name
        ));
    };
    let plain = |x: &MwTxn| {
        matches!(
            x.entity.as_str(),
            "DepositTransaction" | "WithdrawTransaction"
        ) && !x.split
            && !x.gid.is_empty()
    };
    if !plain(t) {
        return Err("this row is split or already a transfer".into());
    }
    // Two currencies: only the owner's pick of the exact other row joins them
    // (the page offers it for a pair whose converted sizes agree within 3 %).
    let across = mine.currency.trim() != other.currency.trim();
    if across && spec.other_gid.is_none() {
        return Err("a transfer between two currencies needs the exact other row: pick it on the Fix categories page".into());
    }
    if blocked.contains(&mine.pk) || blocked.contains(&other.pk) {
        return Err(format!(
            "{} is not counted in your totals (untracked, a gift account, or left out of net worth), so a transfer there would be spending: the row stays open",
            if blocked.contains(&other.pk) {
                &other.name
            } else {
                &mine.name
            }
        ));
    }
    let mut closest: Vec<&MwTxn> = store
        .txns
        .iter()
        .filter(|o| {
            o.account == other.pk
                && plain(o)
                && if across {
                    o.cents != 0 && t.cents != 0 && (o.cents > 0) != (t.cents > 0)
                } else {
                    o.cents == -t.cents
                }
                && (o.date - t.date).num_days().abs() <= LINK_DAYS
                && spec.other_gid.as_deref().is_none_or(|g| g == o.gid)
        })
        .collect();
    closest.sort_by_key(|o| ((o.date - t.date).num_days().abs(), o.pk));
    let Some(o) = closest.first() else {
        return Err(format!(
            "no equal and opposite row in {} within {LINK_DAYS} days yet: the row stays open",
            other.name
        ));
    };
    if closest
        .get(1)
        .is_some_and(|n| (n.date - t.date).num_days().abs() == (o.date - t.date).num_days().abs())
    {
        return Err(format!(
            "several equal and opposite rows in {}: the row stays open",
            other.name
        ));
    }
    let (dep, wd, dep_account, wd_account) = if t.cents > 0 {
        (*t, *o, &mine.name, &other.name)
    } else {
        (*o, *t, &other.name, &mine.name)
    };
    // The writer keeps a (sent) and b (received) and fills the two-currency
    // fields: the rate is b / a.
    let fx = if across {
        let (from, to) = if t.cents > 0 {
            (other, mine)
        } else {
            (mine, other)
        };
        let (a, b) = (-dollars(wd.cents), dollars(dep.cents));
        if a <= 0.0 || b <= 0.0 {
            return Err(
                "a transfer between two currencies needs a withdrawal and a deposit".into(),
            );
        }
        Some(FxLayout {
            from_currency: from.currency.trim().to_string(),
            to_currency: to.currency.trim().to_string(),
            from_amount: a,
            to_amount: b,
            rate: b / a,
        })
    } else {
        None
    };
    Ok(ToTransfer {
        gid: dep.gid.clone(),
        expect_amount: dollars(dep.cents),
        expect_date: dep.date.to_string(),
        from_name: wd_account.clone(),
        account_name: dep_account.clone(),
        from_gid: Some(wd.gid.clone()),
        from_expect_amount: Some(dollars(wd.cents)),
        from_expect_date: Some(wd.date.to_string()),
        fx,
    })
}

fn row_edit(
    store: &Store,
    spec: &RowSpec,
    paths: &BTreeSet<Vec<String>>,
) -> Result<Option<RowEdit>, String> {
    let mut edit = row_edit_any(store, spec, paths)?;
    if edit.delete {
        return Ok(Some(edit));
    }
    let Some(t) = store.txns.iter().find(|t| t.gid == edit.gid) else {
        return Ok(Some(edit));
    };
    if edit.category.as_ref().is_some_and(|c| *c == t.category)
        && edit
            .category_kind
            .is_none_or(|k| t.category_kind == Some(k))
    {
        edit.category = None;
        edit.category_kind = None;
    }
    if edit.amount.is_some_and(|a| cents(a) == t.cents) {
        edit.amount = None;
    }
    if edit.memo.as_deref().is_some_and(|m| m == t.memo) {
        edit.memo = None;
    }
    if edit
        .date
        .as_deref()
        .is_some_and(|d| d == t.date.to_string())
    {
        edit.date = None;
    }
    let left = edit.amount.is_some()
        || edit.category.is_some()
        || edit.payee.is_some()
        || edit.memo.is_some()
        || edit.date.is_some();
    Ok(left.then_some(edit))
}

fn row_edit_any(
    store: &Store,
    spec: &RowSpec,
    paths: &BTreeSet<Vec<String>>,
) -> Result<RowEdit, String> {
    let account = store
        .accounts
        .iter()
        .find(|a| a.name == spec.account.trim())
        .ok_or_else(|| "no MoneyWiz account with that name".to_string())?;
    let date = NaiveDate::parse_from_str(spec.date.trim(), "%Y-%m-%d")
        .map_err(|_| "date must be YYYY-MM-DD".to_string())?;
    let want = cents(spec.amount);
    let text = spec.text.as_deref().map(str::to_lowercase);
    let found: Vec<&MwTxn> = store
        .txns
        .iter()
        .filter(|t| t.account == account.pk && t.date == date && t.cents == want)
        .filter(|t| spec.gid.as_ref().is_none_or(|g| t.gid == *g))
        .filter(|t| {
            text.as_ref()
                .is_none_or(|w| t.text.to_lowercase().contains(w.as_str()))
        })
        .collect();
    let same = found
        .windows(2)
        .all(|w| w[0].text == w[1].text && w[0].memo == w[1].memo);
    // A category-only edit (the owner's answer for an uncategorized row) picks
    // the one matching row that has no category yet.
    let category_only = (spec.set_category.is_some() || spec.set_category_path.is_some())
        && spec.set_amount.is_none()
        && spec.set_payee.is_none()
        && spec.set_memo.is_none()
        && spec.set_date.is_none()
        && !spec.delete
        && spec.nth.is_none();
    let bare: Vec<&MwTxn> = found
        .iter()
        .copied()
        .filter(|t| t.category.is_empty())
        .collect();
    let t = match found.as_slice() {
        [t] => *t,
        [_, _, ..] if category_only && bare.len() == 1 => bare[0],
        many if same && spec.nth.is_some_and(|n| (1..=many.len()).contains(&n)) => {
            many[spec.nth.unwrap_or(1) - 1]
        }
        [] => {
            return Err(format!(
                "no MoneyWiz row in {} on that date with that amount",
                account.name
            ));
        }
        _ => {
            return Err(format!(
                "{} MoneyWiz rows match; add text = part of the payee (or nth = 1, 2, … when they are the same)",
                found.len()
            ));
        }
    };
    if t.gid.is_empty() {
        return Err("this MoneyWiz database has no GID for the row".into());
    }
    // The writer refuses a category change or a delete on a row split over
    // several categories: say so here, before it stops the whole batch.
    if t.split && (spec.delete || spec.set_category.is_some() || spec.set_category_path.is_some()) {
        return Err(
            "this row is split over several categories: change or delete it in MoneyWiz itself"
                .into(),
        );
    }
    if spec.delete {
        let changes = spec.set_amount.is_some()
            || spec.set_category.is_some()
            || spec.set_category_path.is_some()
            || spec.set_category_kind.is_some()
            || spec.set_payee.is_some()
            || spec.set_memo.is_some()
            || spec.set_date.is_some();
        if changes {
            return Err("delete = true goes alone: remove the set_* lines".into());
        }
        if t.entity.starts_with("Transfer") {
            return Err("delete a transfer in MoneyWiz itself: its other side would stay".into());
        }
        return Ok(RowEdit {
            entity: t.entity.clone(),
            gid: t.gid.clone(),
            expect_amount: dollars(t.cents),
            expect_date: t.date.to_string(),
            amount: None,
            category: None,
            category_kind: None,
            payee: None,
            memo: None,
            date: None,
            delete: true,
            account: None,
            unlink: false,
        });
    }
    // A category whose own name holds a slash ("Dining/Eating Out") is
    // matched whole first; otherwise each slash starts a subcategory.
    // A name that fits both a slash name and a subcategory is refused.
    let category = match spec.set_category.as_deref() {
        _ if spec.set_category_path.is_some() => spec.set_category_path.clone(),
        None => None,
        // "none" clears the category (an empty path).
        Some(text) if text.trim().eq_ignore_ascii_case("none") => Some(Vec::new()),
        Some(text) => {
            let mut fits = paths
                .iter()
                .filter(|p| p.join("/") == text.trim())
                .cloned()
                .collect::<Vec<_>>();
            let split = split_path(text);
            if paths.contains(&split) && !fits.contains(&split) {
                fits.push(split.clone());
            }
            match fits.len() {
                0 | 1 => Some(fits.pop().unwrap_or(split)),
                _ => {
                    return Err(
                        "set_category fits a slash name and a subcategory; rename one".into(),
                    );
                }
            }
        }
    };
    if category
        .as_ref()
        .is_some_and(|c| !c.is_empty() && !paths.contains(c))
    {
        return Err("set_category names no category (add it in a [[category]] block)".into());
    }
    // Two categories may share a path (one income, one expense): the kind
    // names one. A shared path with no kind is refused, as the writer would.
    let want = match spec.set_category_kind.as_deref().map(str::trim) {
        None | Some("") => None,
        Some("expense") => Some(crate::moneywiz_categories::EXPENSE),
        Some("income") => Some(crate::moneywiz_categories::INCOME),
        Some(_) => return Err("set_category_kind must be \"expense\" or \"income\"".into()),
    };
    let kinds = category
        .as_ref()
        .and_then(|c| store.path_kinds.get(c))
        .cloned()
        .unwrap_or_default();
    let category_kind = match (kinds.len(), want) {
        (0, _) | (1, None) => None,
        (1, Some(k)) if kinds[0] == k => None,
        (_, None) => {
            return Err(
                "set_category names two categories; add set_category_kind = \"expense\" or \"income\""
                    .into(),
            );
        }
        (_, Some(k)) if kinds.iter().filter(|&&x| x == k).count() == 1 => Some(k),
        (_, Some(_)) => {
            return Err("set_category_kind does not name exactly one category".into());
        }
    };
    if spec.set_amount.is_some() && !is_plain(&t.entity) {
        return Err(
            "only expenses, income and refunds can change amount; transfers have two sides".into(),
        );
    }
    let edit = RowEdit {
        entity: t.entity.clone(),
        gid: t.gid.clone(),
        expect_amount: dollars(t.cents),
        expect_date: t.date.to_string(),
        amount: spec.set_amount.map(|a| dollars(cents(a))),
        category,
        category_kind,
        payee: spec
            .set_payee
            .as_deref()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty()),
        memo: spec.set_memo.clone(),
        date: match spec.set_date.as_deref() {
            Some(d) if chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").is_err() => {
                return Err("set_date must be YYYY-MM-DD".into());
            }
            d => d.map(str::to_string),
        },
        delete: false,
        account: None,
        unlink: false,
    };
    if edit.amount.is_none()
        && edit.category.is_none()
        && edit.payee.is_none()
        && edit.memo.is_none()
        && edit.date.is_none()
    {
        return Err(
            "nothing to change: add set_amount, set_category, set_payee, set_memo, set_date or delete = true"
                .into(),
        );
    }
    Ok(edit)
}

/// A row whose amount a correction folds into: plain rows and transfers, split
/// or foreign too (owner rule 2026-11-08: MoneyWiz mirrors the bank).
fn foldable(entity: &str) -> bool {
    is_plain(entity) || entity.starts_with("Transfer")
}

fn is_plain(entity: &str) -> bool {
    matches!(
        entity,
        "WithdrawTransaction" | "DepositTransaction" | "RefundTransaction"
    )
}

/// Wrong amounts become amount edits; a balance that still differs from the
/// bank becomes an opening-balance edit (the same cases `adjust` corrects).
fn fix_edits(
    store: &Store,
    bank: &[Txn],
    sync: &Plan,
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) {
    let amounts = corrected(store);
    for ap in &sync.accounts {
        let mut diff = 0;
        let mut complete = true;
        for &(pk, i) in &ap.fix {
            let Some(t) = store.txns.iter().find(|t| t.pk == pk) else {
                continue;
            };
            diff += bank[i].cents - amounts[&pk];
            if !crate::moneywiz::can_edit_in_place(t, amounts[&pk]) {
                // A transfer, or a row with an earlier correction: the sync adds a
                // correction row for it instead (`links_for` in "edit" mode).
                complete = false;
                continue;
            }
            let amount = Some(dollars(bank[i].cents));
            match by_gid.get(&t.gid) {
                Some(&j) if plan.rows.get(j).is_some_and(|e| e.amount.is_none()) => {
                    plan.rows[j].amount = amount
                }
                Some(_) => {}
                None => {
                    by_gid.insert(t.gid.clone(), plan.rows.len());
                    plan.rows.push(RowEdit {
                        entity: t.entity.clone(),
                        gid: t.gid.clone(),
                        expect_amount: dollars(t.cents),
                        expect_date: t.date.to_string(),
                        amount,
                        category: None,
                        category_kind: None,
                        payee: None,
                        memo: None,
                        date: None,
                        delete: false,
                        account: None,
                        unlink: false,
                    });
                }
            }
        }
        for &(pk, i) in &ap.pairs {
            let Some(t) = store.txns.iter().find(|t| t.pk == pk) else {
                continue;
            };
            let dated = is_plain(&t.entity) || t.entity.starts_with("Transfer");
            if bank[i].date == t.date || t.gid.is_empty() || !dated {
                continue;
            }
            let day = Some(bank[i].date.to_string());
            match by_gid.get(&t.gid) {
                Some(&j) => {
                    if let Some(e) = plan.rows.get_mut(j) {
                        e.date = day;
                    }
                }
                None => {
                    by_gid.insert(t.gid.clone(), plan.rows.len());
                    plan.rows.push(RowEdit {
                        entity: t.entity.clone(),
                        gid: t.gid.clone(),
                        expect_amount: dollars(t.cents),
                        expect_date: t.date.to_string(),
                        amount: None,
                        category: None,
                        category_kind: None,
                        payee: None,
                        memo: None,
                        date: day,
                        delete: false,
                        account: None,
                        unlink: false,
                    });
                }
            }
        }
        let Some(b) = ap.bank_balance.as_ref() else {
            continue;
        };
        let account = store.account(ap.mw).expect("linked account exists");
        let settled =
            complete && ap.note.is_none() && ap.add.is_empty() && ap.only_in_moneywiz.is_empty();
        // A stock plan account keeps its opening balance: its start
        // correction sets the cash (owner, 2026-11-16).
        if !settled
            || ap.stock_plan
            || ap.to.is_none()
            || (diff != 0 && b.as_of.is_some_and(|d| Some(d) < ap.to))
            || account.gid.is_empty()
        {
            continue;
        }
        let day = b.as_of.or(ap.to).expect("checked above");
        // A missing broker trade can still fail the writer's checks.
        // Let balance_edits count the actual buys and sells in the plan.
        if ap.trades.iter().any(|(d, _)| *d <= day) {
            plan.pending_openings.insert(
                ap.mw,
                PendingOpening {
                    day,
                    cents: b.cents,
                    legs: ap.trades.clone(),
                },
            );
            continue;
        }
        let gap = b.cents - (store.balance_on(ap.mw, day) + diff);
        if gap != 0 {
            plan.accounts.push(AccountEdit {
                gid: account.gid.clone(),
                expect_opening: dollars(account.opening_cents),
                opening: dollars(account.opening_cents + gap),
            });
        }
    }
}

/// Folds cashcast's own correction rows away in synced accounts: a
/// correction of a plain row becomes that row's amount, a reconcile or
/// stand-in row and the offset that cancels it both go, and a balance
/// correction becomes the account's opening balance. What stays: the
/// corrections of investment rows. Safe to run again.
pub const KEPT_NO_BANK: &str = "the account has no bank balance";
pub const KEPT_NO_GID: &str = "a row has no sync id";
pub const KEPT_GONE: &str = "the row it fixed is gone";
pub const KEPT_OTHER_ACCOUNT: &str = "the row it fixed is in another account";
pub const KEPT_NOT_PLAIN: &str = "the row it fixed is an investment row";
pub const KEPT_STOCK_PLAN: &str = "the account is a stock plan: its corrections stay rows";

/// `cashcast fix #` rows that `fold_edits` leaves in place, with the reason,
/// per MoneyWiz account. Mirrors the skips in `fold_edits`.
pub fn kept_corrections(store: &Store, sync: &Plan) -> Vec<(i64, &'static str)> {
    let synced: HashSet<i64> = sync
        .accounts
        .iter()
        .filter(|ap| ap.note.is_none() && ap.bank_balance.is_some())
        .map(|ap| ap.mw)
        .collect();
    let stock: HashSet<i64> = sync
        .accounts
        .iter()
        .filter(|ap| ap.stock_plan)
        .map(|ap| ap.mw)
        .collect();
    let fix_of = |c: &MwTxn| {
        c.memo
            .strip_prefix(crate::moneywiz::FIX_MEMO)
            .and_then(|r| r.trim().parse::<i64>().ok())
    };
    // The sum of every correction `fold_edits` folds into a row, per row pk.
    let mut fixed: HashMap<i64, i64> = HashMap::new();
    for c in &store.txns {
        if stock.contains(&c.account) || !synced.contains(&c.account) || c.gid.is_empty() {
            continue;
        }
        let Some(pk) = fix_of(c) else {
            continue;
        };
        if store
            .txns
            .iter()
            .any(|t| t.pk == pk && t.account == c.account)
        {
            *fixed.entry(pk).or_default() += c.cents;
        }
    }
    let mut out = Vec::new();
    for c in &store.txns {
        let Some(pk) = fix_of(c) else {
            continue;
        };
        let t = store.txns.iter().find(|t| t.pk == pk);
        let why = if stock.contains(&c.account) {
            KEPT_STOCK_PLAN
        } else if !synced.contains(&c.account) {
            KEPT_NO_BANK
        } else if c.gid.is_empty() {
            KEPT_NO_GID
        } else if let Some(t) = t {
            if t.account != c.account {
                KEPT_OTHER_ACCOUNT
            } else if t.gid.is_empty() {
                KEPT_NO_GID
            } else if t.cents + fixed.get(&pk).copied().unwrap_or(0) == 0 {
                continue;
            } else if !foldable(&t.entity) {
                KEPT_NOT_PLAIN
            } else {
                continue;
            }
        } else {
            KEPT_GONE
        };
        out.push((c.account, why));
    }
    out
}

/// A correction that stays a row (a stock plan's, or one of an investment
/// row) moves to the day of the row it fixes, so each day's balance is the
/// bank's. Rows other edits already change are left to them.
fn date_kept_corrections(
    store: &Store,
    sync: &Plan,
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) {
    for ap in sync
        .accounts
        .iter()
        .filter(|ap| ap.note.is_none() && ap.bank_balance.is_some())
    {
        let Some(from) = ap.from else { continue };
        for c in store.txns.iter().filter(|c| c.account == ap.mw) {
            let Some(pk) = c
                .memo
                .strip_prefix(crate::moneywiz::FIX_MEMO)
                .and_then(|r| r.trim().parse::<i64>().ok())
            else {
                continue;
            };
            let Some(t) = store
                .txns
                .iter()
                .find(|t| t.pk == pk && t.account == c.account)
            else {
                continue;
            };
            if c.gid.is_empty()
                || by_gid.contains_key(&c.gid)
                || !is_plain(&c.entity)
                || c.date == t.date
                || c.date.min(t.date) < from
            {
                continue;
            }
            by_gid.insert(c.gid.clone(), plan.rows.len());
            plan.rows.push(RowEdit {
                entity: c.entity.clone(),
                gid: c.gid.clone(),
                expect_amount: dollars(c.cents),
                expect_date: c.date.to_string(),
                amount: None,
                category: None,
                category_kind: None,
                payee: None,
                memo: None,
                date: Some(t.date.to_string()),
                delete: false,
                account: None,
                unlink: false,
            });
        }
    }
}

fn fold_edits(
    store: &Store,
    sync: &Plan,
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) {
    // A stock plan account's corrections stay: nothing of it is deleted.
    let synced: HashSet<i64> = sync
        .accounts
        .iter()
        .filter(|ap| ap.note.is_none() && ap.bank_balance.is_some() && !ap.stock_plan)
        .map(|ap| ap.mw)
        .collect();
    let row = |t: &MwTxn| RowEdit {
        entity: t.entity.clone(),
        gid: t.gid.clone(),
        expect_amount: dollars(t.cents),
        expect_date: t.date.to_string(),
        amount: None,
        category: None,
        category_kind: None,
        payee: None,
        memo: None,
        date: None,
        delete: true,
        account: None,
        unlink: false,
    };
    let mut opening: HashMap<i64, i64> = HashMap::new();
    // Every correction of a row, grouped by the row it fixes, so a row with
    // several corrections folds them all in one run.
    let mut fixes: Vec<(i64, Vec<&MwTxn>)> = Vec::new();
    for c in &store.txns {
        if !synced.contains(&c.account) || c.gid.is_empty() || by_gid.contains_key(&c.gid) {
            continue;
        }
        if c.memo.starts_with(crate::moneywiz::BALANCE_MEMO) {
            // Keep the correction until we know the opening is safe to change.
            if plan.pending_openings.contains_key(&c.account) {
                continue;
            }
            if plan
                .accounts
                .iter()
                .any(|a| Some(&a.gid) == store.account(c.account).map(|x| &x.gid))
            {
                continue;
            }
            *opening.entry(c.account).or_default() += c.cents;
            by_gid.insert(c.gid.clone(), plan.rows.len());
            plan.rows.push(row(c));
            continue;
        }
        let Some(pk) = c
            .memo
            .strip_prefix(crate::moneywiz::FIX_MEMO)
            .and_then(|r| r.trim().parse::<i64>().ok())
        else {
            continue;
        };
        match fixes.iter_mut().find(|(p, _)| *p == pk) {
            Some((_, cs)) => cs.push(c),
            None => fixes.push((pk, vec![c])),
        }
    }
    for (pk, cs) in fixes {
        let Some(t) = store.txns.iter().find(|t| t.pk == pk) else {
            continue;
        };
        let cs: Vec<&MwTxn> = cs.into_iter().filter(|c| t.account == c.account).collect();
        if cs.is_empty() || t.gid.is_empty() || by_gid.contains_key(&t.gid) {
            continue;
        }
        let cents = t.cents + cs.iter().map(|c| c.cents).sum::<i64>();
        if cents == 0 {
            // A stand-in and its offsets: all go, the balance stays.
            for x in std::iter::once(t).chain(cs) {
                by_gid.insert(x.gid.clone(), plan.rows.len());
                plan.rows.push(row(x));
            }
        } else if foldable(&t.entity) {
            let mut e = row(t);
            e.delete = false;
            e.amount = Some(dollars(cents));
            by_gid.insert(t.gid.clone(), plan.rows.len());
            plan.rows.push(e);
            for c in cs {
                by_gid.insert(c.gid.clone(), plan.rows.len());
                plan.rows.push(row(c));
            }
        }
    }
    for (account, cents) in opening {
        let a = store.account(account).expect("synced account exists");
        if a.gid.is_empty() {
            continue;
        }
        plan.accounts.push(AccountEdit {
            gid: a.gid.clone(),
            expect_opening: dollars(a.opening_cents),
            opening: dollars(a.opening_cents + cents),
        });
    }
}

/// `[moneywiz.merge]`: each source account's rows move into the target
/// account. Only sources in the target's currency count (two accounts can
/// share a name). When the target shows a broker file (`investments`), the
/// source's investment rows are deleted instead: the broker's trades replace
/// them. Rows another edit already changes, and rows with no `GID`, stay.
/// Returns the edits and the problems (account names only).
/// `[moneywiz.retire]`: every row of each named account (in that currency)
/// goes. A transfer goes with its other side, and that account keeps a plain
/// row of the same day and amount (`unlink`).
pub fn retire_edits(
    store: &Store,
    retire: &std::collections::BTreeMap<String, String>,
    taken: &std::collections::HashSet<String>,
) -> Vec<RowEdit> {
    let mut edits = Vec::new();
    for (name, currency) in retire {
        for src in store
            .accounts
            .iter()
            .filter(|a| a.name == name.trim() && a.currency.eq_ignore_ascii_case(currency.trim()))
        {
            for t in store.txns.iter().filter(|t| t.account == src.pk) {
                if t.gid.is_empty() || taken.contains(&t.gid) {
                    continue;
                }
                let unlink = t.entity.starts_with("Transfer")
                    && t.other_account.is_some_and(|o| o != src.pk);
                edits.push(RowEdit {
                    entity: t.entity.clone(),
                    gid: t.gid.clone(),
                    expect_amount: dollars(t.cents),
                    expect_date: t.date.to_string(),
                    amount: None,
                    category: None,
                    category_kind: None,
                    payee: None,
                    memo: None,
                    date: None,
                    delete: true,
                    account: None,
                    unlink,
                });
            }
        }
    }
    edits
}

/// `[moneywiz.balances]`: each named account ("AMOUNT@YYYY-MM-DD") gets an
/// opening balance that makes MoneyWiz show that amount at the end of that
/// day, after the row deletes and trade adds already in `plan`. Returns the
/// problems (account names only).
pub fn balance_edits(
    store: &Store,
    balances: &std::collections::BTreeMap<String, String>,
    plan: &mut WriterPlan,
) -> Vec<String> {
    let mut problems = Vec::new();
    let pending = &plan.pending_openings;
    let mut targets: Vec<_> = balances
        .iter()
        .map(|(name, value)| (name.as_str(), crate::moneywiz::read_balance(value)))
        .collect();
    for account in &store.accounts {
        if let Some(p) = pending.get(&account.pk)
            && !balances.keys().any(|name| name.trim() == account.name)
        {
            targets.push((&account.name, Some((p.cents, p.day))));
        }
    }
    for (name, target) in targets {
        let Some((amount, day)) = target else {
            problems.push(format!(
                "balances \"{name}\": write \"AMOUNT@YYYY-MM-DD\", such as \"0.00@2026-11-08\""
            ));
            continue;
        };
        let found: Vec<_> = store
            .accounts
            .iter()
            .filter(|a| a.name == name.trim())
            .collect();
        let [account] = found[..] else {
            problems.push(format!(
                "balances \"{name}\": {} MoneyWiz accounts have that name; need exactly one",
                found.len()
            ));
            continue;
        };
        if account.gid.is_empty() {
            continue;
        }
        // Sync may have a newer statement or have carried the site reading
        // forward through later bank rows.
        let opening = pending.get(&account.pk);
        let (amount, day) = opening
            .filter(|p| p.day > day)
            .map_or((amount, day), |p| (p.cents, p.day));
        if opening.is_some_and(|p| !p.covered(&plan.trades, &account.gid, day)) {
            problems.push(format!(
                "balances \"{name}\": opening unchanged because a pending trade is missing from the edit plan"
            ));
            continue;
        }
        if plan.accounts.iter().any(|e| e.gid == account.gid) {
            problems.push(format!(
                "balances \"{name}\": skipped, another fix already sets this account's opening balance"
            ));
            continue;
        }
        // What the planned row edits (deletes, new amounts, days or
        // accounts) change in this account's balance on `day`.
        let on_day = day.to_string();
        let changed: i64 = plan
            .rows
            .iter()
            .filter_map(|e| store.txns.iter().find(|t| t.gid == e.gid).map(|t| (e, t)))
            .map(|(e, t)| {
                let before = if t.account == account.pk && t.date <= day {
                    t.cents
                } else {
                    0
                };
                let here = match &e.account {
                    Some(gid) => *gid == account.gid,
                    None => t.account == account.pk,
                };
                let dated = e
                    .date
                    .as_deref()
                    .map_or(t.date <= day, |d| d <= on_day.as_str());
                let cents = e.amount.map_or(t.cents, |a| (a * 100.0).round() as i64);
                let after = if !e.delete && here && dated { cents } else { 0 };
                after - before
            })
            .sum();
        let added: i64 = plan
            .trades
            .iter()
            .filter(|t| t.account_gid == account.gid && t.date.as_str() <= day.to_string().as_str())
            .map(|t| (t.amount * 100.0).round() as i64)
            .sum();
        let gap = amount - (store.balance_on(account.pk, day) + changed + added);
        if gap != 0 {
            plan.accounts.push(AccountEdit {
                gid: account.gid.clone(),
                expect_opening: dollars(account.opening_cents),
                opening: dollars(account.opening_cents + gap),
            });
        }
    }
    problems
}

pub fn merge_edits(
    store: &Store,
    merge: &std::collections::BTreeMap<String, String>,
    investments: &std::collections::BTreeMap<String, String>,
    taken: &HashSet<String>,
) -> (Vec<RowEdit>, Vec<String>) {
    let mut edits = Vec::new();
    let mut problems = Vec::new();
    for (from, to) in merge {
        let targets: Vec<_> = store
            .accounts
            .iter()
            .filter(|a| a.name == to.trim())
            .collect();
        let [target] = targets[..] else {
            problems.push(format!(
                "merge \"{from}\": {} MoneyWiz accounts are named \"{to}\"; need exactly one",
                targets.len()
            ));
            continue;
        };
        if target.gid.is_empty() {
            problems.push(format!("merge \"{from}\": \"{to}\" has no sync id"));
            continue;
        }
        let sources: Vec<_> = store
            .accounts
            .iter()
            .filter(|a| a.name == from.trim() && a.currency == target.currency && a.pk != target.pk)
            .collect();
        if sources.is_empty() {
            problems.push(format!(
                "merge \"{from}\": no account by that name in {}",
                target.currency
            ));
            continue;
        }
        let broker = investments.contains_key(to.trim());
        for src in sources {
            for t in store.txns.iter().filter(|t| t.account == src.pk) {
                if t.gid.is_empty() || taken.contains(&t.gid) {
                    continue;
                }
                // A forex account keeps its own currency on a holding too: only
                // a holding in another symbol (a coin, a share) is a trade.
                let on_asset = match t.holding.as_deref() {
                    None => false,
                    Some("") => {
                        problems.push(format!(
                            "merge \"{from}\": a row is on a holding with no symbol"
                        ));
                        continue;
                    }
                    Some(sym) => !sym.eq_ignore_ascii_case(&target.currency),
                };
                let investment = t.entity.starts_with("Investment") || on_asset;
                if investment && !broker {
                    problems.push(format!(
                        "merge \"{from}\": an investment row cannot move; map \"{to}\" in [moneywiz.investments]"
                    ));
                    continue;
                }
                if investment
                    && t.entity.starts_with("Transfer")
                    && t.other_account.is_none_or(|o| o == src.pk)
                {
                    problems.push(format!(
                        "merge \"{from}\": a coin transfer with no other account stays; fix it in MoneyWiz"
                    ));
                    continue;
                }
                // A coin transfer goes with its other side; that account keeps
                // its coins moving as a plain row (owner, 2026-11-08: the
                // broker file already has this side's deposit or withdrawal).
                edits.push(RowEdit {
                    entity: t.entity.clone(),
                    gid: t.gid.clone(),
                    expect_amount: dollars(t.cents),
                    expect_date: t.date.to_string(),
                    amount: None,
                    category: None,
                    category_kind: None,
                    payee: None,
                    memo: None,
                    date: None,
                    delete: investment,
                    account: (!investment).then(|| target.gid.clone()),
                    unlink: investment && t.entity.starts_with("Transfer"),
                });
            }
        }
    }
    problems.dedup();
    (edits, problems)
}

/// Deletes and trades to add per MoneyWiz account, as a table: counts and
/// account names only, so the owner sees where a large plan lands before
/// the writer runs.
pub fn render_by_account(store: &Store, plan: &WriterPlan) -> String {
    // Per account: deletes, adds, and the first and last day each touches.
    let mut counts: std::collections::BTreeMap<String, (usize, usize, String, String)> =
        Default::default();
    let mut seen = |name: String, day: &str, del: bool| {
        let e = counts
            .entry(name)
            .or_insert((0, 0, day.to_string(), day.to_string()));
        if del {
            e.0 += 1
        } else {
            e.1 += 1
        }
        if day < e.2.as_str() {
            e.2 = day.to_string()
        }
        if day > e.3.as_str() {
            e.3 = day.to_string()
        }
    };
    let unknown = || "(unknown account)".to_string();
    let name_of_pk = |pk: i64| {
        store
            .accounts
            .iter()
            .find(|a| a.pk == pk)
            .map_or_else(unknown, |a| a.name.clone())
    };
    for e in plan.rows.iter().filter(|e| e.delete) {
        let name = store
            .txns
            .iter()
            .find(|t| t.gid == e.gid)
            .map_or_else(unknown, |t| name_of_pk(t.account));
        seen(name, &e.expect_date, true);
    }
    for r in plan.relinks.iter().filter(|r| r.kept_amount.is_none()) {
        let name = store
            .txns
            .iter()
            .find(|t| t.gid == r.false_gid)
            .map_or_else(unknown, |t| name_of_pk(t.account));
        seen(name, &r.false_expect_date, true);
    }
    for t in &plan.trades {
        let name = store
            .accounts
            .iter()
            .find(|a| a.gid == t.account_gid)
            .map_or_else(unknown, |a| a.name.clone());
        seen(name, &t.date, false);
    }
    if counts.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "\n| Account | Deletes | Trades to add | First day | Last day |\n|---|---:|---:|---|---|\n",
    );
    for (name, (del, add, first, last)) in &counts {
        out.push_str(&format!("| {name} | {del} | {add} | {first} | {last} |\n"));
    }
    out
}

pub fn render(r: &Resolved, plan_path: &str) -> String {
    let p = &r.plan;
    let count = |f: &dyn Fn(&RowEdit) -> bool| p.rows.iter().filter(|e| f(e)).count();
    let ops = |op: &str| p.categories.iter().filter(|c| c.op == op).count();
    let mut out = String::from("# MoneyWiz edits\n\n");
    out.push_str(&format!(
        "{} row changes{}: {} amounts, {} categories, {} payees, {} memos, {} dates, {} deletes{}\n",
        p.rows.len(),
        match r.rows_already {
            0 => String::new(),
            n => format!(" ({n} already done)"),
        },
        count(&|e| e.amount.is_some()),
        count(&|e| e.category.is_some()),
        count(&|e| e.payee.is_some()),
        count(&|e| e.memo.is_some()),
        count(&|e| e.date.is_some()),
        count(&|e| e.delete),
        match count(&|e| e.account.is_some()) {
            0 => String::new(),
            n => format!(", {n} moves to another account"),
        },
    ));
    if r.transfers > 0 {
        out.push_str(&format!(
            "{} transfers between your accounts: their plain expense and income rows go, and the next sync adds each as one transfer (what is lost: each row's category, memo, tags and any split; a pair with a split row is left alone)\n",
            r.transfers
        ));
    }
    let split = p.relinks.iter().filter(|r| r.kept_amount.is_some()).count();
    if p.relinks.len() > split {
        out.push_str(&format!(
            "{} wrong transfer links to move: each removes the false deposit and turns the plain deposit into the transfer's other side\n",
            p.relinks.len() - split
        ));
    }
    if split > 0 {
        out.push_str(&format!(
            "{split} links between two different amounts to separate: each withdrawal joins its proven deposit, and the other deposit stays with no link\n"
        ));
    }
    for (word, n) in &r.matched {
        out.push_str(&format!("recategorize \"{word}\": {n} rows\n"));
    }
    for rule in &r.rules {
        out.push_str(&format!(
            "recategorize rule #{}: {} rows\n",
            rule.rule, rule.rows
        ));
        for (account, n) in &rule.accounts {
            out.push_str(&format!("  rule #{} in {account}: {n} rows\n", rule.rule));
        }
    }
    for rf in &r.refunds {
        out.push_str(&format!(
            "refund match #{}: {} rows in {}: {} clear, {} needs a choice (several categories), {} need a choice (no purchase)\n",
            rf.rule, rf.rows, rf.from, rf.clear, rf.several, rf.none
        ));
        for (target, n) in &rf.targets {
            out.push_str(&format!(
                "  refund match #{} -> {target}: {n} rows\n",
                rf.rule
            ));
        }
    }
    out.push_str(&format!("{} opening balances\n", p.accounts.len()));
    let plural =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    let archive = p.archive.iter().filter(|a| a.archived).count();
    let show = p.archive.len() - archive;
    if archive > 0 {
        out.push_str(&format!(
            "{} to archive\n",
            plural(archive, "account", "accounts")
        ));
    }
    if show > 0 {
        out.push_str(&format!(
            "{} to show again\n",
            plural(show, "archived account", "archived accounts")
        ));
    }
    let leave_out = p.net_worth.iter().filter(|a| !a.net_worth).count();
    let count_in = p.net_worth.len() - leave_out;
    if leave_out > 0 {
        out.push_str(&format!(
            "{} to leave out of net worth\n",
            plural(leave_out, "account", "accounts")
        ));
    }
    if count_in > 0 {
        out.push_str(&format!(
            "{} to count in net worth\n",
            plural(count_in, "account", "accounts")
        ));
    }
    if r.flags_already > 0 {
        out.push_str(&format!(
            "{} already so\n",
            plural(r.flags_already, "account flag", "account flags")
        ));
    }
    if !p.trades.is_empty() {
        out.push_str(&format!("{} investment trades to add\n", p.trades.len()));
    }
    if !p.clear.is_empty() {
        out.push_str(&format!("{} pending rows to mark cleared\n", p.clear.len()));
    }
    if !p.holdings.is_empty() {
        let zero = p
            .holdings
            .iter()
            .filter(|h| h.opening != h.expect_opening)
            .count();
        let priced = p.holdings.iter().filter(|h| h.price.is_some()).count();
        let renamed = p.holdings.iter().filter(|h| h.symbol.is_some()).count();
        let renamed = if renamed > 0 {
            format!(", {renamed} renamed so MoneyWiz quotes them right")
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{} holdings: {zero} opening shares set to 0, {priced} priced at the market{renamed}\n",
            p.holdings.len()
        ));
    }
    out.push_str(&format!(
        "{} category changes: {} add, {} rename, {} delete{}\n",
        p.categories.len(),
        ops("add"),
        ops("rename"),
        ops("delete"),
        if r.already > 0 {
            format!(" ({} already there)", r.already)
        } else {
            String::new()
        }
    ));
    if !r.problems.is_empty() {
        out.push_str(&format!(
            "\n{} problems; those edits are left out:\n",
            r.problems.len()
        ));
        for pr in &r.problems {
            out.push_str(&format!("- {pr}\n"));
        }
    }
    if is_empty(p) {
        out.push_str("\nNothing to change.\n");
    } else {
        out.push_str(&format!("\nPlan saved for the writer: {plan_path}\n"));
    }
    out
}

pub fn is_empty(p: &WriterPlan) -> bool {
    p.rows.is_empty()
        && p.accounts.is_empty()
        && p.categories.is_empty()
        && p.trades.is_empty()
        && p.holdings.is_empty()
        && p.archive.is_empty()
        && p.net_worth.is_empty()
        && p.clear.is_empty()
        && p.budgets.is_empty()
        && p.new_accounts.is_empty()
        && p.to_transfers.is_empty()
        && p.relinks.is_empty()
}

/// The transfer withdrawals that can be the withdrawal side of `e` after the
/// save: in the sender's account, on the planned day, with the planned
/// amount, naming the receiving account. A reused leg keeps its id; a rebuilt
/// one has a new id, so the id is not asked for.
pub(crate) fn sent_legs<'a>(
    store: &'a Store,
    e: &'a ToTransfer,
) -> impl Iterator<Item = &'a MwTxn> {
    let pk_of = |name: &str| {
        let mut named = store.accounts.iter().filter(|a| a.name == name);
        match (named.next(), named.next()) {
            (Some(a), None) => Some(a.pk),
            _ => None,
        }
    };
    let (to, from) = (pk_of(&e.account_name), pk_of(&e.from_name));
    let day = e.from_expect_date.clone().unwrap_or_default();
    let cents_out = e.from_expect_amount.map(cents);
    let id_ok = |t: &MwTxn| match &e.from_gid {
        Some(g) if t.gid == *g => true,
        // Gone: a rebuilt withdrawal has another id, and the old one is not here.
        Some(g) => !store.txns.iter().any(|x| x.gid == *g),
        None => false,
    };
    store.txns.iter().filter(move |t| {
        t.entity == "TransferWithdrawTransaction"
            && Some(t.account) == from
            && t.other_account == to
            && t.date.to_string() == day
            && Some(t.cents) == cents_out
            && id_ok(t)
    })
}

/// After a moved link: the withdrawal and the new deposit that names it.
fn moved_leg<'a>(store: &'a Store, r: &Relink) -> Option<(&'a MwTxn, &'a MwTxn)> {
    let w = store.txns.iter().find(|t| t.gid == r.sender_gid)?;
    let d = store.txns.iter().find(|d| {
        d.entity == "TransferDepositTransaction"
            && Some(d.account) == w.other_account
            && d.other_account == Some(w.account)
            && d.cents == cents(r.expect_amount)
            && d.date.to_string() == r.expect_date
    })?;
    Some((w, d))
}

/// After the save: each planned transfer whose withdrawal side is named
/// (`from_gid`) has that side and the deposit linked to each other, both
/// ways. A link in one direction only is a half-made transfer. Needs the
/// links (`moneywiz::transfer_links`), which the store does not hold.
pub fn verify_links(
    store: &Store,
    plan: &WriterPlan,
    links: &HashMap<i64, crate::moneywiz::LinkState>,
) -> Vec<String> {
    use crate::moneywiz::LinkState::To;
    let mut bad = Vec::new();
    for (n, r) in plan.relinks.iter().enumerate() {
        let linked = moved_leg(store, r).is_some_and(|(w, d)| {
            matches!(links.get(&w.pk), Some(To(q)) if *q == d.pk)
                && matches!(links.get(&d.pk), Some(To(q)) if *q == w.pk)
        });
        let kept = store.txns.iter().find(|t| t.gid == r.false_gid);
        if r.kept_amount.is_some()
            && !kept.is_some_and(|d| {
                matches!(links.get(&d.pk), Some(crate::moneywiz::LinkState::Empty))
            })
        {
            bad.push(format!(
                "moved link #{}: the deposit that stays still has a link",
                n + 1
            ));
        }
        if !linked {
            bad.push(format!(
                "moved link #{}: the two sides are not linked to each other",
                n + 1
            ));
        }
    }
    for (n, e) in plan.to_transfers.iter().enumerate() {
        if e.from_gid.is_none() {
            continue;
        }
        let deposits: Vec<&MwTxn> = store
            .txns
            .iter()
            .filter(|t| {
                t.entity == "TransferDepositTransaction"
                    && t.date.to_string() == e.expect_date
                    && t.cents == cents(e.expect_amount)
                    && store
                        .account(t.account)
                        .is_some_and(|a| a.name == e.account_name)
            })
            .collect();
        let linked = sent_legs(store, e).any(|l| {
            deposits.iter().any(|d| {
                matches!(links.get(&l.pk), Some(To(q)) if *q == d.pk)
                    && matches!(links.get(&d.pk), Some(To(q)) if *q == l.pk)
            })
        });
        if !linked {
            bad.push(format!(
                "transfer #{}: the withdrawal side and the deposit are not linked to each other",
                n + 1
            ));
        }
    }
    bad
}

/// Checks that a store holds every change in the plan. Returns the report
/// and how many changes are missing.
pub fn verify(store: &Store, plan: &WriterPlan) -> (String, usize) {
    let mut missing = Vec::new();
    for (n, e) in plan.rows.iter().enumerate() {
        let n = n + 1;
        let found = store.txns.iter().find(|t| t.gid == e.gid);
        if e.delete {
            if found.is_some() {
                missing.push(format!("change #{n}: the row is still there"));
            }
            continue;
        }
        let Some(t) = found else {
            missing.push(format!("change #{n}: the row is gone"));
            continue;
        };
        let moved = e.account.as_ref().is_none_or(|g| {
            store
                .accounts
                .iter()
                .any(|a| a.gid == *g && a.pk == t.account)
        });
        let ok = moved
            && e.amount.is_none_or(|a| t.cents == cents(a))
            && e.category.as_ref().is_none_or(|c| t.category == *c)
            && e.category_kind
                .is_none_or(|kind| t.category_kind == Some(kind))
            && e.memo.as_ref().is_none_or(|m| t.memo == *m)
            && e.date.as_ref().is_none_or(|d| t.date.to_string() == *d)
            && e.payee
                .as_ref()
                .is_none_or(|p| t.text.to_lowercase().contains(&p.to_lowercase()));
        if !ok {
            missing.push(format!("change #{n}: the row does not show the change"));
        }
    }
    for (n, tr) in plan.trades.iter().enumerate() {
        let Some(acc) = store.accounts.iter().find(|a| a.gid == tr.account_gid) else {
            missing.push(format!("trade #{}: the account is gone", n + 1));
            continue;
        };
        let here = store.txns.iter().any(|t| {
            t.account == acc.pk
                && t.date.to_string() == tr.date
                && store.trades.get(&t.pk).is_some_and(|x| {
                    crate::moneywiz_invest::norm(&x.symbol)
                        == crate::moneywiz_invest::norm(&tr.symbol)
                        && (x.shares.abs() - tr.shares.abs()).abs() < 1e-4
                })
        });
        if !here {
            missing.push(format!("trade #{}: not in the account", n + 1));
        }
    }
    for (n, a) in plan.accounts.iter().enumerate() {
        let ok = store
            .accounts
            .iter()
            .any(|x| x.gid == a.gid && x.opening_cents == cents(a.opening));
        if !ok {
            missing.push(format!("opening balance #{}: not changed", n + 1));
        }
    }
    for (n, a) in plan.archive.iter().enumerate() {
        let ok = store
            .accounts
            .iter()
            .any(|x| x.gid == a.gid && x.archived == a.archived);
        if !ok {
            missing.push(format!("archive #{}: not changed", n + 1));
        }
    }
    for (n, a) in plan.net_worth.iter().enumerate() {
        let ok = store
            .accounts
            .iter()
            .any(|x| x.gid == a.gid && x.net_worth == a.net_worth);
        if !ok {
            missing.push(format!("net worth #{}: not changed", n + 1));
        }
    }
    for (n, a) in plan.new_accounts.iter().enumerate() {
        let ok = store
            .accounts
            .iter()
            .any(|x| x.name == a.name && !x.net_worth);
        if !ok {
            missing.push(format!("new account #{}: not there", n + 1));
        }
    }
    for (n, e) in plan.to_transfers.iter().enumerate() {
        let gone = !store.txns.iter().any(|t| t.gid == e.gid);
        // The deposit sits in the plain row's account and comes from the
        // named sender: the same day and amount elsewhere is not this row.
        let pk_of = |name: &str| {
            let mut named = store.accounts.iter().filter(|a| a.name == name);
            match (named.next(), named.next()) {
                (Some(a), None) => Some(a.pk),
                _ => None,
            }
        };
        let (to, from) = (pk_of(&e.account_name), pk_of(&e.from_name));
        let placed = to.is_some()
            && from.is_some()
            && store.txns.iter().any(|t| {
                t.entity == "TransferDepositTransaction"
                    && t.date.to_string() == e.expect_date
                    && t.cents == cents(e.expect_amount)
                    && Some(t.account) == to
                    && t.other_account == from
            });
        if !(gone && placed) {
            missing.push(format!(
                "transfer #{}: the plain row is not a transfer",
                n + 1
            ));
        }
        if e.from_gid.is_some() && sent_legs(store, e).next().is_none() {
            missing.push(format!(
                "transfer #{}: the withdrawal side is not as planned (account, day or amount)",
                n + 1
            ));
        }
    }
    for (n, r) in plan.relinks.iter().enumerate() {
        let row = |g: &str| store.txns.iter().find(|t| t.gid == g);
        let other = match r.kept_amount {
            None => row(&r.false_gid).is_none(),
            Some(a) => row(&r.false_gid)
                .is_some_and(|d| d.cents == cents(a) && d.date.to_string() == r.false_expect_date),
        };
        if !(row(&r.gid).is_none() && other && moved_leg(store, r).is_some()) {
            missing.push(format!("moved link #{}: not moved", n + 1));
        }
    }
    for (n, h) in plan.holdings.iter().enumerate() {
        let now = store.holdings.iter().find(|o| o.gid == h.gid);
        let left = now.map_or(0.0, |o| o.shares);
        let priced = h
            .price
            .is_none_or(|p| now.is_some_and(|o| (o.price - p).abs() < 1e-6));
        let named = h
            .symbol
            .as_ref()
            .is_none_or(|s| now.is_some_and(|o| o.symbol == s.trim().to_uppercase()));
        if (left - h.opening).abs() > 1e-9 || !priced || !named {
            missing.push(format!("holding #{}: not changed", n + 1));
        }
    }
    // A migration's category steps are checked as one tree (`expect_tree`):
    // a later step can rename what an earlier one added.
    let steps = if plan.expect_tree.is_some() {
        &[][..]
    } else {
        &plan.categories[..]
    };
    for (n, c) in steps.iter().enumerate() {
        let has = |p: &Vec<String>| store.categories.contains(p);
        let ok = match c.op.as_str() {
            "add" => {
                has(&c.path)
                    && c.kind.is_none_or(|kind| {
                        store
                            .path_kinds
                            .get(&c.path)
                            .is_some_and(|ks| ks.as_slice() == [kind])
                    })
            }
            "rename" => {
                let mut new = c.path.clone();
                new.pop();
                new.push(c.to.clone().unwrap_or_default());
                has(&new) && !has(&c.path)
            }
            // A typed delete leaves the twin of the other type.
            _ => match c.kind {
                Some(k) => !store
                    .path_kinds
                    .get(&c.path)
                    .is_some_and(|ks| ks.contains(&k)),
                None => !has(&c.path),
            },
        };
        if !ok {
            missing.push(format!("category change #{}: not done", n + 1));
        }
    }
    // The tree alone cannot tell which same-kind branch was renamed.
    for change in &plan.categories {
        if let Some(id) = &change.source_id {
            let mut named = store.category_nodes.values().filter(|node| &node.gid == id);
            let mut path = change.path.clone();
            path.pop();
            path.push(change.to.clone().unwrap_or_default());
            if !named.next().is_some_and(|node| node.path == path) || named.next().is_some() {
                missing.push("the selected category branch was not renamed".into());
            }
        }
    }
    if let Some(want) = &plan.expect_tree
        && crate::moneywiz_categories::fingerprint(store) != *want
    {
        missing.push("the category tree is not the one the migration expects".into());
    }
    let still = plan
        .clear
        .iter()
        .filter(|c| store.txns.iter().any(|t| t.gid == c.gid && t.pending))
        .count();
    if still > 0 {
        missing.push(format!("{still} rows still pending"));
    }
    let total = plan.rows.len()
        + plan.clear.len()
        + plan.trades.len()
        + plan.holdings.len()
        + plan.accounts.len()
        + plan.archive.len()
        + plan.net_worth.len()
        + plan.new_accounts.len()
        + plan.to_transfers.len()
        + plan.relinks.len()
        + plan.categories.len()
        + usize::from(plan.expect_tree.is_some());
    let mut out = format!(
        "Verified {} of {total} changes in {}.\n",
        total.saturating_sub(missing.len()),
        store.file_name
    );
    for m in &missing {
        out.push_str(&format!("- {m}\n"));
    }
    (out, missing.len())
}

/// What `payroll_edits` found: member rows made transfers, member rows left
/// because the label may be wrong, and employer rows (never changed).
#[derive(Debug, Default, PartialEq)]
pub struct PayrollCounts {
    pub converted: usize,
    pub unsure: usize,
    pub employer: usize,
}

/// `[moneywiz.payroll_clearing]`: in each pension account, a plain deposit
/// labelled "(member)" becomes a transfer from the clearing account; an
/// "(employer)" row stays income. The label is in MoneyWiz's own text or in the
/// bank's text for the row the sync paired with it. An old download labelled every payroll row
/// "member", so a member row counts only on a day that also holds an
/// employer row; any other member row is "unsure" and left alone. A row that
/// is already a transfer is not planned again.
pub fn payroll_edits(
    store: &Store,
    clearing: &std::collections::BTreeMap<String, String>,
    bank_text: &HashMap<i64, String>,
    plan: &mut WriterPlan,
) -> (PayrollCounts, Vec<String>) {
    let mut counts = PayrollCounts::default();
    let mut problems = Vec::new();
    for (pension, clear) in clearing {
        let account = match one_account(store, pension) {
            Ok(a) => a,
            Err(p) => {
                problems.push(p);
                continue;
            }
        };
        let named = store
            .accounts
            .iter()
            .filter(|a| a.name == clear.trim())
            .count();
        if named > 1 {
            problems.push(format!("{named} MoneyWiz accounts are named \"{clear}\""));
            continue;
        }
        let label = |t: &crate::moneywiz::MwTxn, word: &str| {
            format!(
                "{} {} {}",
                t.text,
                t.memo,
                bank_text.get(&t.pk).map_or("", String::as_str)
            )
            .to_lowercase()
            .contains(&format!("({word})"))
        };
        let rows: Vec<_> = store
            .txns
            .iter()
            .filter(|t| t.account == account.pk && t.entity == "DepositTransaction")
            .collect();
        let employer_days: BTreeSet<_> = rows
            .iter()
            .filter(|t| label(t, "employer"))
            .map(|t| t.date)
            .collect();
        counts.employer += rows.iter().filter(|t| label(t, "employer")).count();
        // A day that already holds a transfer was settled by an earlier run:
        // the sync pairs that day's equal bank rows in a new order, so a plain
        // row there may read "member" though it is the employer row.
        let settled: BTreeSet<_> = store
            .txns
            .iter()
            .filter(|t| t.account == account.pk && t.entity == "TransferDepositTransaction")
            .map(|t| t.date)
            .collect();
        let mut moved = false;
        let mut warned = false;
        let clearing_counts = store
            .accounts
            .iter()
            .any(|a| a.name == clear.trim() && a.net_worth);
        for t in rows.iter().filter(|t| label(t, "member")) {
            // Another fix (a join or a moved link) already changes this row.
            if (!t.gid.is_empty() && plan.transfer_gids().any(|g| g == t.gid))
                || plan.rows.iter().any(|r| r.gid == t.gid && r.delete)
            {
                continue;
            }
            if settled.contains(&t.date) {
                counts.employer += 1;
            } else if !employer_days.contains(&t.date) {
                counts.unsure += 1;
            } else if t.gid.is_empty() {
                problems.push("a member row has no Core Data id".into());
            } else if clearing_counts {
                // Each payroll row would lower the clearing account's balance.
                if !warned {
                    problems.push(format!(
                        "the clearing account \"{}\" is in net worth: each payroll row would lower it; use an account that is out of net worth",
                        clear.trim()
                    ));
                    warned = true;
                }
            } else {
                counts.converted += 1;
                moved = true;
                plan.to_transfers.push(ToTransfer {
                    gid: t.gid.clone(),
                    expect_amount: dollars(t.cents),
                    expect_date: t.date.to_string(),
                    from_name: clear.trim().to_string(),
                    account_name: account.name.clone(),
                    from_gid: None,
                    from_expect_amount: None,
                    from_expect_date: None,
                    fx: None,
                });
            }
        }
        if moved && named == 0 && !plan.new_accounts.iter().any(|a| a.name == clear.trim()) {
            plan.new_accounts.push(NewAccount {
                name: clear.trim().to_string(),
                currency: account.currency.clone(),
            });
        }
    }
    (counts, problems)
}
