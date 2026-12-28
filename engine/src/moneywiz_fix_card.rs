//! The decision card of one "Fix categories" row (US-41): what probably
//! happened, the money trail, one recommendation and the options, each with
//! what it changes. The web page and an agent read the same fields.
//!
//! Private, like the row: it reaches only the rows JSON. Every sentence comes
//! from evidence in the store. Nothing here writes.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use chrono::{Datelike, NaiveDate};
use serde::Serialize;
use serde_json::Value;

use crate::moneywiz::{ADDED_MEMO, MwTxn, Store};
use crate::moneywiz_edit::LINK_DAYS;
use crate::moneywiz_history::{Context, FixMatch, FixRow, OTHER_SIDE_DAYS, payee_words};

/// How the row counts today.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Now {
    Income,
    AgainstIncome,
    Spending,
    Refund,
    LeftOut,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Confidence {
    Sure,
    Likely,
    #[default]
    NotSure,
}

/// One button on the card.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Choice {
    /// `category`, `link`, `relink`, `delete`, `leave` or `later`. `later`
    /// saves nothing: the row comes back.
    pub action: &'static str,
    pub label: String,
    /// What changes for the owner, in one short line.
    pub effect: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// A link or a relink: the other account and the exact other row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub other_gid: Option<String>,
    /// A relink: the false row the link points at now. It goes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub false_gid: Option<String>,
    /// A leave: the reason saved with it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// The far side of a transfer that a possible other side belongs to.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct TrailRow {
    pub day: String,
    pub account: String,
    pub text: String,
    pub cents: i64,
    pub currency: String,
    /// The account this row is a transfer with: the other side's account.
    pub linked: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct FixCard {
    /// Which rule made the recommendation, such as `linked-elsewhere`.
    pub kind: &'static str,
    /// "$10.00 came into Chequing".
    pub title: String,
    /// The bank's text in plain words, when it is a known bank code.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_words: Option<&'static str>,
    /// Who put the row in MoneyWiz.
    pub added_by: &'static str,
    /// "What probably happened", in plain words, from evidence only.
    pub sentence: String,
    /// The recommendation is `choices[0]`, so the JSON does not repeat it.
    #[serde(skip_serializing)]
    pub recommendation: String,
    pub confidence: Confidence,
    pub reason: String,
    pub choices: Vec<Choice>,
    /// What the possible other sides are linked to. With the row and
    /// `story.others` it is the money trail; those are not sent twice.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub partners: Vec<TrailRow>,
}

/// The card fields whose text repeats across rows.
const SHARED: [&str; 5] = ["title", "sentence", "reason", "added_by", "text_words"];

/// Sends each repeated card text and choice once. In the returned rows JSON,
/// every `SHARED` field and every entry of `choices` under `story.card` is an
/// index into the returned list. Thousands of rows say the same few things.
pub fn share_texts(rows: &mut [Value]) -> Vec<Value> {
    let mut list: Vec<Value> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut share = |v: &mut Value| {
        let i = *at.entry(v.to_string()).or_insert_with(|| {
            list.push(v.clone());
            list.len() - 1
        });
        *v = Value::from(i);
    };
    for row in rows {
        let Some(card) = row
            .pointer_mut("/story/card")
            .and_then(Value::as_object_mut)
        else {
            continue;
        };
        for key in SHARED {
            if let Some(v) = card.get_mut(key) {
                share(v);
            }
        }
        if let Some(Value::Array(choices)) = card.get_mut("choices") {
            choices.iter_mut().for_each(&mut share);
        }
    }
    list
}

/// Bank codes in plain words. An unknown text stays as the bank wrote it.
const BANK_CODES: &[(&str, &str)] = &[
    ("moneymovement transfer", "Transfer between accounts"),
    ("trfto", "Transfer out"),
    ("trffrom", "Transfer in"),
    ("tfr-to", "Transfer out"),
    ("tfr-fr", "Transfer in"),
    ("e-tfr", "Interac e-Transfer"),
    ("eft", "Electronic funds transfer"),
    ("pos purchase", "Card purchase"),
    ("atm withdrawal", "Cash from a bank machine"),
];

pub fn bank_code_words(text: &str) -> Option<&'static str> {
    let t = text.trim().to_lowercase();
    BANK_CODES
        .iter()
        .find(|(code, _)| t == *code)
        .map(|(_, words)| *words)
}

