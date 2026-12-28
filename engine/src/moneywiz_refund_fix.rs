//! Settles the check's refund-in-income, wrong-kind and no-category rows when
//! the evidence fits exactly one answer, and says why when it does not.
//!
//! A rule acts only when MoneyWiz's own rows give one answer:
//!
//! - a refund (money in) moves to the category of the one earlier purchase with
//!   the same payee, the same amount and the same account; else to the one
//!   category all earlier purchases of that payee share;
//! - a row with no category takes the category every other row with the same
//!   payee text has, when it is a category of the right kind (expense for money
//!   out, income for money in);
//! - a wrong-kind row follows the same two rules.
//!
//! Anything else is held, with a plain reason the owner can read. The reasons
//! carry no names or amounts, so counts per reason can be printed. A row the
//! owner decided (`[moneywiz.accepted_rows]`) never reaches the check's rows,
//! and a category already planned for a row (the owner's edits file, a gift
//! account) is never replaced here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use crate::moneywiz::{ADDED_MEMO, MwTxn, Store, category_from_import, same_category};
use crate::moneywiz_edit::{RowEdit, WriterPlan};
use crate::moneywiz_history::{
    COMMON_WORD_PAYEES, Context, FixRow, REFUND_WINDOW_DAYS, fix_match, is_loan, payee_words,
};

/// Held reasons, in the owner's words.
pub const PAYMENT_OR_TRANSFER: &str = "looks like a payment or a transfer";
pub const CASH_BACK: &str =
    "looks like cash back or a statement credit, not a refund of one purchase";
pub const NO_PURCHASE: &str = "no earlier purchase with the same payee";
pub const TOO_OLD: &str = "purchase is too long ago";
pub const SEVERAL: &str = "earlier purchases of this payee are in several categories";
pub const BIGGER: &str = "the refund is larger than any earlier purchase with this payee";
pub const OVER: &str = "refunds of this purchase add up to more than it cost";
pub const ONE_OTHER_ACCOUNT: &str =
    "one earlier purchase with this payee, in another account: not enough to act";
pub const NO_WORDS: &str = "the text names no payee";
pub const SHORT_TEXT: &str = "the refund text is shorter than the purchase name, and fewer than 2 purchases in one category agree";
pub const OWNER_CHOSE: &str = "the owner chose this category";
pub const NO_OTHER_ROW: &str = "no other row has this payee text";
pub const FEW_ROWS: &str = "fewer than 2 other rows have this payee text";
pub const OTHER_KIND: &str =
    "this payee text is filed under a category of the other kind (money in or out)";
pub const LOAN: &str = "the matching category is for loans or debts";
pub const NOT_PLAIN: &str = "a split, investment or correction row";
pub const INCOME_NO_EVIDENCE: &str = "money in under an expense category, and no earlier purchase of this payee shows where it belongs";
pub const EXPENSE_IN_INCOME: &str = "money out under an income category, and no other row with this payee text shows the expense category";

/// What to do with one flagged row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Set this category (the kind is set when two categories share the path).
    Set {
        path: Vec<String>,
        kind: Option<i64>,
        why: String,
        /// The earlier purchase a refund undoes (its row key), when there is one.
        purchase: Option<i64>,
    },
    /// Leave the row to the owner, for this reason.
    Hold(&'static str),
    /// Not one of the three groups this file settles.
    Other,
}

/// Words on a statement line that is money back from the bank or card, not a
/// refund from a shop.
const CASH_BACK_WORDS: &[&str] = &[
    "cash back",
    "cashback",
    "cash-back",
    "statement credit",
    "reward",
    "rebate",
];

/// Words on a payment or a transfer line, whatever the account.
const PAYMENT_WORDS: &[&str] = &[
    "payment",
    "paiement",
    "pymt",
    "autopay",
    "thank you",
    "transfer",
    "virement",
];

/// A top-level category that says "money came back", not a choice of the owner.
const GENERIC: [&str; 4] = ["return", "returns", "refund", "refunds"];

fn looks_like_payment(t: &MwTxn) -> bool {
    let text = t.text.to_lowercase();
    if text.contains("transfer") || text.contains("virement") {
        return true;
    }
    !text.contains("refund")
        && !text.contains("return")
        && PAYMENT_WORDS.iter().any(|w| text.contains(w))
}

