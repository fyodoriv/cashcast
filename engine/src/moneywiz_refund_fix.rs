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

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::moneywiz::{MwTxn, Store};
use crate::moneywiz_edit::{RowEdit, WriterPlan};
use crate::moneywiz_history::{COMMON_WORD_PURCHASES, FixRow, is_loan, payee_words};

/// Held reasons, in the owner's words.
pub const CARD_PAYMENT: &str = "looks like a card payment";
pub const CASH_BACK: &str =
    "looks like cash back or a statement credit, not a refund of one purchase";
pub const NO_PURCHASE: &str = "no earlier purchase with the same payee";
pub const SEVERAL: &str = "earlier purchases of this payee are in several categories";
pub const BIGGER: &str = "the refund is larger than any earlier purchase with this payee";
pub const NO_OTHER_ROW: &str = "no other row has this payee text";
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

/// Words on a card's own payment line.
const PAYMENT_WORDS: &[&str] = &["payment", "paiement", "pymt", "autopay", "thank you"];

fn looks_like_card_payment(store: &Store, t: &MwTxn) -> bool {
    let text = t.text.to_lowercase();
    store.account(t.account).is_some_and(|a| a.is_card())
        && t.cents > 0
        && !text.contains("refund")
        && !text.contains("return")
        && PAYMENT_WORDS.iter().any(|w| text.contains(w))
}

fn looks_like_cash_back(t: &MwTxn) -> bool {
    let text = t.text.to_lowercase();
    CASH_BACK_WORDS.iter().any(|w| text.contains(w))
}

/// Payee words that fewer than `COMMON_WORD_PURCHASES` purchases share.
fn common_words(purchases: &[(&MwTxn, BTreeSet<String>)]) -> BTreeSet<String> {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, w) in purchases {
        for word in w {
            *seen.entry(word.as_str()).or_default() += 1;
        }
    }
    seen.into_iter()
        .filter(|(_, n)| *n >= COMMON_WORD_PURCHASES)
        .map(|(w, _)| w.to_string())
        .collect()
}

/// The data the rules read, built once per store.
pub struct Evidence<'a> {
    store: &'a Store,
    /// Every expense purchase with its payee words.
    purchases: Vec<(&'a MwTxn, BTreeSet<String>)>,
    common: BTreeSet<String>,
}

impl<'a> Evidence<'a> {
    pub fn new(store: &'a Store) -> Self {
        let purchases: Vec<(&MwTxn, BTreeSet<String>)> = store
            .txns
            .iter()
            .filter(|t| {
                t.cents < 0
                    && !t.category.is_empty()
                    && t.category_kind != Some(2)
                    && t.entity == "WithdrawTransaction"
            })
            .map(|t| (t, payee_words(&t.text)))
            .collect();
        let common = common_words(&purchases);
        Evidence {
            store,
            purchases,
            common,
        }
    }

    fn kind_for(&self, path: &[String], kind: Option<i64>) -> Option<i64> {
        // Two categories of one path (an expense and an income one): name the kind.
        let shared = self.store.path_kinds.get(path).is_some_and(|k| k.len() > 1);
        if shared { kind } else { None }
    }

    /// The refund rule: where money in from a shop belongs.
    fn refund(&self, t: &MwTxn) -> Decision {
        if looks_like_card_payment(self.store, t) {
            return Decision::Hold(CARD_PAYMENT);
        }
        if looks_like_cash_back(t) {
            return Decision::Hold(CASH_BACK);
        }
        let words: BTreeSet<String> = payee_words(&t.text)
            .into_iter()
            .filter(|w| !self.common.contains(w))
            .collect();
        let matching: Vec<&(&MwTxn, BTreeSet<String>)> = self
            .purchases
            .iter()
            .filter(|(p, w)| p.date <= t.date && w.iter().any(|x| words.contains(x)))
            .collect();
        if matching.is_empty() {
            return Decision::Hold(NO_PURCHASE);
        }
        // A full refund: one purchase, same account, same amount.
        let exact: Vec<&&(&MwTxn, BTreeSet<String>)> = matching
            .iter()
            .filter(|(p, _)| p.account == t.account && -p.cents == t.cents)
            .collect();
        if let [one] = exact[..] {
            let p = one.0;
            return Decision::Set {
                path: p.category.clone(),
                kind: self.kind_for(&p.category, p.category_kind),
                why: "the one earlier purchase with the same payee, amount and account".into(),
            };
        }
        // Else all earlier purchases of the payee share one category.
        let cats: BTreeSet<(&Vec<String>, Option<i64>)> = matching
            .iter()
            .map(|(p, _)| (&p.category, p.category_kind))
            .collect();
        match cats.iter().collect::<Vec<_>>()[..] {
            [(path, kind)] => {
                // A refund larger than every purchase is not one purchase undone.
                if !matching.iter().any(|(p, _)| -p.cents >= t.cents) {
                    return Decision::Hold(BIGGER);
                }
                Decision::Set {
                    path: (*path).clone(),
                    kind: self.kind_for(path, *kind),
                    why: "every earlier purchase with this payee is in this category".into(),
                }
            }
            _ => Decision::Hold(SEVERAL),
        }
    }

    /// The same-text rule: the one category every other row with this payee text has.
    fn same_text(&self, t: &MwTxn, none: &'static str) -> Decision {
        let key = t.text.trim().to_lowercase();
        if key.is_empty() {
            return Decision::Hold(none);
        }
        // Rows of this payee text, without this row itself (it has no category,
        // or a wrong one the rule is here to replace).
        let mut cats: BTreeMap<(Vec<String>, Option<i64>), usize> = BTreeMap::new();
        for other in self.store.txns.iter().filter(|o| {
            o.pk != t.pk && !o.category.is_empty() && o.text.trim().to_lowercase() == key
        }) {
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
                Decision::Set {
                    path: path.clone(),
                    kind: self.kind_for(path, *kind),
                    why: format!("the same payee text is in this category in {n} other rows"),
                }
            }
            (1, 0) => Decision::Hold(OTHER_KIND),
            _ => Decision::Hold(SEVERAL),
        }
    }

    /// The decision for one row of the check.
    pub fn decide(&self, row: &FixRow) -> Decision {
        if !matches!(
            row.group,
            "refund-in-income" | "wrong-kind" | "uncategorized"
        ) {
            return Decision::Other;
        }
        let Some(t) = self.store.txns.iter().find(|t| t.pk == row.pk) else {
            return Decision::Other;
        };
        if t.gid.is_empty() || t.split || t.holding.is_some() || t.is_correction() {
            return Decision::Hold(NOT_PLAIN);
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
/// page shows what an automatic run would do and why it would not.
pub fn annotate(store: &Store, rows: &mut [FixRow]) {
    let ev = Evidence::new(store);
    for r in rows {
        match ev.decide(r) {
            Decision::Set { path, why, .. } => {
                r.suggested = Some(path.join("/"));
                r.why = Some(why);
                r.held = None;
            }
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
    rows: &[FixRow],
    plan: &mut WriterPlan,
    by_gid: &mut HashMap<String, usize>,
) -> Counts {
    let ev = Evidence::new(store);
    let mut out = Counts::default();
    for r in rows {
        match ev.decide(r) {
            Decision::Other => {}
            Decision::Hold(reason) => *out.held.entry(reason).or_default() += 1,
            Decision::Set { path, kind, .. } => {
                let Some(t) = store.txns.iter().find(|t| t.pk == r.pk) else {
                    continue;
                };
                if t.category == path {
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