/// "$1,234.50", with the currency when it is not the home one.
fn money(cents: i64, currency: &str, home: &str) -> String {
    let n = cents.unsigned_abs();
    let whole = (n / 100).to_string();
    let mut grouped = String::new();
    for (i, c) in whole.chars().enumerate() {
        if i > 0 && (whole.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(c);
    }
    let cur = if currency.is_empty() || currency == home {
        String::new()
    } else {
        format!(" {currency}")
    };
    format!("${grouped}.{:02}{cur}", n % 100)
}

fn short_day(d: NaiveDate) -> String {
    d.format("%b %-d, %Y").to_string()
}

fn when(other: NaiveDate, mine: NaiveDate) -> String {
    if other == mine {
        "the same day".to_string()
    } else {
        format!("on {}", short_day(other))
    }
}

fn month(d: NaiveDate) -> String {
    format!("{} {}", d.format("%B"), d.year())
}

/// Built once per read: a scan of every row for each card is too slow.
#[derive(Default)]
struct Index<'a> {
    /// Rows with a category, by (payee word, money came in).
    by_word: HashMap<(String, bool), Vec<&'a MwTxn>>,
    /// Transfer rows by (account, cents).
    transfers: HashMap<(i64, i64), Vec<&'a MwTxn>>,
}

impl<'a> Index<'a> {
    fn new(store: &'a Store, ctx: &Context) -> Self {
        let mut out = Index::default();
        for t in store.txns.iter().filter(|t| !t.is_correction()) {
            if t.entity.starts_with("Transfer") {
                out.transfers
                    .entry((t.account, t.cents))
                    .or_default()
                    .push(t);
            }
            if !t.category.is_empty() {
                for w in payee_words(ctx.review_payee(t)) {
                    out.by_word.entry((w, t.cents > 0)).or_default().push(t);
                }
            }
        }
        out
    }
}

struct Facts<'a> {
    index: &'a Index<'a>,
    store: &'a Store,
    ctx: &'a Context,
    t: &'a MwTxn,
    now: Now,
    /// The row's amount as text.
    amount: String,
}

