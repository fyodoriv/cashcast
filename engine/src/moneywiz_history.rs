//! `moneywiz history`: how much was earned and spent, per year or per month
//! since a start day, from the MoneyWiz rows, in one home currency.
//!
//! Counted: every MoneyWiz row that moves money in or out of the owner's own
//! books. Never counted (their numbers are listed apart, so nothing vanishes):
//! transfers between the owner's accounts (linked transfers, the plain row
//! pairs `moneywiz::split_transfers` finds, and plain pairs found here across
//! currencies and banks a few days apart), cashcast's corrections and opening
//! rows, investment buys and sells, and rows in an account the owner does not
//! track. A refund (income row in an expense category) lowers that category's
//! spending; an expense row in an income category lowers that income line.
//!
//! Every row is converted at a rate of its own day (`fx_rates`): Bank of
//! Canada daily rates, then the sourced monthly file. A currency with no rate
//! is listed in its own units under "Not converted".
//!
//! The report holds totals, counts, account counts and category names, so it
//! passes the `agent:aggregates` gate. Only `--large` lists single rows (date,
//! account, category, amount; never the payee), and the CLI then uses the
//! stricter owner-only `agent:strategy` gate, as `charges` does.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use chrono::{Datelike, NaiveDate};

use crate::config::MoneyWiz;
use crate::fx_rates::{Basis, Rates};
use crate::inbox::Inbox;
use crate::moneywiz::{self, Leg, MwTxn, Store};
use crate::moneywiz_coverage::Coverage;
use crate::moneywiz_outliers as outliers;
use crate::strategy::py::money;

/// Connector ids whose accounts hold money an employer pays in (a pension
/// plan, a stock plan): their deposits are "Employer investments", not salary.
const EMPLOYER_PLAN_CONNECTORS: &[&str] = &["sunlife", "etrade"];

/// Two plain rows within this many days, in two accounts, are one move.
const PAIR_DAYS: i64 = 3;
/// Across two currencies the two amounts agree within this share (rates of
/// two different days, and a bank's own spread).
const PAIR_TOLERANCE: f64 = 0.03;

/// The start day when no `--since` is given: the profile's `[moneywiz] since`,
/// else the earliest MoneyWiz row.
pub fn default_since(store: &Store, profile: Option<&str>) -> Option<NaiveDate> {
    profile
        .and_then(|d| NaiveDate::parse_from_str(d, "%Y-%m-%d").ok())
        .or_else(|| store.txns.iter().map(|t| t.date).min())
}

/// How rows are grouped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum By {
    Year,
    Month,
}

/// What the owner asked for.
#[derive(Clone, Debug)]
pub struct Options {
    /// First day counted.
    pub since: NaiveDate,
    /// Last day counted (today).
    pub today: NaiveDate,
    pub by: By,
    /// List the rows counted as earned or spent at or above this many cents
    /// of the home currency (`--large`). None: no list.
    pub large_cents: Option<i64>,
}

/// What the engine knows about the rows, outside the rows themselves.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// The currency the totals are in.
    pub home: String,
    /// Plain rows (MoneyWiz keys) that are the two sides of one move between
    /// the owner's accounts, as `moneywiz::split_transfers` pairs them. A side
    /// MoneyWiz lacks is None.
    pub pairs: Vec<[Option<i64>; 2]>,
    /// Accounts the owner does not track (`[moneywiz.not_tracked]`).
    pub not_tracked: HashSet<i64>,
    /// Accounts that hold money an employer pays in: stock plan and pension.
    pub employer_accounts: HashSet<i64>,
    /// Rows a bank file or a statement backs, from `coverage`. None: coverage
    /// was not computed, so no period can be called bank-backed.
    pub bank_backed: Option<HashSet<i64>>,
    /// Rows the bank files show to be missing from their account
    /// (`moneywiz_absence`): covered days, and no bank row left for them.
    pub bank_absent: HashSet<i64>,
    /// What the own-move rule reads: the rows with an equal bank row, their
    /// marks and text, and the accounts the rule bars. The page uses the same
    /// value, so the two agree.
    pub bank_proof: crate::moneywiz_auto_pairs::PairEvidence,
    /// Matched merchant names and tentative processor clues stay in the owner view.
    pub merchants: HashMap<i64, String>,
    pub processor_hints: HashMap<i64, String>,
    /// Row GIDs the owner decided in the Fix categories view
    /// (`[moneywiz.accepted_rows]`): the check no longer asks about them.
    pub accepted_rows: HashSet<String>,
    /// Accounts the owner chose to leave out of earned and spent
    /// (`[moneywiz.accepted_accounts]`).
    pub accepted_accounts: HashSet<i64>,
    /// MoneyWiz row key -> the category the bank file gave the one bank row
    /// that equals it (only rows whose file gave a category). A category that
    /// still equals this, on a row cashcast added, came only from the import.
    pub bank_category: HashMap<i64, Vec<String>>,
    /// `[moneywiz.gift_accounts]` by account: the category path a move into
    /// or out of it gets (People/Gifts when the value is empty).
    pub gift_accounts: BTreeMap<i64, Vec<String>>,
    /// This read of the store only. A deposit never settles the linked debit.
    pub investment_gifts: HashMap<i64, NaiveDate>,
    /// MoneyWiz account to its `[moneywiz.out_of_scope]` reason. A reason that
    /// says "not in use" settles the account's off-net-worth question.
    pub account_notes: std::collections::HashMap<i64, String>,
    /// Accounts a link must not name (`moneywiz_edit::link_blocked`): the page never offers them.
    pub link_blocked: HashSet<i64>,
    pub rates: Rates,
}

/// Everything `check` reads: the open store, the context and the options.
pub struct Inputs {
    pub store: Store,
    pub ctx: Context,
    pub since: NaiveDate,
}

/// Opens MoneyWiz and builds the context the history reports read, in order:
/// the store, the start day, the inbox exports, coverage (with the trades),
/// the context and the rates. `moneywiz history` and the web app's Fix
/// categories read both call this one function, so they cannot drift.
/// `since_flag` None: the config's start day, else the earliest row.
pub fn load_inputs(
    home: &std::path::Path,
    cfg: &crate::config::Config,
    since_flag: Option<NaiveDate>,
    connectors_dir: &std::path::Path,
    today: NaiveDate,
) -> Result<Inputs, String> {
    let db = moneywiz::find_db(cfg.moneywiz.as_ref())?;
    let store = moneywiz::open(&db)?;
    let since = match since_flag {
        Some(d) => d,
        None => default_since(
            &store,
            cfg.moneywiz.as_ref().and_then(|m| m.since.as_deref()),
        )
        .ok_or("MoneyWiz holds no rows to start from; pass --since")?,
    };
    let exports = crate::shared_reads::exports(home, cfg, today)?;
    let c = crate::shared_reads::coverage(home, cfg, &store, connectors_dir, today)?;
    let mut ctx = context(
        &store,
        &exports,
        cfg.moneywiz.as_ref(),
        cfg.currencies.base.as_deref(),
        &c,
    )?;
    ctx.rates = crate::fx_rates::load(&ctx.home, &currencies(&store, since), since, today);
    Ok(Inputs { store, ctx, since })
}