fn looks_like_cash_back(t: &MwTxn) -> bool {
    let text = t.text.to_lowercase();
    CASH_BACK_WORDS.iter().any(|w| text.contains(w))
}

fn is_generic(path: &[String]) -> bool {
    matches!(path, [p] if GENERIC.contains(&p.to_lowercase().as_str()))
}

/// One earlier purchase and its payee words.
struct Purchase<'a> {
    t: &'a MwTxn,
    words: BTreeSet<String>,
}

/// Accounts whose rows are no evidence: the owner does not track them
/// (`[moneywiz.not_tracked]`) or they hold money for someone else
/// (`[moneywiz.gift_accounts]`).
pub fn no_evidence_accounts(store: &Store, cfg: Option<&crate::config::MoneyWiz>) -> HashSet<i64> {
    store
        .accounts
        .iter()
        .filter(|a| {
            cfg.is_some_and(|c| {
                c.not_tracked.contains_key(&a.name) || c.gift_accounts.contains_key(&a.name)
            })
        })
        .map(|a| a.pk)
        .collect()
}

/// The data the rules read, built once per store. One matcher serves the
/// check's suggestions, the automatic fixes and the `[[refund_match]]` rule.
pub struct Evidence<'a> {
    store: &'a Store,
    window: i64,
    /// MoneyWiz row key -> the category the bank file gave the equal bank row.
    bank_cats: Option<&'a HashMap<i64, Vec<String>>>,
    text_of: Box<dyn Fn(&MwTxn) -> String + 'a>,
    by_pk: HashMap<i64, usize>,
    purchases: Vec<Purchase<'a>>,
    /// Word -> purchases that hold it.
    by_word: HashMap<String, Vec<usize>>,
    /// Money-in rows with payee words, by word: refunds already booked.
    credits: Vec<Purchase<'a>>,
    credit_by_word: HashMap<String, Vec<usize>>,
    common: BTreeSet<String>,
    /// Lower-case payee text -> rows with a category.
    by_text: HashMap<String, Vec<usize>>,
}

impl<'a> Evidence<'a> {
    pub fn new(store: &'a Store, ctx: &'a Context) -> Self {
        Self::with_skip(store, ctx, &HashSet::new())
    }

    /// The same, without the rows a plan already deletes or recategorizes
    /// (`skip`, by row key): they are no evidence.
    pub fn with_skip(store: &'a Store, ctx: &'a Context, skip: &HashSet<i64>) -> Self {
        let no_evidence: HashSet<i64> = ctx
            .not_tracked
            .iter()
            .chain(ctx.gift_accounts.keys())
            .copied()
            .collect();
        Self::with(
            store,
            Some(&ctx.bank_category),
            REFUND_WINDOW_DAYS,
            Box::new(|t: &MwTxn| t.text.clone()),
            &no_evidence,
            skip,
        )
    }