impl Facts<'_> {
    fn account_name(&self, pk: i64) -> String {
        self.store
            .account(pk)
            .map_or(String::new(), |a| a.name.clone())
    }

    /// True when a bank file holds this row, false when the account's files
    /// cover its days and do not. `None`: the files do not say.
    fn backed(&self, pk: i64) -> Option<bool> {
        if self.ctx.bank_proof.proven.contains_key(&pk) {
            Some(true)
        } else if self.ctx.bank_absent.contains(&pk) {
            Some(false)
        } else {
            None
        }
    }

    fn choice(&self, action: &'static str, label: String, effect: String) -> Choice {
        Choice {
            action,
            label,
            effect,
            category: None,
            account: None,
            other_gid: None,
            false_gid: None,
            reason: None,
        }
    }

    fn later(&self) -> Choice {
        let effect = "Nothing is saved. The row comes back next time.".to_string();
        self.choice("later", "Decide later".into(), effect)
    }

    fn delete(&self, kept: Option<&MwTxn>) -> Choice {
        let (m, a) = (month(self.t.date), &self.amount);
        let total = match self.now {
            Now::Income => format!("Your income for {m} goes down by {a}."),
            Now::AgainstIncome => format!("Your income for {m} goes up by {a}."),
            Now::Spending => format!("Your spending for {m} goes down by {a}."),
            Now::Refund => format!("Your spending for {m} goes up by {a}."),
            Now::LeftOut => "Your totals do not change.".to_string(),
        };
        let effect = format!("{total} This row is removed from MoneyWiz.");
        Choice {
            // The row that stays: the edit is refused without it.
            other_gid: kept.map(|k| k.gid.clone()),
            ..self.choice("delete", "Delete this second copy".into(), effect)
        }
    }

    /// `w` left account B into account C, where `d` is its far side. The bank
    /// shows the money here, not there: the link moves to this row and `d`
    /// goes. `None` when the writer would refuse it.
    fn relink(&self, w: &MwTxn, d: &MwTxn) -> Option<Choice> {
        let t = self.t;
        let currency = |pk: i64| self.store.account(pk).map(|a| a.currency.as_str());
        let fits = t.entity == "DepositTransaction"
            && t.cents > 0
            && !t.split
            && w.entity == "TransferWithdrawTransaction"
            && w.cents == -t.cents
            && d.entity == "TransferDepositTransaction"
            && d.cents == t.cents
            && (t.date - w.date).num_days().abs() <= LINK_DAYS
            && currency(t.account) == currency(w.account)
            && currency(t.account) == currency(d.account)
            && !self.ctx.link_blocked.contains(&t.account)
            && !self.ctx.link_blocked.contains(&w.account)
            && ![&t.gid, &w.gid, &d.gid].iter().any(|g| g.is_empty())
            && crate::moneywiz_edit::never_moves(self.store, &[t, w, d]).is_none();
        if !fits {
            return None;
        }
        let (from, false_in) = (self.account_name(w.account), self.account_name(d.account));
        let effect = format!("{} The row in {false_in} is removed.", self.link_effect());
        Some(Choice {
            account: Some(from),
            other_gid: Some(w.gid.clone()),
            false_gid: Some(d.gid.clone()),
            ..self.choice("relink", "Move the link here".into(), effect)
        })
    }

    /// The row on the far side of the transfer that `other` belongs to.
    fn partner(&self, other: &MwTxn) -> Option<&MwTxn> {
        let far = other.other_account?;
        self.index
            .transfers
            .get(&(far, -other.cents))?
            .iter()
            .copied()
            .find(|p| {
                p.other_account == Some(other.account)
                    && (p.date - other.date).num_days().abs() <= OTHER_SIDE_DAYS
            })
    }

    /// What a category pick changes, in plain words.
    fn set_effect(&self, path: &str) -> String {
        let (m, a) = (month(self.t.date), &self.amount);
        let parts: Vec<String> = path.split('/').map(str::to_string).collect();
        let income = self.store.category_types.get(&parts) == Some(&2);
        match (self.now, income) {
            (Now::LeftOut, _) => "Your totals do not change: this row is left out.".to_string(),
            (Now::Income, true) | (Now::AgainstIncome, true) => {
                format!("It moves to this line. Your income for {m} stays the same.")
            }
            (Now::Income, false) => format!(
                "Your income for {m} goes down by {a}. Your spending goes down by {a} (a refund)."
            ),
            (Now::Spending, false) | (Now::Refund, false) => {
                format!("It moves to this category. Your spending for {m} stays the same.")
            }
            (Now::Spending, true) => {
                format!("Your spending for {m} goes down by {a}. Your income goes down by {a}.")
            }
            (Now::Refund, true) => {
                format!("Your spending for {m} goes up by {a}. Your income goes up by {a}.")
            }
            (Now::AgainstIncome, false) => {
                format!("Your income for {m} goes up by {a}. Your spending goes up by {a}.")
            }
        }
    }

    fn link_effect(&self) -> String {
        let (m, a) = (month(self.t.date), &self.amount);
        let what = match self.now {
            Now::Income => format!("Your income for {m} goes down by {a}."),
            Now::AgainstIncome => format!("Your income for {m} goes up by {a}."),
            Now::Spending => format!("Your spending for {m} goes down by {a}."),
            Now::Refund => format!("Your spending for {m} goes up by {a}."),
            Now::LeftOut => "Your totals do not change.".to_string(),
        };
        format!("{what} The two rows become one transfer.")
    }

    fn leave_effect(&self) -> String {
        let m = month(self.t.date);
        let stays = match self.now {
            Now::Income | Now::AgainstIncome => format!("Your income for {m} stays the same."),
            Now::Spending | Now::Refund => format!("Your spending for {m} stays the same."),
            Now::LeftOut => "Your totals stay the same.".to_string(),
        };
        format!("Nothing changes in MoneyWiz. {stays} cashcast stops asking.")
    }

    fn category(&self, path: &str) -> Choice {
        Choice {
            category: Some(path.to_string()),
            ..self.choice("category", path.replace('/', " > "), self.set_effect(path))
        }
    }

    fn link(&self, o: &FixMatch) -> Choice {
        let way = if self.t.cents > 0 { "from" } else { "to" };
        let label = format!("It is a transfer {way} {}", o.account);
        Choice {
            account: Some(o.account.clone()),
            other_gid: Some(o.gid.clone()),
            ..self.choice("link", label, self.link_effect())
        }
    }

    fn leave(&self, group: &str) -> Choice {
        let (label, reason) = if group.starts_with("outlier") {
            ("This is real", "this is real")
        } else if group == "refund-in-income" {
            ("Not a refund, leave it", "not a refund")
        } else {
            ("Leave as is", "leave as is")
        };
        Choice {
            reason: Some(reason.to_string()),
            ..self.choice("leave", label.to_string(), self.leave_effect())
        }
    }
}