/// The web app's Fix categories read: `moneywiz history --check --rows-json`
/// with its defaults (by year, no large list), as JSON text, run inside the
/// calling process so the PDF text kept by `pdf::text_of` serves the next read.
/// The caller has checked the owner's token: the text holds bank text.
pub fn rows_json(home: &std::path::Path, today: NaiveDate) -> Result<String, String> {
    let cfg = match std::fs::read_to_string(home.join("cashcast.toml")) {
        Ok(text) => crate::config::parse(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => crate::config::Config::default(),
        Err(e) => return Err(format!("cannot read cashcast.toml: {e}")),
    };
    let connectors =
        std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"));
    let i = load_inputs(home, &cfg, None, &connectors, today)?;
    let options = Options {
        since: i.since,
        today,
        by: By::Year,
        large_cents: None,
    };
    Ok(check_json(&check(&i.store, &i.ctx, &options), true).to_string())
}

impl Context {
    pub(crate) fn review_payee<'a>(&'a self, t: &'a MwTxn) -> &'a str {
        let specific = |s: &&str| {
            !matches!(
                s.trim().to_ascii_lowercase().as_str(),
                "" | "purchase"
                    | "card purchase"
                    | "payment"
                    | "deposit"
                    | "withdrawal"
                    | "paypal"
                    | "paypal payment"
                    | "payment to paypal"
            )
        };
        self.merchants
            .get(&t.pk)
            .map(String::as_str)
            .filter(specific)
            .or_else(|| Some(t.text.as_str()).filter(specific))
            .or_else(|| {
                self.bank_proof
                    .text
                    .get(&t.pk)
                    .map(String::as_str)
                    .filter(specific)
            })
            .unwrap_or("")
    }

    /// What a delete or a moved link is checked against: the card asks here,
    /// and `moneywiz edit` asks here again at preview and at apply.
    pub fn edit_proof(&self) -> crate::moneywiz_edit::RelinkProof {
        crate::moneywiz_edit::RelinkProof {
            proven: self.bank_proof.proven.keys().copied().collect(),
            absent: self.bank_absent.clone(),
        }
    }
}

/// The bank proof a delete or a moved link needs, read exactly as the card
/// reads it: a row the owner or a balance check settled is not "absent".
pub fn edit_proof(
    home: &std::path::Path,
    cfg: &crate::config::Config,
    store: &Store,
    connectors_dir: &std::path::Path,
    today: NaiveDate,
) -> Result<crate::moneywiz_edit::RelinkProof, String> {
    let exports = crate::shared_reads::exports(home, cfg, today)?;
    let c = crate::shared_reads::coverage(home, cfg, store, connectors_dir, today)?;
    let base = cfg.currencies.base.as_deref();
    Ok(context(store, &exports, cfg.moneywiz.as_ref(), base, &c)?.edit_proof())
}

/// Builds the context from the same inputs `moneywiz coverage` and the sync
/// use. `base` is `[currencies] base`; without it the home currency is the
/// one most rows are in. `coverage` is the finished `moneywiz coverage`.
/// Rates are loaded by the caller (they need the days the report covers).
pub fn context(
    store: &Store,
    inbox: &Inbox,
    cfg: Option<&MoneyWiz>,
    base: Option<&str>,
    coverage: &Coverage,
) -> Result<Context, String> {
    let plan = moneywiz::plan(store, inbox, cfg)?;
    let pairs = moneywiz::split_transfers(store, &inbox.txns, &plan)
        .into_iter()
        .map(|(a, b)| {
            let pk = |l: Leg| match l {
                Leg::Plain(pk, _) => Some(pk),
                Leg::Missing(_) => None,
            };
            [pk(a), pk(b)]
        })
        .collect();
    let mut employer_accounts: HashSet<i64> = plan
        .accounts
        .iter()
        .filter(|ap| ap.stock_plan)
        .map(|ap| ap.mw)
        .collect();
    for ac in &coverage.accounts {
        if ac
            .connector
            .as_deref()
            .is_some_and(|c| EMPLOYER_PLAN_CONNECTORS.contains(&c))
            && let Some(a) = store.accounts.iter().find(|a| a.name == ac.name)
        {
            employer_accounts.insert(a.pk);
        }
    }
    let not_tracked = store
        .accounts
        .iter()
        .filter(|a| cfg.is_some_and(|c| c.not_tracked.contains_key(&a.name)))
        .map(|a| a.pk)
        .collect();
    // A row is bank-backed when its account is in coverage, coverage ran
    // from a start day on, and the row is not listed as open there. Cash
    // wallets are not in coverage: their rows are hand entries.
    let bank_backed = coverage.since.map(|since| {
        let names: HashSet<&str> = coverage.accounts.iter().map(|a| a.name.as_str()).collect();
        let open: HashSet<i64> = coverage
            .accounts
            .iter()
            .flat_map(|a| a.dates_since.iter().map(|(pk, _)| *pk))
            .collect();
        store
            .txns
            .iter()
            .filter(|t| t.date >= since && !open.contains(&t.pk))
            .filter(|t| {
                store
                    .account(t.account)
                    .is_some_and(|a| names.contains(a.name.as_str()))
            })
            .map(|t| t.pk)
            .collect()
    });
    // The rows the own-move rule treats as bank-proven, with the same barred
    // accounts (gift, untracked, pension, employer plan).
    let bank_proof = crate::moneywiz_auto_pairs::PairEvidence::from_plan(
        &inbox.txns,
        &plan,
        store,
        cfg,
        &employer_accounts,
    );
    let merchants: HashMap<i64, String> = plan
        .accounts
        .iter()
        .flat_map(|a| &a.pairs)
        .filter(|(pk, _)| bank_proof.proven.contains_key(pk))
        .filter_map(|&(pk, i)| {
            let name = crate::moneywiz_categorize::review_merchant(inbox, inbox.txns.get(i)?)?;
            Some((pk, name.to_owned()))
        })
        .collect();
    let processor_hints = store
        .txns
        .iter()
        .filter(|t| !merchants.contains_key(&t.pk))
        .filter_map(|t| {
            crate::moneywiz_categorize::paypal_candidate(store, inbox, t)
                .map(|name| (t.pk, name.to_owned()))
        })
        .collect();
    let accepted_rows = cfg
        .map(|c| c.accepted_rows.keys().cloned().collect())
        .unwrap_or_default();
    let accepted_accounts = store
        .accounts
        .iter()
        .filter(|a| cfg.is_some_and(|c| c.accepted_accounts.contains_key(&a.name)))
        .map(|a| a.pk)
        .collect();
    let bank_category = plan
        .accounts
        .iter()
        .flat_map(|ap| &ap.pairs)
        .filter_map(|&(pk, i)| {
            let b = inbox.txns.get(i)?;
            (b.category_from_file && !b.category.is_empty()).then(|| (pk, b.category.clone()))
        })
        .collect();
    let gift_accounts = store
        .accounts
        .iter()
        .filter_map(|a| {
            let value = cfg?.gift_accounts.get(&a.name)?;
            let path: Vec<String> = value
                .split('/')
                .map(|p| p.trim().to_string())
                .filter(|p| !p.is_empty())
                .collect();
            let path = if path.is_empty() {
                vec!["People".to_string(), "Gifts".to_string()]
            } else {
                path
            };
            Some((a.pk, path))
        })
        .collect();
    let account_notes = store
        .accounts
        .iter()
        .filter_map(|a| {
            cfg.and_then(|c| c.out_of_scope.get(&a.name))
                .map(|why| (a.pk, why.clone()))
        })
        .collect();
    Ok(Context {
        home: base
            .map(|b| b.trim().to_uppercase())
            .filter(|b| !b.is_empty())
            .unwrap_or_else(|| most_rows_currency(store)),
        pairs,
        not_tracked,
        employer_accounts,
        // A row the owner or a balance check settled is not called absent.
        bank_absent: crate::moneywiz_absence::absent_rows(store, inbox, &plan)
            .into_iter()
            .filter(|pk| {
                !bank_backed
                    .as_ref()
                    .is_some_and(|b: &HashSet<i64>| b.contains(pk))
            })
            .collect(),
        bank_backed,
        bank_proof,
        merchants,
        processor_hints,
        accepted_rows,
        accepted_accounts,
        bank_category,
        gift_accounts,
        investment_gifts: moneywiz::confirmed_investment_gifts(store, cfg),
        account_notes,
        link_blocked: crate::moneywiz_edit::link_blocked(store, cfg),
        rates: Rates::default(),
    })
}

/// The currencies of the accounts with rows from `since` on, for loading rates.
pub fn currencies(store: &Store, since: NaiveDate) -> BTreeSet<String> {
    store
        .txns
        .iter()
        .filter(|t| t.date >= since)
        .filter_map(|t| store.account(t.account))
        .map(|a| a.currency.trim().to_uppercase())
        .filter(|c| !c.is_empty())
        .collect()
}

fn most_rows_currency(store: &Store) -> String {
    let mut n: BTreeMap<String, usize> = BTreeMap::new();
    for t in &store.txns {
        if let Some(a) = store.account(t.account) {
            *n.entry(a.currency.to_uppercase()).or_default() += 1;
        }
    }
    n.into_iter()
        .max_by_key(|(c, k)| (*k, std::cmp::Reverse(c.clone())))
        .map_or_else(|| "CAD".into(), |(c, _)| c)
}

/// Why a row is not counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Left {
    NotTracked,
    Correction,
    Investment,
    Transfer,
    OwnMove,
    Empty,
    OutsideInvestment,
    Loan,
}

/// Where earned money goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Line {
    Salary,
    EmployerInvestments,
    Interest,
    Other,
}

enum Class {
    Left(Left),
    /// Money in under an income line; the flag marks an expense row in an
    /// income category, which lowers the line.
    Earned(Line, bool),
    /// Money out under a top-level category; the flag marks a refund, which
    /// lowers the category.
    Spent(String, bool),
}

fn line_of(t: &MwTxn, ctx: &Context) -> Line {
    let path: Vec<String> = t.category.iter().map(|c| c.to_lowercase()).collect();
    let any = |words: &[&str]| path.iter().any(|p| words.iter().any(|w| p.contains(w)));
    let employer = path.first().is_some_and(|p| p == "employer");
    if path.iter().any(|p| p == "employer investments") {
        Line::EmployerInvestments
    } else if any(&["interest", "dividend"]) {
        Line::Interest
    } else if (employer && ctx.employer_accounts.contains(&t.account))
        || any(&["vest", "rsu", "stock", "pension"])
    {
        // Until the rows move to the "Employer investments" category, the
        // account says it: a stock plan or pension account holds no salary.
        Line::EmployerInvestments
    } else if employer && path.get(1).is_some_and(|p| p.contains("salary")) {
        Line::Salary
    } else {
        Line::Other
    }
}

/// Explicit one-sided categories from the transfer picker. Only the expected
/// direction and type qualify. A nested category with this name stays ordinary.
pub(crate) fn outside_investment(t: &MwTxn) -> bool {
    let [name] = t.category.as_slice() else {
        return false;
    };
    (t.cents > 0 && t.category_kind == Some(2) && name == "Gift for investing")
        || (t.cents < 0 && t.category_kind == Some(1) && name == "Untracked investment transfer")
}

fn classify(ctx: &Context, pair_pks: &HashSet<i64>, t: &MwTxn, today: NaiveDate) -> Class {
    if ctx.not_tracked.contains(&t.account) {
        return Class::Left(Left::NotTracked);
    }
    if t.is_correction() {
        return Class::Left(Left::Correction);
    }
    if t.entity.starts_with("Investment") {
        return Class::Left(Left::Investment);
    }
    if ctx.investment_gifts.get(&t.pk).is_some_and(|d| *d <= today) {
        return Class::Left(Left::OutsideInvestment);
    }
    if t.entity.contains("Transfer") || t.other_account.is_some() {
        return Class::Left(Left::Transfer);
    }
    if outside_investment(t) {
        return Class::Left(Left::OutsideInvestment);
    }
    if pair_pks.contains(&t.pk) {
        return Class::Left(Left::OwnMove);
    }
    if t.cents == 0 {
        return Class::Left(Left::Empty);
    }
    // Money lent is not spent and money repaid is not earned.
    if is_loan(&t.category) {
        return Class::Left(Left::Loan);
    }
    let top = || {
        t.category
            .first()
            .cloned()
            .unwrap_or_else(|| "(no category)".into())
    };
    match (t.cents > 0, t.category_kind) {
        // An income row in an expense category: a refund.
        (true, Some(1)) => Class::Spent(top(), true),
        (true, _) => Class::Earned(line_of(t, ctx), false),
        // An expense row in an income category lowers that income line.
        (false, Some(2)) => Class::Earned(line_of(t, ctx), true),
        (false, _) => Class::Spent(top(), false),
    }
}

/// A period: (year, month); the month is 0 when grouping by year.
type Period = (i32, u32);

fn period_of(d: NaiveDate, by: By) -> Period {
    match by {
        By::Year => (d.year(), 0),
        By::Month => (d.year(), d.month()),
    }
}

fn label((y, m): Period) -> String {
    if m == 0 {
        format!("{y}")
    } else {
        format!("{y}-{m:02}")
    }
}

/// Every period from `since` to `today`, so an empty one still shows.
fn periods(o: &Options) -> Vec<Period> {
    let mut out = Vec::new();
    let (mut y, mut m) = (o.since.year(), o.since.month());
    loop {
        let p = (y, if o.by == By::Month { m } else { 0 });
        if out.last() != Some(&p) {
            out.push(p);
        }
        if (y, m) >= (o.today.year(), o.today.month()) {
            break;
        }
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    out
}

/// Whole units with commas, no currency sign: each table names its currency.
fn amount(cents: i64) -> String {
    money(cents as f64 / 100.0).replacen('$', "", 1)
}

/// One row in the window, with what the report decided about it.
struct Item<'a> {
    t: &'a MwTxn,
    cur: String,
    class: Class,
    /// Home cents and the rate used; None: no rate for the currency.
    home: Option<(i64, crate::fx_rates::Rate)>,
}

#[derive(Default, Clone)]
struct Sums {
    lines: BTreeMap<Line, i64>,
    spent: BTreeMap<String, i64>,
    rows: usize,
    netted: usize,
    /// Counted rows with no bank backing.
    hand: usize,
}

impl Sums {
    fn earned(&self) -> i64 {
        self.lines.values().sum()
    }
    fn spent_total(&self) -> i64 {
        self.spent.values().sum()
    }
}

#[derive(Default, Clone)]
struct Differences {
    pairs: usize,
    corrections: usize,
    refunds: usize,
    expense_in_income: usize,
    uncategorised: usize,
    not_tracked: usize,
}

#[derive(Default, Clone)]
struct Moves {
    sync: usize,
    extra: usize,
    across: usize,
}

fn trust(s: &Sums, known: bool) -> String {
    if !known {
        "unknown (coverage not computed)".into()
    } else if s.hand == 0 {
        "bank-backed".into()
    } else {
        format!("has hand entries ({})", s.hand)
    }
}