    /// The same matcher with its own window and text (the `[[refund_match]]`
    /// rule reads the bank's text and the memo too).
    pub fn with(
        store: &'a Store,
        bank_cats: Option<&'a HashMap<i64, Vec<String>>>,
        window: i64,
        text_of: Box<dyn Fn(&MwTxn) -> String + 'a>,
        no_evidence_accounts: &HashSet<i64>,
        skip: &HashSet<i64>,
    ) -> Self {
        let usable = |t: &MwTxn| {
            !no_evidence_accounts.contains(&t.account)
                && !skip.contains(&t.pk)
                && !crate::moneywiz_history::outside_investment(t)
        };
        let by_pk = store
            .txns
            .iter()
            .enumerate()
            .map(|(i, t)| (t.pk, i))
            .collect();
        let purchases: Vec<Purchase> = store
            .txns
            .iter()
            .filter(|t| {
                t.cents < 0
                    && !t.category.is_empty()
                    && t.category_kind != Some(2)
                    && t.entity == "WithdrawTransaction"
                    && usable(t)
            })
            .map(|t| Purchase {
                t,
                words: payee_words(&text_of(t)),
            })
            .collect();
        // A word is generic when many different payees use it. One payee that
        // repeats (a rent service, every month) does not make its word generic.
        let mut payees: BTreeMap<&str, HashSet<&BTreeSet<String>>> = BTreeMap::new();
        for p in &purchases {
            for w in &p.words {
                payees.entry(w.as_str()).or_default().insert(&p.words);
            }
        }
        let common: BTreeSet<String> = payees
            .into_iter()
            .filter(|(_, n)| n.len() >= COMMON_WORD_PAYEES)
            .map(|(w, _)| w.to_string())
            .collect();
        let mut by_word: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, p) in purchases.iter().enumerate() {
            for w in &p.words {
                by_word.entry(w.clone()).or_default().push(i);
            }
        }
        let credits: Vec<Purchase> = store
            .txns
            .iter()
            .filter(|t| {
                t.cents > 0
                    && matches!(
                        t.entity.as_str(),
                        "DepositTransaction" | "RefundTransaction"
                    )
                    && !looks_like_payment(t)
                    && !looks_like_cash_back(t)
            })
            .map(|t| Purchase {
                t,
                words: payee_words(&text_of(t))
                    .into_iter()
                    .filter(|w| !common.contains(w))
                    .collect(),
            })
            .filter(|p| !p.words.is_empty())
            .collect();
        let mut credit_by_word: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, c) in credits.iter().enumerate() {
            for w in &c.words {
                credit_by_word.entry(w.clone()).or_default().push(i);
            }
        }
        let mut by_text: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, t) in store.txns.iter().enumerate() {
            if !t.category.is_empty() && !t.text.trim().is_empty() && usable(t) {
                by_text
                    .entry(t.text.trim().to_lowercase())
                    .or_default()
                    .push(i);
            }
        }
        Evidence {
            store,
            window,
            bank_cats,
            text_of,
            by_pk,
            purchases,
            by_word,
            credits,
            credit_by_word,
            common,
            by_text,
        }
    }

    fn kind_for(&self, path: &[String], kind: Option<i64>) -> Option<i64> {
        // Two categories of one path (an expense and an income one): name the kind.
        let shared = self.store.path_kinds.get(path).is_some_and(|k| k.len() > 1);
        if shared { kind } else { None }
    }

    fn currency(&self, t: &MwTxn) -> Option<&str> {
        self.store.account(t.account).map(|a| a.currency.as_str())
    }

    fn bank_category(&self, t: &MwTxn) -> Option<&[String]> {
        self.bank_cats.and_then(|m| m.get(&t.pk)).map(Vec::as_slice)
    }

    /// The category of this row came only from the import (one test, shared
    /// with the auto-settle rules). No bank pair: not known, so false.
    fn from_import_only(&self, t: &MwTxn) -> bool {
        category_from_import(t, self.bank_category(t))
    }

    /// Does this row vote on the category of other rows with its text? A row
    /// cashcast added votes only when its bank category is known and differs
    /// from its category now: the owner changed it.
    fn votes(&self, t: &MwTxn) -> bool {
        if crate::moneywiz_history::outside_investment(t) {
            return false;
        }
        !t.memo.starts_with(ADDED_MEMO)
            || self
                .bank_category(t)
                .is_some_and(|b| !same_category(b, &t.category))
    }

    /// May a rule replace this row's category? Only an empty one, the generic
    /// top-level Return or Refund, or one cashcast itself set.
    fn may_replace(&self, t: &MwTxn) -> bool {
        t.category.is_empty() || is_generic(&t.category) || self.from_import_only(t)
    }

    /// The refund rule: where money in from a shop belongs. It holds generic
    /// text, then needs every payee word of the refund to be on the purchase.
    pub fn refund(&self, t: &MwTxn) -> Decision {
        if looks_like_payment(t) {
            return Decision::Hold(PAYMENT_OR_TRANSFER);
        }
        if looks_like_cash_back(t) {
            return Decision::Hold(CASH_BACK);
        }
        let words: BTreeSet<String> = payee_words(&(self.text_of)(t))
            .into_iter()
            .filter(|w| !self.common.contains(w))
            .collect();
        let Some(first) = words.iter().next() else {
            return Decision::Hold(NO_WORDS);
        };
        let cur = self.currency(t);
        let same_payee: Vec<&Purchase> = self
            .by_word
            .get(first.as_str())
            .into_iter()
            .flatten()
            .map(|&i| &self.purchases[i])
            .filter(|p| {
                p.t.date <= t.date
                    && self.currency(p.t) == cur
                    && words.iter().all(|w| p.words.contains(w))
            })
            .collect();
        if same_payee.is_empty() {
            return Decision::Hold(NO_PURCHASE);
        }
        let in_window: Vec<&&Purchase> = same_payee
            .iter()
            .filter(|p| (t.date - p.t.date).num_days() <= self.window)
            .collect();
        if in_window.is_empty() {
            return Decision::Hold(TOO_OLD);
        }
        let big: Vec<&&&Purchase> = in_window.iter().filter(|p| -p.t.cents >= t.cents).collect();
        if big.is_empty() {
            return Decision::Hold(BIGGER);
        }
        // Refunds already booked for these purchases count against them: the
        // one that goes over what was paid is held.
        let paid: i64 = in_window.iter().map(|p| -p.t.cents).sum();
        let mut seen_credit: HashSet<i64> = HashSet::new();
        let mut back = 0;
        for p in &in_window {
            for w in &p.words {
                for &i in self.credit_by_word.get(w.as_str()).into_iter().flatten() {
                    let c = &self.credits[i];
                    if c.t.pk != t.pk
                        && (c.t.date, c.t.pk) < (t.date, t.pk)
                        && c.t.date >= p.t.date
                        && self.currency(c.t) == cur
                        && c.words.iter().all(|x| p.words.contains(x))
                        && seen_credit.insert(c.t.pk)
                    {
                        back += c.t.cents;
                    }
                }
            }
        }
        if t.cents > paid - back {
            return Decision::Hold(OVER);
        }
        let latest = |ps: &[&&&Purchase]| {
            ps.iter()
                .map(|p| p.t)
                .max_by_key(|p| (p.date, p.pk))
                .map(|p| p.pk)
        };
        // A purchase named by more words than the refund ("COSTCO GAS" for a
        // "COSTCO" refund) is a looser match.
        let own: BTreeSet<String> = payee_words(&(self.text_of)(t));
        let loose = big.iter().any(|p| {
            p.words
                .iter()
                .any(|w| !own.contains(w) && !self.common.contains(w))
        });
        // A full refund: one purchase, same account, same amount.
        let exact: Vec<&&&&Purchase> = big
            .iter()
            .filter(|p| p.t.account == t.account && -p.t.cents == t.cents)
            .collect();
        if let [one] = exact[..]
            && !loose
        {
            let p = one.t;
            if is_loan(&p.category) {
                return Decision::Hold(LOAN);
            }
            return Decision::Set {
                path: p.category.clone(),
                kind: self.kind_for(&p.category, p.category_kind),
                why: "the one earlier purchase with the same payee, amount and account".into(),
                purchase: Some(p.pk),
            };
        }
        // Else every fitting purchase shares one category, and the purchase
        // is in the same account or at least two purchases agree.
        let cats: BTreeSet<(&Vec<String>, Option<i64>)> = big
            .iter()
            .map(|p| (&p.t.category, p.t.category_kind))
            .collect();
        match cats.iter().collect::<Vec<_>>()[..] {
            [(path, kind)] => {
                if loose && big.len() < 2 {
                    return Decision::Hold(SHORT_TEXT);
                }
                if !(big.iter().any(|p| p.t.account == t.account) || big.len() >= 2) {
                    return Decision::Hold(ONE_OTHER_ACCOUNT);
                }
                if is_loan(path) {
                    return Decision::Hold(LOAN);
                }
                Decision::Set {
                    path: (*path).clone(),
                    kind: self.kind_for(path, *kind),
                    why: "every earlier purchase with this payee is in this category".into(),
                    purchase: latest(&big),
                }
            }
            _ => Decision::Hold(SEVERAL),
        }
    }

    /// The same-text rule: the one category at least two other rows with this
    /// payee text have. A row whose category came only from the import does not vote.
    fn same_text(&self, t: &MwTxn, none: &'static str) -> Decision {
        let key = t.text.trim().to_lowercase();
        if matches!(
            key.as_str(),
            "" | "purchase" | "card purchase" | "paypal" | "paypal payment" | "payment to paypal"
        ) {
            return Decision::Hold(none);
        }
        let mut cats: BTreeMap<(Vec<String>, Option<i64>), usize> = BTreeMap::new();
        for other in self
            .by_text
            .get(&key)
            .into_iter()
            .flatten()
            .map(|&i| &self.store.txns[i])
            .filter(|o| o.pk != t.pk && self.votes(o))
        {
            *cats
                .entry((other.category.clone(), other.category_kind))
                .or_default() += 1;
        }
        let want = if t.cents < 0 { 1 } else { 2 };
        let right: Vec<_> = cats.iter().filter(|((_, k), _)| *k == Some(want)).collect();
        match (cats.len(), right.len()) {
            (0, _) => Decision::Hold(none),
            (1, 1) => {
                let ((path, kind), n) = right[0];
                if is_loan(path) {
                    return Decision::Hold(LOAN);
                }
                if *n < 2 {
                    return Decision::Hold(FEW_ROWS);
                }
                Decision::Set {
                    path: path.clone(),
                    kind: self.kind_for(path, *kind),
                    why: format!("the same payee text is in this category in {n} other rows"),
                    purchase: None,
                }
            }
            (1, 0) => Decision::Hold(OTHER_KIND),
            _ => Decision::Hold(SEVERAL),
        }
    }

    /// The decision for one flagged row. The check's suggestion and the fix
    /// both come from here.
    pub fn decide(&self, row: &FixRow) -> Decision {
        if !matches!(
            row.group,
            "refund-in-income" | "wrong-kind" | "uncategorized"
        ) {
            return Decision::Other;
        }
        let Some(t) = self.by_pk.get(&row.pk).map(|&i| &self.store.txns[i]) else {
            return Decision::Other;
        };
        if t.gid.is_empty() || t.split || t.holding.is_some() || t.is_correction() {
            return Decision::Hold(NOT_PLAIN);
        }
        if looks_like_payment(t) {
            return Decision::Hold(PAYMENT_OR_TRANSFER);
        }
        if payee_words(&(self.text_of)(t)).is_empty() {
            return Decision::Hold(NO_WORDS);
        }
        if !self.may_replace(t) {
            return Decision::Hold(OWNER_CHOSE);
        }
        match row.group {
            "refund-in-income" => self.refund(t),
            "uncategorized" => self.same_text(t, NO_OTHER_ROW),
            // Wrong kind: money in under an expense category is a refund with
            // no purchase there; money out under an income category follows its payee text.
            _ if t.cents > 0 && t.category_kind != Some(2) => match self.refund(t) {
                Decision::Set { path, .. } if path == t.category => {
                    Decision::Hold(INCOME_NO_EVIDENCE)
                }
                Decision::Hold(r) if r == NO_PURCHASE => Decision::Hold(INCOME_NO_EVIDENCE),
                d => d,
            },
            _ if t.cents < 0 && t.category_kind == Some(2) => {
                match self.same_text(t, EXPENSE_IN_INCOME) {
                    Decision::Hold(r) if r == NO_OTHER_ROW => Decision::Hold(EXPENSE_IN_INCOME),
                    d => d,
                }
            }
            _ => Decision::Hold(NOT_PLAIN),
        }
    }
}