struct Verdict {
    kind: &'static str,
    sentence: String,
    pick: Choice,
    confidence: Confidence,
    reason: String,
}

/// The payee's usual category: (category, rows, rows with a category).
fn usual_payee(row: &FixRow) -> Option<(&str, usize, usize)> {
    let known: Vec<_> = row
        .story
        .before_counts
        .iter()
        .filter(|(c, _)| c != "no category")
        .collect();
    let total: usize = known.iter().map(|(_, n)| n).sum();
    known.first().map(|(c, n)| (c.as_str(), *n, total))
}

/// Three or more earlier rows, at least 4 of 5 in one category.
fn strong(n: usize, total: usize) -> bool {
    n >= 3 && n * 5 >= total * 4
}

fn judge(f: &Facts, row: &FixRow, others: &[&MwTxn]) -> Verdict {
    let (t, a) = (f.t, f.amount.as_str());
    let story = &row.story;
    let group = row.group;
    let outlier = group.starts_with("outlier");
    let came = if t.cents > 0 { "came in" } else { "went out" };
    let open: Vec<&FixMatch> = story
        .others
        .iter()
        .filter(|o| o.linkable && o.linked.is_none() && !o.gid.is_empty())
        .collect();
    let side = |o: &FixMatch| {
        let verb = if o.cents < 0 { "left" } else { "came into" };
        format!(
            "{} {verb} {} {}",
            money(o.cents, &o.currency, &f.ctx.home),
            o.account,
            when(o.day, t.date)
        )
    };

    // 1. A pair the engine proved.
    if row.suggested.as_deref() == Some("transfer")
        && let Some(m) = row.matched.as_ref().filter(|m| !m.gid.is_empty())
    {
        let proof = &f.ctx.bank_proof;
        let confirmed = others.iter().find(|o| o.gid == m.gid).is_some_and(|o| {
            let (out, inn) = if t.cents < 0 { (t, *o) } else { (*o, t) };
            proof.proven.contains_key(&out.pk)
                && proof.proven.contains_key(&inn.pk)
                && crate::moneywiz_auto_pairs::verdict(proof, out, inn, false).is_none()
        });
        if !confirmed {
            return Verdict {
                kind: "possible-transfer",
                sentence: format!("{} and {a} {came} here. These may be separate transactions.", side(m)),
                pick: f.later(),
                confidence: Confidence::NotSure,
                reason: "Similar amounts and dates do not prove a transfer. Check the payee and both bank descriptions before linking.".into(),
            };
        }
        return Verdict {
            kind: "proven-transfer",
            sentence: format!(
                "{} and {a} {came} here. This is one move between your accounts.",
                side(m)
            ),
            pick: f.link(m),
            confidence: Confidence::Sure,
            reason: row
                .why
                .clone()
                .unwrap_or_else(|| "The bank files show both sides.".into()),
        };
    }

    // 2. A refund with its purchase.
    if group == "refund-in-income"
        && let (Some(cat), Some(m)) = (row.suggested.as_deref(), row.matched.as_ref())
    {
        return Verdict {
            kind: "refund-match",
            sentence: format!(
                "This is probably a refund for {}, bought {} for {}.",
                m.text,
                short_day(m.day),
                money(m.cents, &m.currency, &f.ctx.home)
            ),
            pick: f.category(cat),
            confidence: Confidence::Sure,
            reason: row
                .why
                .clone()
                .unwrap_or_else(|| "An earlier purchase matches it.".into()),
        };
    }

    // 3. The other side is already linked to a third account (or to this one).
    // Proof that the row is counted wrongly wins over a usual category, a big
    // row and another open side; without it those answer first.
    let known = usual_payee(row);
    let payee_is_sure =
        row.suggested.is_some() || known.is_some_and(|(_, n, total)| strong(n, total));
    let mine = f.backed(t.pk);
    let linked = || others.iter().filter(|o| o.entity.starts_with("Transfer"));
    let wrong = linked().find(|o| {
        let theirs = f.partner(o).and_then(|p| f.backed(p.pk));
        matches!(
            (mine, theirs),
            (Some(true), Some(false)) | (Some(false), Some(true))
        )
    });
    let asked = (!payee_is_sure && open.is_empty()).then(|| linked().next());
    if let Some(o) = wrong.or(asked.flatten())
        && let Some(far) = o.other_account
    {
        let verb = if o.cents < 0 { "left" } else { "came into" };
        let first = format!(
            "{a} {verb} {} {}.",
            f.account_name(o.account),
            when(o.date, t.date)
        );
        let far_name = f.account_name(far);
        let here = f.account_name(t.account);
        let partner = f.partner(o);
        let theirs = partner.and_then(|p| f.backed(p.pk));
        let in_month = month(t.date);
        // The writer asks the same question again when the delete is applied.
        let proof = f.ctx.edit_proof();
        let kept = partner.filter(|p| crate::moneywiz_edit::is_second_copy(t, p, &proof));
        let second_copy = kept.is_some();
        if far == t.account {
            let (pick, confidence, reason) = if second_copy {
                (
                    f.delete(kept),
                    Confidence::Likely,
                    format!("A bank file holds the linked transfer and no second row in {here}."),
                )
            } else if mine == Some(true) {
                (
                    f.later(),
                    Confidence::NotSure,
                    "A bank file holds this row. Check the linked transfer of that money in MoneyWiz first."
                        .to_string(),
                )
            } else {
                (
                    f.later(),
                    Confidence::NotSure,
                    format!("The bank file of {here} for {in_month} will settle it."),
                )
            };
            return Verdict {
                kind: "already-linked-here",
                sentence: format!(
                    "{first} MoneyWiz already has a transfer of that money into this account, so this row is probably a second copy."
                ),
                pick,
                confidence,
                reason,
            };
        }
        let sentence = format!(
            "{first} MoneyWiz already links that money to {far_name}, so this can be the same money counted twice, or the link goes to the wrong account."
        );
        let (more, pick, confidence, reason) = match (mine, theirs) {
            (Some(true), Some(false)) => {
                let more =
                    format!(" A bank file shows the money in this account, not in {far_name}.");
                match partner.and_then(|d| f.relink(o, d)) {
                    Some(pick) => (
                        more,
                        pick,
                        Confidence::Likely,
                        "The link goes to the wrong account.".to_string(),
                    ),
                    None => (
                        more,
                        f.later(),
                        Confidence::NotSure,
                        "The link must move to this account. Change the transfer in MoneyWiz."
                            .to_string(),
                    ),
                }
            }
            (Some(false), Some(true)) => {
                let more =
                    format!(" A bank file shows the money in {far_name}, not in this account.");
                if second_copy {
                    (
                        more,
                        f.delete(kept),
                        Confidence::Likely,
                        "This row is a second copy of the linked money.".to_string(),
                    )
                } else {
                    (
                        more,
                        f.later(),
                        Confidence::NotSure,
                        "Check this row in MoneyWiz: cashcast cannot delete it.".to_string(),
                    )
                }
            }
            (Some(true), Some(true)) => (
                format!(" Bank files show {a} both here and in {far_name}, but it left once."),
                f.later(),
                Confidence::NotSure,
                format!("The statement of {far_name} will show where its money came from."),
            ),
            _ => {
                let missing = match (mine, theirs) {
                    (None, None) => format!("statements of {here} and {far_name}"),
                    (None, _) => format!("statement of {here}"),
                    _ => format!("statement of {far_name}"),
                };
                (
                    String::new(),
                    f.later(),
                    Confidence::NotSure,
                    format!("The {missing} for {in_month} will show which one got the money."),
                )
            }
        };
        return Verdict {
            kind: "linked-elsewhere",
            sentence: sentence + &more,
            pick,
            confidence,
            reason,
        };
    }

    // 4. An unusually big row or month.
    if outlier {
        let usual_here = story
            .before_counts
            .iter()
            .find(|(c, _)| *c == row.category)
            .map_or(0, |(_, n)| *n);
        let sentence = match &story.usual {
            Some(u) => format!(
                "{} is unusually high in {}. This row is {a} of it.",
                u.category, u.period
            ),
            None => format!("This row is unusually large for {}.", row.category),
        };
        // A row its own bank files do not show is never called real.
        let (pick, confidence, reason) = if mine == Some(false) {
            (
                f.later(),
                Confidence::NotSure,
                "Your bank files cover this day and do not show this row. Check it in MoneyWiz."
                    .to_string(),
            )
        } else if usual_here > 0 {
            (
                f.leave(group),
                Confidence::Likely,
                format!("Earlier rows from this payee are in the same category ({usual_here})."),
            )
        } else {
            (
                f.leave(group),
                Confidence::NotSure,
                "Check the receipt or statement that this amount is right.".to_string(),
            )
        };
        return Verdict {
            kind: "unusually-big",
            sentence,
            pick,
            confidence,
            reason,
        };
    }

    // A single similar amount can still be an unrelated deposit.
    if row.suggested.is_none() && open.len() == 1 {
        let o = open[0];
        return Verdict {
            kind: "possible-transfer",
            sentence: format!(
                "{} and {a} {came} here. These may be separate transactions.",
                side(o)
            ),
            pick: f.later(),
            confidence: Confidence::NotSure,
            reason:
                "Only the amounts and dates match. Check both bank descriptions before linking."
                    .into(),
        };
    }
    if row.suggested.is_none() && open.len() > 1 {
        let names: Vec<&str> = open.iter().map(|o| o.account.as_str()).collect();
        return Verdict {
            kind: "several-other-sides",
            sentence: format!(
                "This may be a move between your accounts. More than one row can be the other side: {}.",
                names.join(", ")
            ),
            pick: f.later(),
            confidence: Confidence::NotSure,
            reason: "The bank statement will show which account it was.".into(),
        };
    }

    // 6. The engine's own suggestion (a rule with its proof).
    if let Some(cat) = row.suggested.as_deref().filter(|c| *c != "transfer") {
        let sure = known.is_some_and(|(c, n, total)| c == cat && strong(n, total));
        return Verdict {
            kind: "rule",
            sentence: format!("This is probably {}.", cat.replace('/', " > ")),
            pick: f.category(cat),
            confidence: if sure {
                Confidence::Sure
            } else {
                Confidence::Likely
            },
            reason: row
                .why
                .clone()
                .unwrap_or_else(|| "A cashcast rule matches it.".into()),
        };
    }

    // 7. The same payee before.
    if let Some((cat, n, total)) = known
        && n * 2 > total
        && cat != row.category
    {
        let rows = if total == 1 { "row" } else { "rows" };
        return Verdict {
            kind: "usual-payee",
            sentence: format!(
                "You usually file this payee as {}.",
                cat.replace('/', " > ")
            ),
            pick: f.category(cat),
            confidence: if strong(n, total) {
                Confidence::Sure
            } else {
                Confidence::Likely
            },
            reason: format!("{n} of {total} earlier {rows} from this payee are in it."),
        };
    }

    // 8. Nothing settles it.
    let (kind, sentence, reason) = if group == "refund-in-income" {
        (
            "refund-no-purchase",
            format!("{a} {came} as a refund, but cashcast found no matching purchase."),
            "The purchase it returns will settle it. Pick that purchase's category.".to_string(),
        )
    } else if known.is_some() {
        (
            "mixed-payee",
            "Earlier rows from this payee are in several categories.".to_string(),
            "What this payment was for will settle it.".to_string(),
        )
    } else {
        (
            "unknown",
            format!(
                "{a} {came}. No earlier row from this payee and no row with the same amount in another account."
            ),
            "Who paid you, or what you paid for, will settle it.".to_string(),
        )
    };
    let reason = match &row.held {
        Some(h) => format!("{reason} ({h})"),
        None => reason,
    };
    Verdict {
        kind,
        sentence,
        pick: f.later(),
        confidence: Confidence::NotSure,
        reason,
    }
}