/// Plain rows that are the two sides of one move between two accounts, which
/// `split_transfers` could not see: another currency, or no bank row to match.
/// Opposite signs in two accounts at most `PAIR_DAYS` apart, the same amount
/// (or, across currencies, the same value in the home currency within
/// `PAIR_TOLERANCE`), and the text reads like a transfer or neither row has a
/// category. Salary is never a move. The closest pairs match first; each row
/// pairs once. `relaxed` drops the text rule: the check lists those
/// candidates for the owner. Returns (out row, in row, across currencies).
fn own_moves(items: &[Item], ctx: &Context, relaxed: bool) -> Vec<(usize, usize, bool)> {
    let mut idx: Vec<usize> = (0..items.len())
        .filter(|&i| {
            let t = items[i].t;
            matches!(items[i].class, Class::Earned(..) | Class::Spent(..))
                && !crate::moneywiz_auto_pairs::purchase(&ctx.bank_proof, t)
                && matches!(
                    t.entity.as_str(),
                    "DepositTransaction" | "WithdrawTransaction"
                )
                && !t
                    .category
                    .first()
                    .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
        })
        .collect();
    idx.sort_by_key(|&i| (items[i].t.date, items[i].t.pk));
    let mut found: Vec<(i64, i64, usize, usize, bool)> = Vec::new();
    for (a, &i) in idx.iter().enumerate() {
        for &j in &idx[a + 1..] {
            let (x, y) = (&items[i], &items[j]);
            let gap = (y.t.date - x.t.date).num_days();
            if gap > PAIR_DAYS {
                break;
            }
            if x.t.account == y.t.account || (x.t.cents > 0) == (y.t.cents > 0) {
                continue;
            }
            let (out, inn) = if x.t.cents < 0 { (x, y) } else { (y, x) };
            let across = x.cur != y.cur;
            let diff = if across {
                match (&out.home, &inn.home) {
                    (Some((a, _)), Some((b, _))) if *a != 0 => {
                        let d = (a.abs() - b.abs()).abs() as f64 / a.abs() as f64;
                        if d > PAIR_TOLERANCE {
                            continue;
                        }
                        (d * 1e6) as i64
                    }
                    _ => continue,
                }
            } else if out.t.cents == -inn.t.cents {
                0
            } else {
                continue;
            };
            let both_blank = out.t.category.is_empty() && inn.t.category.is_empty();
            if !relaxed
                && !(moneywiz::reads_like_transfer(out.t)
                    || moneywiz::reads_like_transfer(inn.t)
                    || (across && both_blank))
            {
                continue;
            }
            let (oi, ni) = if x.t.cents < 0 { (i, j) } else { (j, i) };
            found.push((gap, diff, oi, ni, across));
        }
    }
    found.sort();
    let mut used: HashSet<usize> = HashSet::new();
    let mut out = Vec::new();
    for (_, _, o, n, across) in found {
        if !used.contains(&o) && !used.contains(&n) {
            used.insert(o);
            used.insert(n);
            out.push((o, n, across));
        }
    }
    out
}

/// Every row in the window, classified and converted.
fn build_items<'a>(store: &'a Store, ctx: &Context, o: &Options) -> Vec<Item<'a>> {
    let pair_pks: HashSet<i64> = ctx.pairs.iter().flatten().flatten().copied().collect();
    let mut items: Vec<Item> = Vec::new();
    for t in &store.txns {
        if t.date < o.since || t.date > o.today {
            continue;
        }
        let Some(acct) = store.account(t.account) else {
            continue;
        };
        let cur = acct.currency.trim().to_uppercase();
        let class = classify(ctx, &pair_pks, t, o.today);
        let home_amount = if cur.is_empty() {
            None
        } else {
            ctx.rates.convert(t.cents, &cur, t.date)
        };
        items.push(Item {
            t,
            cur,
            class,
            home: home_amount,
        });
    }
    items
}