/// Sets the suggestion or the held reason on the check's rows, so the owner's
/// page shows what an automatic run would do and why it would not. The rows
/// of these three groups get their suggestion only from here.
pub fn annotate(store: &Store, ctx: &Context, rows: &mut [FixRow]) {
    let ev = Evidence::new(store, ctx);
    for r in rows {
        match ev.decide(r) {
            Decision::Set {
                path,
                why,
                purchase,
                ..
            } => {
                r.suggested = Some(path.join("/"));
                r.why = Some(why);
                r.held = None;
                r.matched = purchase
                    .and_then(|pk| ev.by_pk.get(&pk))
                    .map(|&i| &store.txns[i])
                    .map(|p| {
                        let mut matched = fix_match(store, p);
                        if let Some(name) = ctx.merchants.get(&p.pk) {
                            matched.text.clone_from(name);
                        }
                        matched
                    });
            }
            // `check` sets no suggestion for these groups. One may come from the
            // gift-account rule (a move into a gift account): `gift_edits` applies it.
            Decision::Hold(reason) => r.held = Some(reason.to_string()),
            Decision::Other => {}
        }
    }
}

/// Counts of an automatic run, for the preview. No names, no amounts.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Counts {
    pub set: usize,
    /// The row already has a category planned (the owner's edits, a gift account).
    pub already_planned: usize,
    pub held: BTreeMap<&'static str, usize>,
}