/// The most category buttons besides the recommendation.
const LIKELY: usize = 4;
/// A payee word on more rows than this is too common to suggest a category.
const COMMON_WORD: usize = 500;

/// Likely categories: the matched purchase, the payee's, then rows with the
/// same payee words.
fn likely(f: &Facts, row: &FixRow) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let matched = row.matched.iter().map(|m| &m.category);
    for c in matched.chain(row.story.before_counts.iter().map(|(c, _)| c)) {
        if !c.is_empty() && c != "no category" && c != &row.category && !out.contains(c) {
            out.push(c.clone());
        }
    }
    // Stop early: the buttons are full after a few categories.
    if out.len() < LIKELY {
        let mut similar: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
        for w in payee_words(f.ctx.review_payee(f.t)) {
            if let Some(rows) = f.index.by_word.get(&(w, f.t.cents > 0)) {
                // A word most rows share says nothing about the category.
                if rows.len() > COMMON_WORD {
                    continue;
                }
                for o in rows.iter().filter(|o| o.pk != f.t.pk) {
                    similar
                        .entry(o.category.join("/"))
                        .or_default()
                        .insert(o.pk);
                }
            }
        }
        let mut similar: Vec<(String, usize)> =
            similar.into_iter().map(|(c, pks)| (c, pks.len())).collect();
        similar.sort_by(|x, y| y.1.cmp(&x.1).then_with(|| x.0.cmp(&y.0)));
        for (c, _) in similar {
            if c != row.category && !out.contains(&c) {
                out.push(c);
            }
        }
    }
    out.truncate(LIKELY);
    out
}