/// The report.
pub fn render(store: &Store, ctx: &Context, o: &Options) -> String {
    let home = ctx.home.as_str();
    let all = periods(o);
    let known = ctx.bank_backed.is_some();

    // Pass 1: every row in the window, classified and converted.
    let mut items = build_items(store, ctx, o);

    // Pass 2: plain pairs the sync matching cannot see.
    let extra = own_moves(&items, ctx, false);
    let mut moves: BTreeMap<Period, Moves> = BTreeMap::new();
    let by_pk: BTreeMap<i64, usize> = items
        .iter()
        .enumerate()
        .map(|(i, it)| (it.t.pk, i))
        .collect();
    for pair in &ctx.pairs {
        let first = pair
            .iter()
            .flatten()
            .filter_map(|pk| by_pk.get(pk))
            .map(|&i| items[i].t.date)
            .min();
        if let Some(d) = first {
            moves.entry(period_of(d, o.by)).or_default().sync += 1;
        }
    }
    for (a, b, across) in &extra {
        let d = items[*a].t.date.min(items[*b].t.date);
        let m = moves.entry(period_of(d, o.by)).or_default();
        m.extra += 1;
        m.across += usize::from(*across);
    }
    for (a, b, _) in &extra {
        items[*a].class = Class::Left(Left::OwnMove);
        items[*b].class = Class::Left(Left::OwnMove);
    }

    // Pass 3: sums.
    let mut sums: BTreeMap<Period, Sums> = BTreeMap::new();
    let mut unconverted: BTreeMap<String, BTreeMap<Period, (i64, i64, usize)>> = BTreeMap::new();
    let mut left: BTreeMap<Period, BTreeMap<Left, usize>> = BTreeMap::new();
    // period -> (lent, repaid, rows) in the home currency
    let mut loans: BTreeMap<Period, (i64, i64, usize)> = BTreeMap::new();
    let mut gifts: BTreeMap<Period, (usize, i64)> = BTreeMap::new();
    let mut diff: BTreeMap<i32, Differences> = BTreeMap::new();
    // currency -> basis -> (rows, oldest rate day, newest rate day)
    let mut basis: BTreeMap<String, BTreeMap<Basis, (usize, NaiveDate, NaiveDate)>> =
        BTreeMap::new();
    let mut big: Vec<(&Item, i64)> = Vec::new();
    let mut big_unlisted = 0usize;
    let mut off_net_worth = BTreeSet::new();
    for it in &items {
        let t = it.t;
        let p = period_of(t.date, o.by);
        let d = diff.entry(t.date.year()).or_default();
        match &it.class {
            Class::Left(Left::OwnMove) => d.pairs += 1,
            Class::Left(Left::NotTracked) => d.not_tracked += 1,
            Class::Left(Left::Correction) if !t.category.is_empty() => d.corrections += 1,
            Class::Spent(_, true) => d.refunds += 1,
            Class::Earned(_, true) => d.expense_in_income += 1,
            _ => {}
        }
        if t.category.is_empty()
            && matches!(it.class, Class::Earned(..) | Class::Spent(..))
            && t.is_cash()
        {
            d.uncategorised += 1;
        }
        let backed = ctx.bank_backed.as_ref().is_some_and(|b| b.contains(&t.pk));
        let netted = matches!(it.class, Class::Spent(_, true) | Class::Earned(_, true));
        if let Class::Left(why) = &it.class {
            *left.entry(p).or_default().entry(*why).or_default() += 1;
            if *why == Left::OutsideInvestment && ctx.investment_gifts.contains_key(&t.pk) {
                let (rows, cents) = gifts.entry(p).or_default();
                *rows += 1;
                *cents += t.cents;
            }
            if *why == Left::Loan
                && let Some((cents, _)) = it.home
            {
                let l = loans.entry(p).or_insert((0, 0, 0));
                if cents < 0 {
                    l.0 += -cents;
                } else {
                    l.1 += cents;
                }
                l.2 += 1;
            }
            continue;
        }
        let s = sums.entry(p).or_default();
        s.rows += 1;
        s.netted += usize::from(netted);
        s.hand += usize::from(!backed);
        if store.account(t.account).is_some_and(|a| !a.net_worth) {
            off_net_worth.insert(t.account);
        }
        let Some((cents, rate)) = it.home else {
            // No rate: the row stays in its own currency, never dropped.
            let u = unconverted
                .entry(if it.cur.is_empty() {
                    "(unknown currency)".into()
                } else {
                    it.cur.clone()
                })
                .or_default()
                .entry(p)
                .or_insert((0, 0, 0));
            let (mut e, mut sp) = (u.0, u.1);
            match &it.class {
                Class::Earned(..) => e += t.cents,
                _ => sp += -t.cents,
            }
            *u = (e, sp, u.2 + 1);
            if o.large_cents.is_some() {
                big_unlisted += 1;
            }
            continue;
        };
        let b = basis
            .entry(it.cur.clone())
            .or_default()
            .entry(rate.basis)
            .or_insert((0, rate.as_of, rate.as_of));
        *b = (b.0 + 1, b.1.min(rate.as_of), b.2.max(rate.as_of));
        match &it.class {
            Class::Earned(line, _) => *s.lines.entry(*line).or_default() += cents,
            Class::Spent(top, _) => *s.spent.entry(top.clone()).or_default() += -cents,
            Class::Left(_) => {}
        }
        if let Some(min) = o.large_cents
            && cents.abs() >= min
        {
            big.push((it, cents));
        }
    }

    let unit = match o.by {
        By::Year => "year",
        By::Month => "month",
    };
    let mut out = format!(
        "# MoneyWiz history: earned and spent per {unit}\n\n\
         Rows dated {} to {}, in {home}, each converted at the rate of its own day. The first and last periods are partial.\n\n",
        o.since, o.today
    );
    let no_sums = Sums::default();
    let at = |p: &Period| sums.get(p).unwrap_or(&no_sums);

    // --- Earned and spent.
    out.push_str(&format!(
        "## Earned and spent ({home})\n\n\
         | Period | Trust | Salary | Employer investments | Interest and dividends | Other income | Earned | Spent | Net | Rows netted |\n\
         |---|---|---:|---:|---:|---:|---:|---:|---:|---:|\n"
    ));
    let mut total = Sums::default();
    let row = |name: &str, s: &Sums| {
        let line = |l: Line| amount(s.lines.get(&l).copied().unwrap_or(0));
        format!(
            "| {name} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            trust(s, known),
            line(Line::Salary),
            line(Line::EmployerInvestments),
            line(Line::Interest),
            line(Line::Other),
            amount(s.earned()),
            amount(s.spent_total()),
            amount(s.earned() - s.spent_total()),
            s.netted
        )
    };
    for p in &all {
        let s = at(p);
        out.push_str(&row(&label(*p), s));
        for (l, c) in &s.lines {
            *total.lines.entry(*l).or_default() += c;
        }
        for (k, c) in &s.spent {
            *total.spent.entry(k.clone()).or_default() += c;
        }
        total.netted += s.netted;
        total.hand += s.hand;
        total.rows += s.rows;
    }
    out.push_str(&row("**Total**", &total));
    let backed_periods = all.iter().filter(|p| known && at(p).hand == 0).count();
    out.push_str(&format!(
        "\n{backed_periods} of {} periods are bank-backed. \"Bank-backed\" means every row counted in the period has a bank row \
         (`moneywiz coverage`); \"has hand entries (N)\" counts rows with none. Rows before the profile's `since` day count as hand entries.\n\
         Employer investments are stock plan vests and employer pension contributions, kept apart from salary.\n\n",
        all.len()
    ));

    // --- Spent by category.
    let cats: BTreeSet<&String> = sums.values().flat_map(|s| s.spent.keys()).collect();
    out.push_str(&format!(
        "## Spent by top-level category ({home})\n\n| Period |"
    ));
    for c in &cats {
        out.push_str(&format!(" {c} |"));
    }
    out.push_str(" Total |\n|---|");
    for _ in &cats {
        out.push_str("---:|");
    }
    out.push_str("---:|\n");
    for p in &all {
        let s = at(p);
        out.push_str(&format!("| {} |", label(*p)));
        for c in &cats {
            out.push_str(&format!(
                " {} |",
                amount(s.spent.get(*c).copied().unwrap_or(0))
            ));
        }
        out.push_str(&format!(" {} |\n", amount(s.spent_total())));
    }
    out.push_str("| **Total** |");
    for c in &cats {
        out.push_str(&format!(
            " {} |",
            amount(total.spent.get(*c).copied().unwrap_or(0))
        ));
    }
    out.push_str(&format!(" {} |\n\n", amount(total.spent_total())));
    out.push_str(
        "A refund (an income row in an expense category) lowers that category; an expense row in an income \
         category lowers its income line. \"Rows netted\" counts both.\n\n",
    );

    // --- Lent and repaid.
    out.push_str(&format!(
        "## Lent and repaid ({home})\n\nMoney lent is not spent and money repaid is not earned, so rows in a debt or loan category are kept apart from the tables above.\n\n\
         | Period | Lent | Repaid | Net | Rows |\n|---|---:|---:|---:|---:|\n"
    ));
    let mut lt = (0, 0, 0);
    for p in &all {
        let (l, r, n) = loans.get(p).copied().unwrap_or((0, 0, 0));
        lt = (lt.0 + l, lt.1 + r, lt.2 + n);
        out.push_str(&format!(
            "| {} | {} | {} | {} | {n} |\n",
            label(*p),
            amount(l),
            amount(r),
            amount(r - l)
        ));
    }
    out.push_str(&format!(
        "| **Total** | {} | {} | {} | {} |\n\n",
        amount(lt.0),
        amount(lt.1),
        amount(lt.1 - lt.0),
        lt.2
    ));

    // --- Currencies.
    out.push_str(&format!(
        "## Currencies and rates\n\nTotals are in {home}. Each row uses the rate of its own day, never one rate for all history.\n\n"
    ));
    if basis.is_empty() {
        out.push_str("No converted rows.\n\n");
    } else {
        out.push_str(
            "| Currency | Rows | Rate source and basis | Rate days |\n|---|---:|---|---|\n",
        );
        for (cur, by_basis) in &basis {
            for (b, (n, from, to)) in by_basis {
                out.push_str(&format!(
                    "| {cur} | {n} | {} | {from} to {to} |\n",
                    ctx.rates.describe(cur, *b)
                ));
            }
        }
        out.push('\n');
    }
    if !ctx.rates.offline.is_empty() {
        out.push_str(&format!(
            "The Bank of Canada did not answer for {}: those currencies used the monthly file only.\n\n",
            ctx.rates
                .offline
                .iter()
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }

    // --- Not converted.
    out.push_str("## Not converted\n\n");
    if unconverted.is_empty() {
        out.push_str("Every counted row had a rate.\n\n");
    } else {
        out.push_str(
            "These currencies have no rate for the row's day (no Bank of Canada series and no month in \
             `knowledge/data/fx_monthly.toml`). Their rows are not in the totals above; each currency is listed in its own units.\n\n",
        );
        for (cur, by_p) in &unconverted {
            out.push_str(&format!(
                "### {cur}\n\n| Period | Earned | Spent | Net | Rows |\n|---|---:|---:|---:|---:|\n"
            ));
            let (mut e, mut s_, mut n) = (0, 0, 0);
            for p in &all {
                let Some(&(pe, ps, pn)) = by_p.get(p) else {
                    continue;
                };
                e += pe;
                s_ += ps;
                n += pn;
                out.push_str(&format!(
                    "| {} | {} | {} | {} | {pn} |\n",
                    label(*p),
                    amount(pe),
                    amount(ps),
                    amount(pe - ps)
                ));
            }
            out.push_str(&format!(
                "| **Total** | {} | {} | {} | {n} |\n\n",
                amount(e),
                amount(s_),
                amount(e - s_)
            ));
        }
    }

    // --- Moves between own accounts.
    out.push_str(
        "## Moves between your own accounts (never counted)\n\n\
         | Period | Linked transfers (rows) | Plain row pairs, sync matching | Plain row pairs, extra matching | of which across currencies |\n\
         |---|---:|---:|---:|---:|\n",
    );
    let mut mt = Moves::default();
    let mut linked_total = 0;
    for p in &all {
        let m = moves.get(p).cloned().unwrap_or_default();
        let linked = left
            .get(p)
            .and_then(|l| l.get(&Left::Transfer))
            .copied()
            .unwrap_or(0);
        linked_total += linked;
        mt.sync += m.sync;
        mt.extra += m.extra;
        mt.across += m.across;
        out.push_str(&format!(
            "| {} | {linked} | {} | {} | {} |\n",
            label(*p),
            m.sync,
            m.extra,
            m.across
        ));
    }
    out.push_str(&format!(
        "| **Total** | {linked_total} | {} | {} | {} |\n\n\
         Extra matching pairs an income row and an expense row in two accounts, at most {PAIR_DAYS} days apart, with the same \
         amount or (across currencies) the same value within {}%, when the text reads like a transfer or neither row has a category.\n\n",
        mt.sync,
        mt.extra,
        mt.across,
        (PAIR_TOLERANCE * 100.0) as i64
    ));

    if !gifts.is_empty() {
        out.push_str("## Gifts for investing\n\nMoneyWiz still links these deposits to withdrawals. Cashcast counts them separately for investments outside tracking. They do not count as earnings or settle the withdrawals.\n\n| Period | Deposits | Amount (CAD) |\n|---|---:|---:|\n");
        for (p, (rows, cents)) in gifts {
            out.push_str(&format!("| {} | {rows} | {} |\n", label(p), amount(cents)));
        }
        out.push('\n');
    }

    // --- Left out.
    let kinds = [
        (Left::Transfer, "Linked transfers"),
        (Left::OwnMove, "Own-account moves booked as plain rows"),
        (Left::Correction, "Corrections and opening rows"),
        (Left::Investment, "Investment buys and sells"),
        (Left::NotTracked, "In accounts not tracked"),
        (Left::Empty, "Zero amount"),
        (Left::Loan, "Loans lent and repaid (own table)"),
        (
            Left::OutsideInvestment,
            "Investment gifts and transfers outside tracking",
        ),
    ];
    out.push_str("## Rows never counted\n\n| Period |");
    for (_, name) in kinds {
        out.push_str(&format!(" {name} |"));
    }
    out.push_str("\n|---|");
    for _ in kinds {
        out.push_str("---:|");
    }
    out.push('\n');
    let mut left_total: BTreeMap<Left, usize> = BTreeMap::new();
    for p in &all {
        out.push_str(&format!("| {} |", label(*p)));
        for (k, _) in kinds {
            let n = left.get(p).and_then(|m| m.get(&k)).copied().unwrap_or(0);
            *left_total.entry(k).or_default() += n;
            out.push_str(&format!(" {n} |"));
        }
        out.push('\n');
    }
    out.push_str("| **Total** |");
    for (k, _) in kinds {
        out.push_str(&format!(" {} |", left_total.get(&k).copied().unwrap_or(0)));
    }
    out.push_str("\n\n");
    if !off_net_worth.is_empty() {
        out.push_str(&format!(
            "{} accounts that MoneyWiz leaves out of net worth still have counted rows. Their rows count in earned and spent: only accounts in `[moneywiz.not_tracked]` are skipped.\n\n",
            off_net_worth.len()
        ));
    }

    // --- Large rows.
    if let Some(min) = o.large_cents {
        out.push_str(&format!(
            "## Rows of {} {home} or more counted as earned or spent (private)\n\n",
            amount(min)
        ));
        big.sort_by_key(|(it, _)| (it.t.date, it.t.pk));
        const CAP: usize = 300;
        if big.is_empty() {
            out.push_str("None.\n\n");
        } else {
            out.push_str(&format!(
                "| Date | Account | Category | Amount | In {home} | Counted as |\n|---|---|---|---:|---:|---|\n"
            ));
            for (it, cents) in big.iter().take(CAP) {
                let acct = store
                    .account(it.t.account)
                    .map_or("(unknown account)".to_string(), |a| a.name.clone());
                let cat = if it.t.category.is_empty() {
                    "(no category)".to_string()
                } else {
                    it.t.category.join(" > ")
                };
                out.push_str(&format!(
                    "| {} | {acct} | {cat} | {} {} | {} | {} |\n",
                    it.t.date,
                    amount(it.t.cents),
                    it.cur,
                    amount(*cents),
                    if matches!(it.class, Class::Earned(..)) {
                        "earned"
                    } else {
                        "spent"
                    }
                ));
            }
            if big.len() > CAP {
                out.push_str(&format!("\n{} more rows not shown.\n", big.len() - CAP));
            }
            out.push('\n');
        }
        if big_unlisted > 0 {
            out.push_str(&format!(
                "{big_unlisted} rows with no rate are not listed (see Not converted).\n\n"
            ));
        }
        out.push_str(
            "Look for your own money moves that no transfer links: a deposit into an investment account, a payment to a gift account.\n\n",
        );
    } else {
        out.push_str(
            "Add `--large 5000` to list the single rows of 5,000 or more that count (owner-only: it needs the `agent:strategy` consent when an agent runs it).\n\n",
        );
    }

    // --- Why MoneyWiz's Reports tab can differ.
    out.push_str(
        "## Why MoneyWiz's Reports tab can differ\n\n\
         Rows per year that this report treats differently from a plain MoneyWiz income and expense report:\n\n\
         | Year | One move booked as two plain rows | Corrections with a category | Income rows in an expense category (refunds) | Expense rows in an income category | No category | In accounts not tracked |\n\
         |---|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut sum = Differences::default();
    for (y, d) in &diff {
        out.push_str(&format!(
            "| {y} | {} | {} | {} | {} | {} | {} |\n",
            d.pairs, d.corrections, d.refunds, d.expense_in_income, d.uncategorised, d.not_tracked
        ));
        sum.pairs += d.pairs;
        sum.corrections += d.corrections;
        sum.refunds += d.refunds;
        sum.expense_in_income += d.expense_in_income;
        sum.uncategorised += d.uncategorised;
        sum.not_tracked += d.not_tracked;
    }
    out.push_str(&format!(
        "| **Total** | {} | {} | {} | {} | {} | {} |\n\n\
         MoneyWiz's report also follows its own settings: the accounts ticked, the base currency and its stored rates, \
         and whether transfers are kept out. Compare each year's total with this table before trusting either.\n",
        sum.pairs,
        sum.corrections,
        sum.refunds,
        sum.expense_in_income,
        sum.uncategorised,
        sum.not_tracked
    ));
    out
}

// --- The statistics check ------------------------------------------------

// Outlier thresholds (`OUTLIER_*` before 2026-12-22) live in
// `moneywiz_outliers`, with the rules that settle an outlier row.

/// A row flagged for the owner: group, item index, suggested category, the
/// reason for it and the row it was matched with.
type Flagged = (
    &'static str,
    usize,
    Option<String>,
    Option<String>,
    Option<FixMatch>,
);

/// Most rows the owner list returns.
const FIX_ROWS_CAP: usize = 2000;
/// A refund is looked for in purchases up to this many days earlier.
pub const REFUND_WINDOW_DAYS: i64 = 120;
/// A payee word that this many different payees use says nothing about one row.
pub const COMMON_WORD_PAYEES: usize = 4;

/// Category names that mark money lent or repaid, by role: the debt given
/// and the debt returned.
const LOAN_WORDS: &[&str] = &["debt", "dept", "loan", "lent", "lend", "borrow", "repay"];

/// Endings a loan word may carry as a whole word ("loans", "borrowed").
const LOAN_ENDINGS: &[&str] = &[
    "", "s", "ed", "ing", "er", "ers", "or", "ors", "ment", "ments",
];

/// A category is a loan when one of its words is a loan word, whole: "Debt
/// given" and "Loans" are, "Valentine", "Calendar" and "Lentils" are not.
pub fn is_loan(path: &[String]) -> bool {
    path.iter().any(|p| {
        p.to_lowercase()
            .split(|c: char| !c.is_alphabetic())
            .any(|word| {
                word == "repaid"
                    || LOAN_WORDS.iter().any(|w| {
                        word.strip_prefix(w).is_some_and(|rest| {
                            LOAN_ENDINGS.contains(&rest) && (*w != "lent" || rest.is_empty())
                        })
                    })
            })
    })
}

/// One kind of anomaly the check finds.
#[derive(Clone, Debug)]
pub struct CheckGroup {
    pub word: &'static str,
    pub title: &'static str,
    /// A fixed plain-English reason: no amounts, no names.
    pub note: &'static str,
    pub count: usize,
    pub years: BTreeMap<i32, usize>,
    pub needs_decision: bool,
}

/// One row the owner has to decide on. Private: served only by the local
/// web app to the owner's browser (the owner token), never printed by a CLI
/// command an agent runs.
/// The row a flagged row was matched with: the other side of a pair that
/// looks like one move, or the purchase a refund undoes. Private, like the row.
#[derive(Clone, Debug)]
pub struct FixMatch {
    pub day: NaiveDate,
    pub account: String,
    pub text: String,
    pub cents: i64,
    pub currency: String,
    /// The account this row is already a transfer with, when it is one.
    pub linked: Option<String>,
    /// The row's Core Data id: a link names its other row by it.
    pub gid: String,
    /// A plain, whole row the writer can join into a transfer.
    pub linkable: bool,
    /// The category the row holds (a transfer has none, so a link drops it).
    pub category: String,
}

/// The row as the owner's page shows it beside another row.
pub fn fix_match(store: &Store, t: &MwTxn) -> FixMatch {
    FixMatch {
        day: t.date,
        account: store
            .account(t.account)
            .map_or(String::new(), |a| a.name.clone()),
        text: t.text.clone(),
        cents: t.cents,
        currency: store
            .account(t.account)
            .map_or(String::new(), |a| a.currency.clone()),
        linked: linked_of(store, t),
        gid: t.gid.clone(),
        linkable: plain_row(t),
        category: t.category.join("/"),
    }
}

/// An earlier row with the same payee text.
#[derive(Clone, Debug)]
pub struct FixBefore {
    pub day: NaiveDate,
    pub cents: i64,
    pub currency: String,
    pub category: String,
}

/// For an outlier row or month: what is usual for the category, and the
/// biggest rows that make this period large.
#[derive(Clone, Debug)]
pub struct FixUsual {
    pub category: String,
    /// `YYYY-MM` for a month, `YYYY` for a year.
    pub period: String,
    /// The period's total in the home currency.
    pub total_cents: i64,
    /// The category's median month (a month outlier only).
    pub usual_cents: Option<i64>,
    pub biggest: Vec<FixMatch>,
}

/// The story of a flagged row, so the owner can decide without opening
/// MoneyWiz or a bank. Private, like the row: only the rows JSON carries it.
#[derive(Clone, Debug, Default)]
pub struct FixStory {
    /// One sentence: money in or out, the account, who, the original text.
    pub what: String,
    /// Up to 3 rows in other accounts with the opposite sign, the same
    /// amount and a day within `LINK_DAYS`.
    pub others: Vec<FixMatch>,
    /// Why no other side may be there, when known.
    pub no_other: Option<String>,
    /// Up to 3 earlier rows with the same payee text, newest first.
    pub before: Vec<FixBefore>,
    /// Rows with the same payee text per category, most first.
    pub before_counts: Vec<(String, usize)>,
    /// What each choice does to the totals: (choice, plain sentence).
    pub effects: Vec<(String, String)>,
    pub usual: Option<FixUsual>,
    /// The decision card (`moneywiz_fix_card`).
    pub card: crate::moneywiz_fix_card::FixCard,
}

#[derive(Clone, Debug)]
pub struct FixRow {
    pub pk: i64,
    pub gid: String,
    pub entity: String,
    pub day: NaiveDate,
    pub account: String,
    pub text: String,
    pub merchant: Option<String>,
    pub bank_text: Option<String>,
    pub processor_hint: Option<String>,
    pub memo: String,
    pub cents: i64,
    pub currency: String,
    pub category: String,
    pub category_kind: Option<i64>,
    pub suggested: Option<String>,
    pub why: Option<String>,
    pub group: &'static str,
    pub matched: Option<FixMatch>,
    /// Why an automatic run leaves this row to the owner (plain words, no names).
    pub held: Option<String>,
    pub story: FixStory,
}

/// A row the owner decided, as the page lists it back (facts only).
#[derive(Clone, Debug)]
pub struct DecidedRow {
    pub gid: String,
    pub day: NaiveDate,
    pub account: String,
    pub text: String,
    pub cents: i64,
    pub currency: String,
}

#[derive(Clone, Debug)]
pub struct CheckResult {
    pub since: NaiveDate,
    pub today: NaiveDate,
    pub home: String,
    pub groups: Vec<CheckGroup>,
    /// Distinct rows in the groups that need a decision.
    pub decisions: usize,
    /// The rows of those groups (not the off-net-worth group, which is by
    /// account), one entry per row, newest first, at most `FIX_ROWS_CAP`.
    pub rows: Vec<FixRow>,
    pub rows_total: usize,
    /// Rows the owner decided (`[moneywiz.accepted_rows]`) that this read
    /// still sees: gid, day, account, text, cents, currency. They are in no
    /// group, so the page lists them from here. Private: only the rows JSON.
    pub decided_rows: Vec<DecidedRow>,
    /// Decisions whose row GID is no longer in the database.
    pub decided_missing: usize,
    /// Accounts left out of net worth that hold counted rows, by account
    /// kind: (kind, accounts, rows, needs a decision). Kinds, never names.
    pub off_kinds: Vec<(String, usize, usize, bool)>,
    /// The same accounts left out of net worth, by name: (name, kind, rows,
    /// needs a decision). Names are private: only the rows JSON carries them.
    /// The last item is the plain reason for the status (a fixed sentence).
    pub off_accounts: Vec<(String, String, usize, bool, &'static str)>,
    /// Outlier rows by reason: (reason, explained, rows). Counts only.
    pub outlier_reasons: Vec<(&'static str, bool, usize)>,
    /// Accounts outside net worth by reason: (reason, explained, rows).
    pub off_reasons: Vec<(&'static str, bool, usize)>,
    /// The own-move candidate pairs the check lists (row pks: out, in; true
    /// across two currencies). `moneywiz_pair_reasons` explains each one.
    pub pair_candidates: Vec<(i64, i64, bool)>,
    /// Outlier rows held as "reads like a move" or "possible own move" (pks).
    pub move_outliers: Vec<i64>,
}

/// Payee-like words: 4+ characters with a letter, minus words every receipt has.
pub fn payee_words(text: &str) -> BTreeSet<String> {
    const STOP: &[&str] = &[
        "refund",
        "return",
        "credit",
        "payment",
        "purchase",
        "transfer",
        "deposit",
        "etransfer",
        "visa",
        "card",
        "interac",
        "canada",
        "online",
        "point",
        "sale",
        "reversal",
        "adjustment",
        "from",
    ];
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| {
            w.chars().count() >= 4 && w.chars().any(char::is_alphabetic) && !STOP.contains(w)
        })
        .map(str::to_string)
        .collect()
}

fn median(v: &mut [i64]) -> i64 {
    v.sort_unstable();
    v[v.len() / 2]
}

#[derive(Default)]
struct Tally {
    count: usize,
    years: BTreeMap<i32, usize>,
}

impl Tally {
    fn add(&mut self, d: NaiveDate) {
        self.count += 1;
        *self.years.entry(d.year()).or_default() += 1;
    }
}

fn group_of(
    word: &'static str,
    title: &'static str,
    note: &'static str,
    tally: Tally,
    decision_group: bool,
) -> CheckGroup {
    CheckGroup {
        word,
        title,
        note,
        needs_decision: decision_group && tally.count > 0,
        count: tally.count,
        years: tally.years,
    }
}

/// The most days apart that two rows may be and still be one move.
pub const OTHER_SIDE_DAYS: i64 = 4;

/// A plain deposit or withdrawal, not split, with an id: the writer can join it.
fn plain_row(t: &MwTxn) -> bool {
    matches!(
        t.entity.as_str(),
        "DepositTransaction" | "WithdrawTransaction"
    ) && !t.split
        && !t.gid.is_empty()
}

/// The account a transfer row is a transfer with.
fn linked_of(store: &Store, t: &MwTxn) -> Option<String> {
    if !t.entity.starts_with("Transfer") {
        return None;
    }
    t.other_account
        .and_then(|p| store.account(p))
        .map(|a| a.name.clone())
}

/// Rows of the owner's other accounts that could be the other side of `t`:
/// the opposite sign, the same amount, one currency, a day within
/// `OTHER_SIDE_DAYS`. The closest days first, at most 3.
fn other_sides<'a>(
    store: &'a Store,
    by_amount: &HashMap<i64, Vec<&'a MwTxn>>,
    t: &MwTxn,
    blocked: &HashSet<i64>,
) -> Vec<&'a MwTxn> {
    let cur = store.account(t.account).map(|a| a.currency.as_str());
    let mut found: Vec<&MwTxn> = by_amount
        .get(&-t.cents)
        .map(|v| v.as_slice())
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(|o| {
            o.account != t.account
                && o.pk != t.pk
                && !blocked.contains(&o.account)
                && o.cents == -t.cents
                && (o.date - t.date).num_days().abs() <= OTHER_SIDE_DAYS
                && store.account(o.account).map(|a| a.currency.as_str()) == cur
        })
        .collect();
    found.sort_by_key(|o| ((o.date - t.date).num_days().abs(), o.date, o.pk));
    found.truncate(3);
    found
}

/// Why no other side may be there: accounts in the same currency whose rows
/// end before the row's day, so the bank file may not hold it yet.
fn stale_accounts(store: &Store, last: &BTreeMap<i64, NaiveDate>, t: &MwTxn) -> Option<String> {
    let mine = store.account(t.account)?;
    let mut stale: Vec<(NaiveDate, &str)> = last
        .iter()
        .filter(|(pk, d)| **pk != t.account && **d < t.date)
        .filter_map(|(pk, d)| store.account(*pk).map(|a| (*d, a)))
        .filter(|(_, a)| !a.archived && a.net_worth && a.currency == mine.currency)
        .map(|(d, a)| (d, a.name.as_str()))
        .collect();
    stale.sort_by(|x, y| y.cmp(x));
    stale.truncate(2);
    if stale.is_empty() {
        return None;
    }
    Some(
        stale
            .iter()
            .map(|(d, name)| {
                format!(
                    "{name} has rows only up to {}, so the other side may not be downloaded yet.",
                    d.format("%b %d, %Y")
                )
            })
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// What each choice does to the totals, in plain words. The transfer pick
/// is a real link made by `moneywiz edit`; until it is applied the row counts.
fn effects_of(t: &MwTxn, class: &Class, group: &str) -> Vec<(String, String)> {
    let under = if t.category.is_empty() {
        "under no category".to_string()
    } else {
        format!("under {}", t.category.join("/"))
    };
    let (now, kind) = match class {
        Class::Earned(_, false) => (format!("Counts as income now, {under}."), "income"),
        Class::Earned(_, true) => (
            format!("Counts against income now: an expense row {under}."),
            "income",
        ),
        Class::Spent(top, false) => (
            format!("Counts as spending in {top} now, {under}."),
            "spending",
        ),
        Class::Spent(top, true) => (
            format!("Counts as a refund now: it lowers spending in {top}."),
            "a refund",
        ),
        Class::Left(_) => ("Left out of earned and spent now.".to_string(), "left out"),
    };
    let mut leave = if matches!(class, Class::Left(_)) {
        "Nothing changes in MoneyWiz. The row stays left out of earned and spent, and the check stops asking."
            .to_string()
    } else {
        format!(
            "Nothing changes in MoneyWiz. The row counts as before, as {kind}, and the check stops asking."
        )
    };
    if group == "refund-in-income" {
        leave = "Nothing changes in MoneyWiz. The row counts as before, as income: it does not lower your spending. The check stops asking.".to_string();
    }
    let set = if matches!(class, Class::Left(_)) {
        "A new category changes nothing in the totals: the row stays left out.".to_string()
    } else {
        format!("A new category moves it to that category's total. It still counts as {kind}.")
    };
    vec![
        ("now".to_string(), now),
        ("set".to_string(), set),
        (
            "transfer".to_string(),
            "A real transfer counts as neither income nor spending. This pick links the row with its equal and opposite row when you apply the batch; until then the row still counts.".to_string(),
        ),
        ("leave".to_string(), leave),
    ]
}

/// A row the owner decided (its GID is in `[moneywiz.accepted_rows]`).
fn decided_row(ctx: &Context, gid: &str) -> bool {
    !gid.is_empty() && ctx.accepted_rows.contains(gid)
}

/// The statistics check: every kind of anomaly in the report's rows, as a
/// group with a count and a per-year split. It never holds an amount.
pub fn check(store: &Store, ctx: &Context, o: &Options) -> CheckResult {
    check_with_cap(store, ctx, o, Some(FIX_ROWS_CAP))
}

/// `check` with its own cap on the rows listed (None: every row). The page's
/// list is capped; the automatic fixes read every row.
pub fn check_with_cap(
    store: &Store,
    ctx: &Context,
    o: &Options,
    cap: Option<usize>,
) -> CheckResult {
    let mut items = build_items(store, ctx, o);
    let extra = own_moves(&items, ctx, false);
    let mut by_hand = Tally::default();
    for (a, b, _) in &extra {
        for i in [*a, *b] {
            by_hand.add(items[i].t.date);
        }
    }
    for (a, b, _) in &extra {
        items[*a].class = Class::Left(Left::OwnMove);
        items[*b].class = Class::Left(Left::OwnMove);
    }
    let candidates = own_moves(&items, ctx, true);

    // Earlier purchases by category: a refund-shaped row has one.
    let mut first_purchase: BTreeMap<&[String], NaiveDate> = BTreeMap::new();
    for t in &store.txns {
        if t.cents < 0
            && !t.category.is_empty()
            && t.category_kind != Some(2)
            && matches!(t.entity.as_str(), "WithdrawTransaction")
        {
            let e = first_purchase.entry(&t.category).or_insert(t.date);
            *e = (*e).min(t.date);
        }
    }
    // Earlier rows by payee text (exact, lower case), for "same payee before".
    let mut by_payee: BTreeMap<String, Vec<&MwTxn>> = BTreeMap::new();
    for t in store.txns.iter().filter(|t| !t.is_correction()) {
        let key = ctx.review_payee(t).trim().to_lowercase();
        if !key.is_empty() && !t.entity.starts_with("Transfer") && !outside_investment(t) {
            by_payee.entry(key).or_default().push(t);
        }
    }
    // Indexes for the story: rows by amount, the last day of each account.
    let mut by_amount: HashMap<i64, Vec<&MwTxn>> = HashMap::new();
    let mut last_day: BTreeMap<i64, NaiveDate> = BTreeMap::new();
    for t in store.txns.iter().filter(|t| !t.is_correction()) {
        if !outside_investment(t) {
            by_amount.entry(t.cents).or_default().push(t);
        }
        let e = last_day.entry(t.account).or_insert(t.date);
        *e = (*e).max(t.date);
    }
    let mut biggest_cache: HashMap<(String, i32, u32), Vec<FixMatch>> = HashMap::new();
    // Flagged rows, in priority order (a row is listed once).
    let mut flagged: Vec<Flagged> = Vec::new();
    let matched_of = |t: &MwTxn| {
        let mut m = fix_match(store, t);
        if let Some(name) = ctx.merchants.get(&t.pk) {
            m.text.clone_from(name);
        }
        m
    };
    let mut wrong = Tally::default();
    let mut refunds = Tally::default();
    let mut uncat = Tally::default();
    let mut cand = Tally::default();
    for (i, it) in items.iter().enumerate() {
        let t = it.t;
        if !matches!(
            t.entity.as_str(),
            "DepositTransaction" | "WithdrawTransaction"
        ) {
            continue;
        }
        if decided_row(ctx, &t.gid) {
            continue;
        }
        let kind_wrong = match &it.class {
            Class::Earned(_, true) => true,
            Class::Spent(_, true) => !first_purchase
                .get(t.category.as_slice())
                .is_some_and(|d| *d <= t.date),
            _ => false,
        };
        if kind_wrong {
            wrong.add(t.date);
            flagged.push(("wrong-kind", i, None, None, None));
            continue;
        }
        let counted = matches!(it.class, Class::Earned(..) | Class::Spent(..));
        let refund_named = t.cents > 0
            && t.category_kind == Some(2)
            && t.category.iter().any(|p| {
                let p = p.to_lowercase();
                p.contains("return") || p.contains("refund")
            });
        if counted && refund_named {
            refunds.add(t.date);
            // The suggestion comes from the one matcher, in `refund_fix::annotate`.
            flagged.push(("refund-in-income", i, None, None, None));
            continue;
        }
        if counted && t.category.is_empty() {
            uncat.add(t.date);
            flagged.push(("uncategorized", i, None, None, None));
        }
    }
    let mut pair_candidates: Vec<(i64, i64, bool)> = Vec::new();
    for (a, b, across) in &candidates {
        // One side decided settles the pair.
        if decided_row(ctx, &items[*a].t.gid) || decided_row(ctx, &items[*b].t.gid) {
            continue;
        }
        pair_candidates.push((items[*a].t.pk, items[*b].t.pk, *across));
        // A proven pair the rules left for the owner: one click settles it
        // (`moneywiz_auto_pairs::strong_suggestion`).
        let (strong, held) = {
            let (o, n) = if items[*a].t.cents < 0 {
                (items[*a].t, items[*b].t)
            } else {
                (items[*b].t, items[*a].t)
            };
            if *across {
                // Two currencies: rule 2b's judge, the same tests and the same
                // words as the fix preview. Links are not known here, so a
                // nearby transfer leg only makes the page offer less. With no
                // click, the page says which test held the pair.
                let links = HashMap::new();
                let judge = crate::moneywiz_auto_fx_pairs::Judge {
                    store,
                    backed: &ctx.bank_proof.proven,
                    taken: &HashSet::new(),
                    pe: &ctx.bank_proof,
                    links: &links,
                    rates: &ctx.rates,
                    barred: ctx.bank_proof.barred.clone(),
                };
                let click = judge.suggestion(o, n);
                let held = if click.is_none() {
                    Some(judge.reason(o, n).to_string())
                } else {
                    None
                };
                (click, held)
            } else {
                (
                    crate::moneywiz_auto_pairs::strong_suggestion(store, &ctx.bank_proof, o, n),
                    None,
                )
            }
        };
        for (i, other) in [(*a, *b), (*b, *a)] {
            cand.add(items[i].t.date);
            flagged.push((
                "own-move-candidate",
                i,
                strong.as_ref().map(|_| "transfer".to_string()),
                strong.clone().or(held.clone()),
                Some(matched_of(items[other].t)),
            ));
        }
    }

    // Outliers: per top-level category.
    let mut month_total: BTreeMap<(String, i32, u32), i64> = BTreeMap::new();
    let mut year_total: BTreeMap<(String, i32), (i64, usize)> = BTreeMap::new();
    for it in &items {
        if let (Class::Spent(top, _), Some((cents, _))) = (&it.class, &it.home) {
            let d = it.t.date;
            *month_total
                .entry((top.clone(), d.year(), d.month()))
                .or_default() += -cents;
            let y = year_total.entry((top.clone(), d.year())).or_default();
            y.0 += -cents;
            y.1 += 1;
        }
    }
    let mut medians: BTreeMap<&str, i64> = BTreeMap::new();
    {
        let mut per_cat: BTreeMap<&str, Vec<i64>> = BTreeMap::new();
        for ((top, _, _), total) in &month_total {
            if *total > 0 {
                per_cat.entry(top.as_str()).or_default().push(*total);
            }
        }
        for (top, mut v) in per_cat {
            if v.len() >= 6 {
                medians.insert(top, median(&mut v));
            }
        }
    }
    let (mut out_row, mut out_month) = (Tally::default(), Tally::default());
    let mut out_ok = Tally::default();
    let mut outlier_reasons = outliers::ReasonCounts::default();
    let mut move_outliers: Vec<i64> = Vec::new();
    let listed: HashSet<i64> = flagged.iter().map(|f| items[f.1].t.pk).collect();
    // Only a bank-backed, counted spending row, not listed above, may vote
    // that a payee is usual: wrong rows never vouch for each other.
    let voters: HashSet<i64> = items
        .iter()
        .filter(|it| matches!(it.class, Class::Spent(_, false)) && it.t.cents < 0)
        .filter(|it| {
            ctx.bank_backed
                .as_ref()
                .is_some_and(|b| b.contains(&it.t.pk))
                && !listed.contains(&it.t.pk)
        })
        .map(|it| it.t.pk)
        .collect();
    // First find the rows the outlier limits flag. They must not vouch for
    // each other, except for a yearly bill, which needs earlier large rows.
    struct Hit {
        i: usize,
        row: bool,
        strict: bool,
    }
    let mut hits: Vec<Hit> = Vec::new();
    for (i, it) in items.iter().enumerate() {
        let (Class::Spent(top, false), Some((cents, _))) = (&it.class, &it.home) else {
            continue;
        };
        if decided_row(ctx, &it.t.gid) {
            continue;
        }
        let d = it.t.date;
        let row_cents = -cents;
        let year = year_total.get(&(top.clone(), d.year()));
        let month = month_total.get(&(top.clone(), d.year(), d.month()));
        let med = medians.get(top.as_str());
        let row_hit = year.is_some_and(|(total, n)| outliers::row_outlier(row_cents, *total, *n));
        let month_hit = matches!((med, month), (Some(m), Some(mo)) if outliers::month_outlier(*mo, *m, row_cents));
        if !row_hit && !month_hit {
            continue;
        }
        // The stricter limits (travel, tax, small median) never un-flag a
        // row: they are one more reason to explain a bank-backed row.
        let strict_hit = (row_hit
            && year.is_some_and(|(t, n)| outliers::row_outlier_strict(top, row_cents, *t, *n)))
            || (month_hit
                && matches!((med, month), (Some(m), Some(mo)) if outliers::month_outlier_strict(top, *mo, *m, row_cents)));
        hits.push(Hit {
            i,
            row: row_hit,
            strict: strict_hit,
        });
    }
    let flagged_now: HashSet<i64> = hits.iter().map(|h| items[h.i].t.pk).collect();
    let usual_voters: HashSet<i64> = voters.difference(&flagged_now).copied().collect();
    let evidence = outliers::Evidence::with_yearly(store, &usual_voters, &voters);
    for h in &hits {
        let (i, row_hit, strict_hit) = (h.i, h.row, h.strict);
        let it = &items[i];
        let Class::Spent(top, _) = &it.class else {
            continue;
        };
        let d = it.t.date;
        // One verdict per row: settled by bank data, or held with a reason.
        let verdict = evidence.judge(
            it.t,
            top,
            ctx.bank_backed.as_ref(),
            listed.contains(&it.t.pk),
            !strict_hit,
        );
        outlier_reasons.add(verdict, 1);
        if let outliers::Verdict::Held(r) = verdict
            && (r == outliers::R_TRANSFER_TEXT || r == outliers::R_OWN_MOVE)
        {
            move_outliers.push(it.t.pk);
        }
        if verdict.is_explained() {
            out_ok.add(d);
            continue;
        }
        let why = Some(verdict.reason().to_string());
        // A row in both groups counts once, in the row group (one row decides
        // its year).
        if row_hit {
            out_row.add(d);
            flagged.push(("outlier-row", i, None, why, None));
        } else {
            out_month.add(d);
            flagged.push(("outlier-month", i, None, why, None));
        }
    }

    // Loans, hand entries, accounts left out of net worth.
    let (mut loans, mut hand, mut off) = (Tally::default(), Tally::default(), Tally::default());
    let mut kinds: BTreeMap<String, (HashSet<i64>, usize, bool)> = BTreeMap::new();
    let mut off_rows: HashSet<i64> = HashSet::new();
    let mut off_decision = false;
    let mut accounts: BTreeMap<i64, (usize, bool, &'static str)> = BTreeMap::new();
    let mut off_ok = Tally::default();
    let mut off_reasons = outliers::ReasonCounts::default();
    let mut owner_decided: HashSet<i64> = HashSet::new();
    let mut decided = Tally::default();
    let mut decided_rows: Vec<DecidedRow> = Vec::new();
    for it in &items {
        if matches!(it.class, Class::Left(Left::Loan)) {
            loans.add(it.t.date);
        }
        if !matches!(it.class, Class::Earned(..) | Class::Spent(..)) {
            continue;
        }
        if ctx
            .bank_backed
            .as_ref()
            .is_some_and(|b| !b.contains(&it.t.pk))
        {
            hand.add(it.t.date);
        }
        if decided_row(ctx, &it.t.gid) && owner_decided.insert(it.t.pk) {
            decided.add(it.t.date);
            decided_rows.push(DecidedRow {
                gid: it.t.gid.clone(),
                day: it.t.date,
                account: store
                    .account(it.t.account)
                    .map_or(String::new(), |a| a.name.clone()),
                text: ctx.merchants.get(&it.t.pk).unwrap_or(&it.t.text).clone(),
                cents: it.t.cents,
                currency: it.cur.clone(),
            });
        }
        if let Some(a) = store.account(it.t.account)
            && !a.net_worth
        {
            if ctx.accepted_accounts.contains(&a.pk) {
                if owner_decided.insert(it.t.pk) {
                    decided.add(it.t.date);
                }
                continue;
            }
            let acct = accounts.entry(a.pk).or_default();
            acct.0 += 1;
            let k = kinds.entry(a.kind.clone()).or_default();
            k.0.insert(a.pk);
            k.1 += 1;
            // Money in a bank or card account counts, yet MoneyWiz hides the
            // account: that needs a decision, unless the owner declared the
            // account not in use or it has had no row for 180 days (its past
            // rows stay counted: net worth is not earned and spent). A cash
            // wallet, a loan, an investment or an asset account is expected
            // to sit outside net worth (hand-held cash is often kept out on
            // purpose).
            if a.kind.starts_with("Bank") || a.is_card() {
                let v = outliers::judge_account(
                    ctx.account_notes.get(&a.pk).map(String::as_str),
                    last_day.get(&a.pk).copied(),
                    o.today,
                    store.balance(a.pk),
                );
                acct.2 = v.reason();
                off_reasons.add(v, 1);
                if v.is_explained() {
                    off_ok.add(it.t.date);
                    continue;
                }
                off.add(it.t.date);
                off_rows.insert(it.t.pk);
                off_decision = true;
                k.2 = true;
                acct.1 = true;
            } else {
                acct.2 = outliers::A_EXPECTED;
                off.add(it.t.date);
            }
        }
    }
    let off_tally = if off_decision {
        off
    } else {
        Tally {
            count: 0,
            years: BTreeMap::new(),
        }
    };

    // One entry per row, the first group wins, newest first.
    let mut seen_pk: HashSet<i64> = HashSet::new();
    let mut rows: Vec<FixRow> = Vec::new();
    for (group, i, suggested, why, matched) in &flagged {
        let t = items[*i].t;
        if !seen_pk.insert(t.pk) {
            continue;
        }
        let cur_of = |x: &MwTxn| {
            store
                .account(x.account)
                .map_or(String::new(), |a| a.currency.clone())
        };
        let acct = store.account(t.account).map_or("", |a| a.name.as_str());
        let mut what = format!(
            "Money {} {acct}",
            if t.cents > 0 { "came in to" } else { "left" }
        );
        if !t.text.trim().is_empty() {
            what.push_str(&format!(": {}", t.text.trim()));
        }
        what.push('.');
        if !t.memo.trim().is_empty() && t.memo.trim() != t.text.trim() {
            what.push_str(&format!(" The original text was: {}.", t.memo.trim()));
        }
        let is_purchase = |r: &MwTxn| crate::moneywiz_auto_pairs::purchase(&ctx.bank_proof, r);
        let mut sides = other_sides(store, &by_amount, t, &ctx.link_blocked);
        sides.retain(|o| !is_purchase(t) && !is_purchase(o));
        // Two currencies: the owner may also pick, by hand, a row whose
        // converted size fits within 3 % (rule 2b's own fit test).
        let mut shown: Vec<&MwTxn> = sides.clone();
        if shown.len() < 3 && !is_purchase(t) {
            let links = HashMap::new();
            let judge = crate::moneywiz_auto_fx_pairs::Judge {
                store,
                backed: &ctx.bank_proof.proven,
                taken: &HashSet::new(),
                pe: &ctx.bank_proof,
                links: &links,
                rates: &ctx.rates,
                barred: ctx.bank_proof.barred.clone(),
            };
            let mut across: Vec<&MwTxn> = judge
                .fits(t)
                .into_iter()
                .filter(|o| {
                    !is_purchase(o)
                        && !ctx.link_blocked.contains(&o.account)
                        && !shown.iter().any(|s| s.pk == o.pk)
                })
                .collect();
            across.sort_by_key(|o| ((o.date - t.date).num_days().abs(), o.date, o.pk));
            shown.extend(across);
            shown.truncate(3);
        }
        let others: Vec<FixMatch> = shown.iter().map(|o| matched_of(o)).collect();
        let no_other = if others.is_empty() {
            stale_accounts(store, &last_day, t)
        } else {
            None
        };
        let (mut suggested, mut why) = (suggested.clone(), why.clone());
        if suggested.is_none()
            && t.cents < 0
            && let Some((path, o)) = sides
                .iter()
                .find_map(|o| ctx.gift_accounts.get(&o.account).map(|p| (p, o)))
        {
            suggested = Some(path.join("/"));
            why = Some(format!(
                "the other side is in your gift account {}",
                store.account(o.account).map_or("", |a| a.name.as_str())
            ));
        }
        let mut before: Vec<&MwTxn> = by_payee
            .get(&ctx.review_payee(t).trim().to_lowercase())
            .map(|v| {
                v.iter()
                    .copied()
                    .filter(|o| o.pk != t.pk && o.date <= t.date)
                    .collect()
            })
            .unwrap_or_default();
        before.sort_by_key(|o| std::cmp::Reverse((o.date, o.pk)));
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for o in &before {
            let c = if o.category.is_empty() {
                "no category".to_string()
            } else {
                o.category.join("/")
            };
            *counts.entry(c).or_default() += 1;
        }
        let mut before_counts: Vec<(String, usize)> = counts.into_iter().collect();
        before_counts.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let usual = match (&items[*i].class, items[*i].home.is_some()) {
            (Class::Spent(top, false), true) if group.starts_with("outlier") => {
                let d = t.date;
                let month = *group == "outlier-month";
                let in_period = |x: &Item| {
                    matches!(&x.class, Class::Spent(c, _) if c == top)
                        && x.t.date.year() == d.year()
                        && (!month || x.t.date.month() == d.month())
                };
                let cache_key = (top.clone(), d.year(), if month { d.month() } else { 0 });
                if !biggest_cache.contains_key(&cache_key) {
                    let mut big: Vec<&Item> = items.iter().filter(|x| in_period(x)).collect();
                    big.sort_by_key(|x| (x.home.as_ref().map_or(0, |h| h.0), x.t.pk));
                    biggest_cache.insert(
                        cache_key.clone(),
                        big.iter().take(3).map(|x| matched_of(x.t)).collect(),
                    );
                }
                let total = if month {
                    month_total
                        .get(&(top.clone(), d.year(), d.month()))
                        .copied()
                        .unwrap_or(0)
                } else {
                    year_total.get(&(top.clone(), d.year())).map_or(0, |y| y.0)
                };
                Some(FixUsual {
                    category: top.clone(),
                    period: if month {
                        format!("{}-{:02}", d.year(), d.month())
                    } else {
                        d.year().to_string()
                    },
                    total_cents: total,
                    usual_cents: if month {
                        medians.get(top.as_str()).copied()
                    } else {
                        None
                    },
                    biggest: biggest_cache.get(&cache_key).cloned().unwrap_or_default(),
                })
            }
            _ => None,
        };
        let story = FixStory {
            what,
            others,
            no_other,
            before: before
                .iter()
                .take(3)
                .map(|o| FixBefore {
                    day: o.date,
                    cents: o.cents,
                    currency: cur_of(o),
                    category: if o.category.is_empty() {
                        "no category".to_string()
                    } else {
                        o.category.join("/")
                    },
                })
                .collect(),
            before_counts,
            effects: effects_of(t, &items[*i].class, group),
            usual,
            card: Default::default(),
        };
        rows.push(FixRow {
            pk: t.pk,
            gid: t.gid.clone(),
            entity: t.entity.clone(),
            day: t.date,
            account: store
                .account(t.account)
                .map_or(String::new(), |a| a.name.clone()),
            text: t.text.clone(),
            merchant: ctx.merchants.get(&t.pk).cloned(),
            bank_text: ctx.bank_proof.text.get(&t.pk).cloned(),
            processor_hint: ctx.processor_hints.get(&t.pk).cloned(),
            memo: t.memo.clone(),
            cents: t.cents,
            currency: items[*i].cur.clone(),
            category: t.category.join("/"),
            category_kind: t.category_kind,
            suggested,
            why,
            group,
            matched: matched.clone(),
            held: None,
            story,
        });
    }
    let rows_total = rows.len();
    rows.sort_by_key(|r| (std::cmp::Reverse(r.day), r.pk));
    crate::moneywiz_refund_fix::annotate(store, ctx, &mut rows);
    if let Some(cap) = cap {
        rows.truncate(cap);
    }
    let now: HashMap<i64, crate::moneywiz_fix_card::Now> = items
        .iter()
        .map(|it| {
            use crate::moneywiz_fix_card::Now;
            let now = match &it.class {
                Class::Earned(_, false) => Now::Income,
                Class::Earned(_, true) => Now::AgainstIncome,
                Class::Spent(_, false) => Now::Spending,
                Class::Spent(_, true) => Now::Refund,
                Class::Left(_) => Now::LeftOut,
            };
            (it.t.pk, now)
        })
        .collect();
    crate::moneywiz_fix_card::annotate(store, ctx, &now, &mut rows);
    let mut decision_pks = seen_pk;
    decision_pks.extend(off_rows);

    let mut groups = vec![
        group_of(
            "wrong-kind",
            "Expense rows in an income category, income rows in an expense category",
            "An income row in an expense category with an earlier purchase there is a refund and is fine; the rest are the wrong kind.",
            wrong,
            true,
        ),
        group_of(
            "uncategorized",
            "Rows with no category that count as earned or spent",
            "Each one counts in the totals under no category.",
            uncat,
            true,
        ),
        group_of(
            "refund-in-income",
            "Refunds still in an income category",
            "A refund belongs in the category of what it undoes, which lowers that spending.",
            refunds,
            true,
        ),
        group_of(
            "own-move-by-hand",
            "Own moves booked as plain rows, found by matching",
            "Two plain rows with the text of a transfer, one currency or the same value: the report leaves both out.",
            by_hand,
            false,
        ),
        group_of(
            "own-move-candidate",
            "Rows that look like one move between your accounts",
            "Equal and opposite amounts in two accounts a few days apart, but no text of a transfer: still counted.",
            cand,
            true,
        ),
        group_of(
            "outlier-month",
            "Rows in a month far above the category's median month",
            "The month is at least 8 times the median month of that category (16 for travel and tax), and no bank-backed usual payee explains it.",
            out_month,
            true,
        ),
        group_of(
            "outlier-row",
            "One row more than half of its category-year",
            "A single large row decides the year of its category, and no bank-backed usual payee explains it.",
            out_row,
            true,
        ),
        group_of(
            "outlier-explained",
            "Large rows a bank backs, from a payee that usually has that category",
            "Real spending, not a question: each has a bank row and either 3 or more other rows of the same payee in this category or the same yearly bill in 2 or more earlier years. Counts per reason are below.",
            out_ok,
            false,
        ),
        group_of(
            "loan",
            "Money lent and repaid",
            "Kept apart from earned and spent in its own table.",
            loans,
            false,
        ),
        group_of(
            "off-net-worth",
            "Counted rows in a bank or card account MoneyWiz leaves out of net worth",
            "Decide per account: \"stop asking\" keeps the rows in earned and spent (`[moneywiz.accepted_accounts]`); \"remove from totals\" drops them (`[moneywiz.not_tracked]`); or count the account in net worth in MoneyWiz.",
            off_tally,
            true,
        ),
        group_of(
            "off-net-worth-explained",
            "Counted rows in a bank or card account outside net worth that needs no question",
            "The account is declared not in use in `[moneywiz.out_of_scope]`, or has no row in the last 180 days. Its past rows stay counted in earned and spent.",
            off_ok,
            false,
        ),
        group_of(
            "hand-entries",
            "Counted rows with no bank row",
            "A trust note: these rows are hand entries, no bank file or statement backs them.",
            hand,
            false,
        ),
    ];
    if decided.count > 0 {
        groups.push(group_of(
            "owner-decided",
            "Rows and accounts you decided in the Fix categories view",
            "Settled by you: the check no longer asks about them. Their rows count in the totals as before.",
            decided,
            false,
        ));
    }
    let off_accounts = accounts
        .into_iter()
        .filter_map(|(pk, (rows, decision, reason))| {
            store
                .account(pk)
                .map(|a| (a.name.clone(), a.kind.clone(), rows, decision, reason))
        })
        .collect();
    CheckResult {
        since: o.since,
        today: o.today,
        home: ctx.home.clone(),
        groups,
        decisions: decision_pks.len(),
        rows,
        rows_total,
        decided_rows,
        decided_missing: {
            let known: HashSet<&str> = store.txns.iter().map(|t| t.gid.as_str()).collect();
            ctx.accepted_rows
                .iter()
                .filter(|g| !known.contains(g.as_str()))
                .count()
        },
        off_kinds: kinds
            .into_iter()
            .map(|(k, (a, n, d))| (k, a.len(), n, d))
            .collect(),
        off_accounts,
        outlier_reasons: outlier_reasons.list(),
        off_reasons: off_reasons.list(),
        pair_candidates,
        move_outliers,
    }
}

fn years_text(g: &CheckGroup) -> String {
    if g.years.is_empty() {
        "-".into()
    } else {
        g.years
            .iter()
            .map(|(y, n)| format!("{y}: {n}"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// The counts-only text of the check.
pub fn render_check(r: &CheckResult, _o: &Options) -> String {
    let mut out = format!(
        "# MoneyWiz statistics check\n\nRows dated {} to {}, as `moneywiz history` counts them, in {}. Counts only: no amount, payee or account name.\n\n\
         | Group | What | Rows | By year | Status |\n|---|---|---:|---|---|\n",
        r.since, r.today, r.home
    );
    for g in &r.groups {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            g.word,
            g.title,
            g.count,
            years_text(g),
            if g.needs_decision {
                "needs a decision"
            } else {
                "explained"
            }
        ));
    }
    out.push_str("\n");
    for g in &r.groups {
        out.push_str(&format!("- {}: {}\n", g.word, g.note));
    }
    if r.rows_total > r.rows.len() {
        out.push_str(&format!(
            "\n{} rows are left out of the row list (it shows the newest {}). The automatic fixes read every row.\n",
            r.rows_total - r.rows.len(),
            r.rows.len()
        ));
    }
    let held = crate::moneywiz_refund_fix::hold_counts(&r.rows);
    if !held.is_empty() {
        out.push_str("\nRows an automatic run leaves to the owner, by reason (counts only):\n\n");
        for (reason, n) in held {
            out.push_str(&format!("- {n} rows: {reason}\n"));
        }
    }
    if !r.off_kinds.is_empty() {
        out.push_str("\nAccounts left out of net worth that hold counted rows, by kind (a bank or card account needs a decision; the rest is expected):\n\n| Account kind | Accounts | Rows | Status |\n|---|---:|---:|---|\n");
        for (k, a, n, d) in &r.off_kinds {
            out.push_str(&format!(
                "| {k} | {a} | {n} | {} |\n",
                if *d { "needs a decision" } else { "explained" }
            ));
        }
    }
    out.push_str(&outliers::render_reasons(
        "Outlier rows by reason (counts only):",
        &r.outlier_reasons,
    ));
    out.push_str(&outliers::render_reasons(
        "Bank and card rows in accounts outside net worth, by reason (counts only):",
        &r.off_reasons,
    ));
    out.push_str(&format!("\n{} items need a decision\n", r.decisions));
    out
}

fn reasons_json(list: &[(&'static str, bool, usize)]) -> Vec<serde_json::Value> {
    list.iter()
        .map(|(reason, explained, rows)| {
            serde_json::json!({"reason": reason, "status": if *explained { "explained" } else { "held" }, "rows": rows})
        })
        .collect()
}

/// The check as JSON. Rows (private: bank text, accounts) only when asked;
/// the web app asks with the owner token.
fn match_json(m: &FixMatch) -> serde_json::Value {
    serde_json::json!({
        "day": m.day.to_string(),
        "account": m.account,
        "text": m.text,
        "cents": m.cents,
        "currency": m.currency,
        "linked": m.linked,
        "gid": m.gid,
        "linkable": m.linkable,
        "category": m.category,
    })
}

fn story_json(s: &FixStory) -> serde_json::Value {
    serde_json::json!({
        "what": s.what,
        "others": s.others.iter().map(match_json).collect::<Vec<_>>(),
        "no_other": s.no_other,
        "before": s.before.iter().map(|b| serde_json::json!({
            "day": b.day.to_string(),
            "cents": b.cents,
            "currency": b.currency,
            "category": b.category,
        })).collect::<Vec<_>>(),
        "before_counts": s.before_counts.iter().map(|(c, n)| serde_json::json!({"category": c, "count": n})).collect::<Vec<_>>(),
        "usual": s.usual.as_ref().map(|u| serde_json::json!({
            "category": u.category,
            "period": u.period,
            "total_cents": u.total_cents,
            "usual_cents": u.usual_cents,
            "biggest": u.biggest.iter().map(match_json).collect::<Vec<_>>(),
        })),
        "card": s.card,
    })
}

pub fn check_json(r: &CheckResult, with_rows: bool) -> serde_json::Value {
    let groups: Vec<serde_json::Value> = r
        .groups
        .iter()
        .map(|g| {
            serde_json::json!({
                "word": g.word,
                "title": g.title,
                "count": g.count,
                "years": g.years.iter().map(|(y, n)| (y.to_string(), *n)).collect::<BTreeMap<_, _>>(),
                "status": if g.needs_decision { "needs-decision" } else { "explained" },
                "note": g.note,
            })
        })
        .collect();
    let mut v = serde_json::json!({
        "since": r.since.to_string(),
        "today": r.today.to_string(),
        "home": r.home,
        "decisions": r.decisions,
        "rows_total": r.rows_total,
        "off_net_worth_kinds": r.off_kinds.iter().map(|(k, a, n, d)| serde_json::json!({"kind": k, "accounts": a, "rows": n, "needs_decision": d})).collect::<Vec<_>>(),
        "groups": groups,
        "outlier_reasons": reasons_json(&r.outlier_reasons),
        "off_net_worth_reasons": reasons_json(&r.off_reasons),
    });
    if with_rows {
        v["off_net_worth_accounts"] = r
            .off_accounts
            .iter()
            .map(|(name, kind, rows, d, reason)| {
                serde_json::json!({"account": name, "kind": kind, "rows": rows, "needs_decision": d, "reason": reason})
            })
            .collect();
        v["decided_rows"] = r
            .decided_rows
            .iter()
            .map(|d| {
                serde_json::json!({
                    "gid": d.gid, "day": d.day.to_string(), "account": d.account,
                    "text": d.text, "cents": d.cents, "currency": d.currency,
                })
            })
            .collect();
        v["decided_missing"] = serde_json::json!(r.decided_missing);
        let mut rows: Vec<serde_json::Value> = r
            .rows
            .iter()
            .map(|x| {
                serde_json::json!({
                    "pk": x.pk,
                    "gid": x.gid,
                    "entity": x.entity,
                    "day": x.day.to_string(),
                    "account": x.account,
                    "text": x.text,
                    "merchant": x.merchant,
                    "bank_text": x.bank_text,
                    "processor_hint": x.processor_hint,
                    "memo": x.memo,
                    "cents": x.cents,
                    "currency": x.currency,
                    "category": x.category,
                    "category_kind": x.category_kind,
                    "suggested": x.suggested,
                    "why": x.why,
                    "group": x.group,
                    "held": x.held,
                    "matched": x.matched.as_ref().map(match_json),
                    "story": story_json(&x.story),
                })
            })
            .collect();
        v["card_texts"] = crate::moneywiz_fix_card::share_texts(&mut rows).into();
        v["rows"] = rows.into();
    }
    v
}