/// Plans the category of every row the rules settle, through the one writer.
/// A row with a category already planned, or planned for deletion, is left as planned.
pub fn edits(
    store: &Store,
    ctx: &Context,
    rows: &[FixRow],
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) -> Counts {
    // Rows the card payment rule turns into a transfer (either side) take no
    // category edit, and are no evidence.
    let transfer_gids: HashSet<&str> = plan
        .to_transfers
        .iter()
        .flat_map(|e| std::iter::once(e.gid.as_str()).chain(e.from_gid.as_deref()))
        .collect();
    // A purchase this plan deletes, recategorizes or turns into a transfer is no evidence.
    let skip: HashSet<i64> = store
        .txns
        .iter()
        .filter(|t| {
            transfer_gids.contains(t.gid.as_str())
                || by_gid
                    .get(&t.gid)
                    .is_some_and(|&j| plan.rows[j].delete || plan.rows[j].category.is_some())
        })
        .map(|t| t.pk)
        .collect();
    let ev = Evidence::with_skip(store, ctx, &skip);
    let mut out = Counts::default();
    for r in rows {
        match ev.decide(r) {
            Decision::Other => {}
            Decision::Hold(reason) => *out.held.entry(reason).or_default() += 1,
            Decision::Set { path, kind, .. } => {
                let Some(t) = ev.by_pk.get(&r.pk).map(|&i| &store.txns[i]) else {
                    continue;
                };
                if t.category == path {
                    continue;
                }
                if transfer_gids.contains(t.gid.as_str()) {
                    out.already_planned += 1;
                    continue;
                }
                match by_gid.get(&t.gid) {
                    Some(&j) => {
                        if plan.rows[j].delete || plan.rows[j].category.is_some() {
                            out.already_planned += 1;
                        } else {
                            plan.rows[j].category = Some(path);
                            plan.rows[j].category_kind = kind;
                            out.set += 1;
                        }
                    }
                    None => {
                        by_gid.insert(t.gid.clone(), plan.rows.len());
                        plan.rows.push(RowEdit {
                            entity: t.entity.clone(),
                            gid: t.gid.clone(),
                            expect_amount: t.cents as f64 / 100.0,
                            expect_date: t.date.to_string(),
                            amount: None,
                            category: Some(path),
                            category_kind: kind,
                            payee: None,
                            memo: None,
                            date: None,
                            delete: false,
                            account: None,
                            unlink: false,
                        });
                        out.set += 1;
                    }
                }
            }
        }
    }
    out
}

/// Held rows by reason, from the check's rows (counts only).
pub fn hold_counts(rows: &[FixRow]) -> Vec<(String, usize)> {
    let mut m: BTreeMap<&str, usize> = BTreeMap::new();
    for r in rows {
        if let Some(h) = &r.held {
            *m.entry(h.as_str()).or_default() += 1;
        }
    }
    let mut v: Vec<(String, usize)> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    v
}

/// The preview lines: rows set, rows planned already, and held rows by reason.
pub fn render(c: &Counts) -> String {
    let mut out = format!(
        "Refund, wrong-kind and no-category rows: {} set to the category their evidence shows",
        c.set
    );
    if c.already_planned > 0 {
        out.push_str(&format!(
            ", {} already planned (kept as planned)",
            c.already_planned
        ));
    }
    out.push('\n');
    let mut held: Vec<(&&str, &usize)> = c.held.iter().collect();
    held.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (reason, n) in held {
        out.push_str(&format!("  held: {n} rows, {reason}\n"));
    }
    out
}