fn card(f: &Facts, row: &FixRow, by_gid: &HashMap<&str, &MwTxn>) -> FixCard {
    let t = f.t;
    let others: Vec<&MwTxn> = row
        .story
        .others
        .iter()
        .filter_map(|o| by_gid.get(o.gid.as_str()).copied())
        .collect();
    let v = judge(f, row, &others);
    let mut choices = vec![v.pick.clone()];
    let push = |choices: &mut Vec<Choice>, c: Choice| {
        let same = |x: &Choice| {
            x.action == c.action && x.category == c.category && x.other_gid == c.other_gid
        };
        if !choices.iter().any(same) {
            choices.push(c);
        }
    };
    for c in likely(f, row) {
        push(&mut choices, f.category(&c));
    }
    for o in row
        .story
        .others
        .iter()
        .filter(|o| o.linkable && o.linked.is_none() && !o.gid.is_empty())
        .take(2)
    {
        push(&mut choices, f.link(o));
    }
    push(&mut choices, f.leave(row.group));
    push(&mut choices, f.later());

    let partners = others
        .iter()
        .filter_map(|o| f.partner(o).filter(|p| p.pk != t.pk))
        .map(|p| TrailRow {
            day: p.date.to_string(),
            account: f.account_name(p.account),
            text: p.text.clone(),
            cents: p.cents,
            currency: f
                .store
                .account(p.account)
                .map_or(String::new(), |a| a.currency.clone()),
            linked: p.other_account.map_or(String::new(), |a| f.account_name(a)),
        })
        .collect();
    let verb = if t.cents > 0 { "came into" } else { "left" };
    FixCard {
        kind: v.kind,
        title: format!("{} {verb} {}", f.amount, row.account),
        text_words: bank_code_words(&row.text),
        added_by: if t.memo.starts_with(ADDED_MEMO) {
            "Added by cashcast from a bank file"
        } else {
            "Typed or imported in MoneyWiz"
        },
        sentence: v.sentence,
        recommendation: v.pick.label,
        confidence: v.confidence,
        reason: v.reason,
        choices,
        partners,
    }
}

/// Gives every row its card. `now` says how each row counts today.
pub fn annotate(store: &Store, ctx: &Context, now: &HashMap<i64, Now>, rows: &mut [FixRow]) {
    let by_pk: HashMap<i64, &MwTxn> = store.txns.iter().map(|t| (t.pk, t)).collect();
    let by_gid: HashMap<&str, &MwTxn> = store
        .txns
        .iter()
        .filter(|t| !t.gid.is_empty())
        .map(|t| (t.gid.as_str(), t))
        .collect();
    let index = Index::new(store, ctx);
    for row in rows {
        let Some(t) = by_pk.get(&row.pk) else {
            continue;
        };
        let f = Facts {
            index: &index,
            store,
            ctx,
            t,
            now: now.get(&row.pk).copied().unwrap_or(Now::LeftOut),
            amount: money(t.cents, &row.currency, &ctx.home),
        };
        row.story.card = card(&f, row, &by_gid);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands_and_names_a_foreign_currency() {
        assert_eq!(money(-123_456_705, "CAD", "CAD"), "$1,234,567.05");
        assert_eq!(money(900, "USD", "CAD"), "$9.00 USD");
    }

    #[test]
    fn only_known_bank_codes_get_plain_words() {
        assert_eq!(
            bank_code_words(" MoneyMovement Transfer "),
            Some("Transfer between accounts")
        );
        assert_eq!(bank_code_words("CANARY shop"), None);
    }
}
