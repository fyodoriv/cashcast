//! `moneywiz edit --fixes`, rule 2: two plain rows that are one move between
//! the owner's accounts become one transfer when bank evidence proves it.
//!
//! Evidence, all of it: a withdrawal and a deposit in two accounts of the
//! owner, the same currency, equal amounts, at most `MOVE_DAYS` apart; each is
//! the other's only candidate (any row of any other account that could
//! equal it counts, linked legs too); both equal their own bank row, within
//! `MOVE_DAYS`; neither account is a gift or untracked account; no other fix
//! changes either row. A category the owner chose by hand holds the pair: it
//! is then a strong suggestion (both rows named for the page), never a write.
//! A category the bank file gave, cashcast guessed when it added the row, or
//! none at all does not hold it: a transfer has no category.
//!
//! A pair that differs by a small fee (the outgoing row is larger by at most
//! `FEE_CENTS`) is never written: the writer cannot add the fee row, and a
//! join would drop the gap from the totals. It is held with the reason
//! "transfer with a fee" and suggested to the owner, with the fee.
//!
//! The writer op is `to_transfers` with the withdrawal as `from_gid`: each
//! side keeps its own day, payee, notes and ids. A second run finds no plain
//! pair, so it changes nothing.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::moneywiz::{ADDED_MEMO, LinkState, MOVE_DAYS, MwTxn, Plan, Store, guessed_category};
use crate::moneywiz_auto_settle::Evidence;
use crate::moneywiz_edit::{ToTransfer, WriterPlan, dollars};

/// The most a transfer fee may be, in cents, for the fee suggestion.
pub const FEE_CENTS: i64 = 200;

/// What the rule needs beyond `Evidence`.
#[derive(Default)]
pub struct PairEvidence {
    /// Rows whose own bank row carries a Transfer mark.
    pub marked: HashSet<i64>,
}

impl PairEvidence {
    pub fn from_plan(bank: &[crate::export::Txn], plan: &Plan, store: &Store) -> Self {
        let mut marked = HashSet::new();
        for ap in &plan.accounts {
            for &(pk, i) in &ap.pairs {
                if bank.get(i).is_some_and(|b| !b.transfer.is_empty())
                    && store.txns.iter().any(|t| t.pk == pk)
                {
                    marked.insert(pk);
                }
            }
        }
        PairEvidence { marked }
    }
}

/// Two plain rows to join: money out, money in.
pub struct PairJoin<'a> {
    pub out: &'a MwTxn,
    pub inn: &'a MwTxn,
    /// How many of the two rows carried a category the join drops.
    pub dropped: usize,
}

/// A pair the owner decides, with both rows (by pk) for the page.
#[derive(Clone, Debug, PartialEq)]
pub struct Suggestion {
    pub out_pk: i64,
    pub inn_pk: i64,
    /// Why the rule did not write it, in plain words.
    pub reason: String,
    /// The fee in cents when the outgoing row is larger.
    pub fee_cents: Option<i64>,
}

#[derive(Default)]
pub struct Paired<'a> {
    pub joins: Vec<PairJoin<'a>>,
    pub held: BTreeMap<&'static str, usize>,
    pub suggestions: Vec<Suggestion>,
}

const R_HAND: &str = "a category you chose by hand";
const R_FEE: &str = "transfer with a fee";
const R_INCOME: &str = "a deposit that reads like income";
const R_REFUND: &str = "a deposit in Return or Refund";
const R_NO_TEXT: &str = "no text of a transfer, or a shop or person named";

fn same_category(a: &[String], b: &[String]) -> bool {
    !a.is_empty()
        && a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| x.eq_ignore_ascii_case(y))
}

/// The row's category is the bank file's, cashcast's guess at the time it
/// added the row, a top-level Return or Refund, or none.
fn not_by_hand(t: &MwTxn, bank_category: &[String]) -> bool {
    if t.category.is_empty() || same_category(&t.category, bank_category) {
        return true;
    }
    if let [c] = t.category.as_slice()
        && ["return", "refund"].contains(&c.to_lowercase().as_str())
    {
        return true;
    }
    t.memo.starts_with(ADDED_MEMO)
        && guessed_category(t).is_some_and(|g| {
            t.category
                .first()
                .is_some_and(|c| c.eq_ignore_ascii_case(g))
        })
}

fn eligible(store: &Store, ev: &Evidence, t: &MwTxn) -> bool {
    crate::moneywiz::plain_mw_row(t)
        && !t.pending
        && ev.backed.contains_key(&t.pk)
        && store.account(t.account).is_some()
        && !t
            .category
            .first()
            .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
}

/// Whether a row can still be the other half of a move. Not a transfer leg
/// that already has its partner (linked to a live leg that links back), not
/// a row of a gift or untracked account.
fn live(store: &Store, ev: &Evidence, links: &HashMap<i64, LinkState>, r: &MwTxn) -> bool {
    if ev.barred.contains(&r.account) || store.account(r.account).is_none() {
        return false;
    }
    if r.entity.starts_with("Transfer")
        && let Some(LinkState::To(q)) = links.get(&r.pk)
        && store.txns.iter().any(|x| x.pk == *q)
        && matches!(links.get(q), Some(LinkState::To(back)) if *back == r.pk)
    {
        return false;
    }
    true
}

/// The row reads like a transfer, or its bank row carries a Transfer mark.
fn evident(pe: &PairEvidence, t: &MwTxn) -> bool {
    pe.marked.contains(&t.pk) || crate::moneywiz::reads_like_transfer(t)
}

/// The row names a shop or a person: a spending category fits its text, or
/// it reads like an e-transfer to or from a person.
fn names_other(t: &MwTxn) -> bool {
    guessed_category(t).is_some() || crate::moneywiz::reads_like_person_transfer(t)
}

/// The deposit is income: an Employer, Income or Salary category, or text of
/// payroll, a tax refund or cashback.
fn income_like(t: &MwTxn) -> bool {
    t.category.first().is_some_and(|c| {
        let c = c.to_lowercase();
        ["employer", "income", "salary", "payroll", "wage"]
            .iter()
            .any(|w| c.contains(w))
    }) || crate::moneywiz::reads_like_income(t)
}

/// The deposit sits in a top-level Return or Refund category.
fn refund_like(t: &MwTxn) -> bool {
    matches!(t.category.as_slice(), [c] if ["return", "refund"].contains(&c.to_lowercase().as_str()))
}

/// Why a proven pair is not written, or None to join it. One judgement for
/// the rule and the page, so they cannot disagree. `hand`: a category the
/// owner chose. `evident`: for each row, a transfer mark or a transfer text.
fn verdict(o: &MwTxn, n: &MwTxn, hand: bool, evident: (bool, bool)) -> Option<&'static str> {
    if income_like(n) {
        Some(R_INCOME)
    } else if hand {
        Some(R_HAND)
    } else if refund_like(n) && !(evident.0 && evident.1) {
        Some(R_REFUND)
    } else if !(evident.0 || evident.1) || names_other(o) || names_other(n) {
        Some(R_NO_TEXT)
    } else {
        None
    }
}

fn suggest(out: &mut Paired, o: &MwTxn, n: &MwTxn, why: &str) {
    out.suggestions.push(Suggestion {
        out_pk: o.pk,
        inn_pk: n.pk,
        reason: format!(
            "equal rows in two of your accounts, each backed by its bank row, one candidate each way; {why}: your click decides"
        ),
        fee_cents: None,
    });
}

/// Rule 2 over a store.
pub fn pairs<'a>(
    store: &'a Store,
    ev: &Evidence,
    pe: &PairEvidence,
    links: &HashMap<i64, LinkState>,
) -> Paired<'a> {
    let mut out = Paired::default();
    let near = |a: &MwTxn, b: &MwTxn| (a.date - b.date).num_days().abs() <= MOVE_DAYS;
    let cur = |t: &MwTxn| store.account(t.account).map(|a| a.currency.clone());
    // Rows of any kind in another account within `lo..=hi` cents that can
    // still be the other half: live, same currency.
    let others = |t: &MwTxn, lo: i64, hi: i64| -> Vec<&'a MwTxn> {
        store
            .txns
            .iter()
            .filter(|r| {
                r.account != t.account
                    && (lo..=hi).contains(&r.cents)
                    && !r.is_correction()
                    && near(r, t)
                    && cur(r) == cur(t)
                    && live(store, ev, links, r)
            })
            .collect()
    };
    let cands = |t: &MwTxn| others(t, -t.cents, -t.cents);
    let mut seen: HashSet<i64> = HashSet::new();
    let mut used: HashSet<i64> = HashSet::new();
    let hold = |out: &mut Paired, why: &'static str| *out.held.entry(why).or_default() += 1;

    for w in store
        .txns
        .iter()
        .filter(|t| t.cents < 0 && eligible(store, ev, t) && live(store, ev, links, t))
    {
        if seen.contains(&w.pk) {
            continue;
        }
        let equal = cands(w);
        let fee = others(w, -w.cents - FEE_CENTS, -w.cents - 1);
        if equal.is_empty() {
            // A gap: a small fee between two rows that each have one answer.
            if let [d] = fee.as_slice() {
                let back = others(d, -d.cents - FEE_CENTS, -d.cents - 1);
                if d.cents > 0
                    && back.len() == 1
                    && back[0].pk == w.pk
                    && eligible(store, ev, d)
                    && (evident(pe, w) || evident(pe, d))
                {
                    hold(&mut out, R_FEE);
                    out.suggestions.push(Suggestion {
                        out_pk: w.pk,
                        inn_pk: d.pk,
                        reason: R_FEE.into(),
                        fee_cents: Some(-w.cents - d.cents),
                    });
                }
            }
            continue;
        }
        // The cluster: every row linked to this one through equal candidates.
        let mut cluster: Vec<&MwTxn> = vec![w];
        let mut i = 0;
        while i < cluster.len() {
            for c in cands(cluster[i]) {
                if !cluster.iter().any(|x| x.pk == c.pk) {
                    cluster.push(c);
                }
            }
            i += 1;
        }
        seen.extend(cluster.iter().map(|c| c.pk));
        let outs: Vec<&MwTxn> = cluster.iter().copied().filter(|c| c.cents < 0).collect();
        let ins: Vec<&MwTxn> = cluster.iter().copied().filter(|c| c.cents > 0).collect();
        let all_plain = cluster.iter().all(|c| eligible(store, ev, c));
        let mut chosen: Vec<(&MwTxn, &MwTxn)> = Vec::new();
        let near_fee = |t: &MwTxn| !others(t, -t.cents - FEE_CENTS, -t.cents - 1).is_empty();
        if let ([o], [n]) = (outs.as_slice(), ins.as_slice()) {
            // A third row that could be a fee-sized half from either side
            // leaves the pair with two answers.
            if !(near_fee(o) || near_fee(n)) {
                chosen.push((o, n));
            }
        } else if all_plain {
            // Evidence: exactly one pair with a transfer text or mark on both rows.
            let strong: Vec<(&MwTxn, &MwTxn)> = outs
                .iter()
                .flat_map(|o| ins.iter().map(move |n| (*o, *n)))
                .filter(|(o, n)| {
                    o.cents == -n.cents
                        && o.account != n.account
                        && near(o, n)
                        && evident(pe, o)
                        && evident(pe, n)
                })
                .collect();
            let one_account = |rows: &[&MwTxn]| {
                rows.iter().all(|r| r.account == rows[0].account)
            };
            if let [pair] = strong.as_slice() {
                chosen.push(*pair);
            } else if outs.len() == ins.len()
                && one_account(&outs)
                && one_account(&ins)
                && outs[0].account != ins[0].account
            {
                // Two equal pairs between the same two accounts: in date order.
                let (mut a, mut b) = (outs.clone(), ins.clone());
                a.sort_by_key(|r| (r.date, r.pk));
                b.sort_by_key(|r| (r.date, r.pk));
                if a.iter().zip(&b).all(|(o, n)| o.cents == -n.cents && near(o, n)) {
                    chosen.extend(a.into_iter().zip(b));
                }
            }
        }
        if chosen.is_empty() {
            // Spending rows that share an amount by chance are not reported.
            if cluster.iter().any(|c| evident(pe, c)) {
                hold(&mut out, "two or more rows could be the other half");
            }
            continue;
        }
        for (o, n) in chosen {
            if used.contains(&o.pk) || used.contains(&n.pk) {
                continue;
            }
            if !eligible(store, ev, n) || !ev.backed.contains_key(&o.pk) {
                hold(&mut out, "a row has no equal bank row, or is not a plain row");
            } else if o.gid.is_empty()
                || n.gid.is_empty()
                || ev.taken.contains(&o.gid)
                || ev.taken.contains(&n.gid)
            {
                hold(&mut out, "another fix already changes a row");
            } else if let Some(why) = verdict(
                o,
                n,
                !(not_by_hand(o, &ev.backed[&o.pk]) && not_by_hand(n, &ev.backed[&n.pk])),
                (evident(pe, o), evident(pe, n)),
            ) {
                hold(&mut out, why);
                suggest(&mut out, o, n, why);
            } else {
                used.insert(o.pk);
                used.insert(n.pk);
                let dropped =
                    usize::from(!o.category.is_empty()) + usize::from(!n.category.is_empty());
                out.joins.push(PairJoin {
                    out: o,
                    inn: n,
                    dropped,
                });
            }
        }
    }
    out
}

/// For the page: why two candidate rows are a one-click suggestion, or None.
/// The rows are equal and opposite, in one currency, at most `MOVE_DAYS`
/// apart, plain, in tracked accounts, and each is the other's only candidate
/// (a fee-sized third row counts). `proof` holds the rows with an equal bank
/// row (value: the bank row carries a Transfer mark).
///
/// - Both rows have a bank row: the text is the rule's own `verdict`, or says
///   the next fix run joins it.
/// - One row has a bank row: the text says what is known and what is missing.
///   No shop or person may be named, and the deposit may not read like income.
///   Nothing is written without the owner's pick.
/// - Neither: None.
///
/// The page shows it as `FixRow::suggested` = "transfer" with this text as
/// `why`, and the partner row in `matched`. The text is private page text:
/// it names amounts, days and accounts.
pub fn strong_suggestion(
    store: &Store,
    proof: &HashMap<i64, bool>,
    barred: &HashSet<i64>,
    out: &MwTxn,
    inn: &MwTxn,
) -> Option<String> {
    let near = |a: &MwTxn, b: &MwTxn| (a.date - b.date).num_days().abs() <= MOVE_DAYS;
    let only = |t: &MwTxn, other: &MwTxn| {
        let mut found = store.txns.iter().filter(|r| {
            r.account != t.account
                && !r.is_correction()
                && near(r, t)
                && !barred.contains(&r.account)
                && (r.cents == -t.cents || (-t.cents - FEE_CENTS..=-t.cents - 1).contains(&r.cents))
        });
        found.next().is_some_and(|r| r.pk == other.pk) && found.next().is_none()
    };
    let cur = |t: &MwTxn| store.account(t.account).map(|a| a.currency.clone());
    let plain = |t: &MwTxn| {
        crate::moneywiz::plain_mw_row(t)
            && !t.pending
            && !t
                .category
                .first()
                .is_some_and(|c| c.eq_ignore_ascii_case("employer"))
    };
    let (p_out, p_in) = (proof.contains_key(&out.pk), proof.contains_key(&inn.pk));
    let structural = out.cents == -inn.cents
        && out.cents < 0
        && (p_out || p_in)
        && !barred.contains(&out.account)
        && !barred.contains(&inn.account)
        && cur(out).is_some()
        && cur(out) == cur(inn)
        && near(out, inn)
        && plain(out)
        && plain(inn)
        && only(out, inn)
        && only(inn, out);
    if !structural {
        return None;
    }
    let by_hand = |t: &MwTxn| !t.category.is_empty() && !refund_like(t);
    if p_out && p_in {
        let why = verdict(
            out,
            inn,
            by_hand(out) || by_hand(inn),
            (
                proof[&out.pk] || reads_like(out),
                proof[&inn.pk] || reads_like(inn),
            ),
        );
        return Some(format!(
            "equal rows in two of your accounts, each backed by its bank row, one candidate each way: a transfer. {}",
            match why {
                Some(w) => format!("The rule does not write it ({w}), so your click decides."),
                None => "The rule joins it on the next fix run; one click does it now.".to_string(),
            }
        ));
    }
    // One side has a bank row. A shop, a person or income is never guessed.
    if names_other(out) || names_other(inn) || income_like(inn) {
        return None;
    }
    let side = |t: &MwTxn, known: bool| {
        let acct = store.account(t.account).map_or("an account", |a| a.name.as_str());
        let cur = store.account(t.account).map_or("", |a| a.currency.as_str());
        format!(
            "{:.2} {cur} {} {acct} on {}{}",
            dollars(t.cents.abs()),
            if t.cents < 0 { "left" } else { "came in to" },
            t.date,
            if known {
                ", and the bank file shows it"
            } else {
                ", but no bank file shows that side"
            }
        )
    };
    Some(format!(
        "{}. {}. It is the only row of that size in your other accounts within {MOVE_DAYS} days, and no shop, person or income is named{}. The bank cannot confirm both sides, so your click decides.",
        side(out, p_out),
        side(inn, p_in),
        if by_hand(out) || by_hand(inn) {
            " (a category you set is dropped by the transfer)"
        } else {
            ""
        }
    ))
}

fn reads_like(t: &MwTxn) -> bool {
    crate::moneywiz::reads_like_transfer(t)
}

/// Adds each join to the writer plan (`to_transfers`, the withdrawal as
/// `from_gid`) and returns the preview lines: counts and reasons only.
pub fn apply(store: &Store, paired: &Paired, plan: &mut WriterPlan) -> Vec<String> {
    for j in &paired.joins {
        let (Some(from), Some(to)) = (store.account(j.out.account), store.account(j.inn.account))
        else {
            continue;
        };
        plan.to_transfers.push(ToTransfer {
            gid: j.inn.gid.clone(),
            expect_amount: dollars(j.inn.cents),
            expect_date: j.inn.date.to_string(),
            from_name: from.name.clone(),
            account_name: to.name.clone(),
            from_gid: Some(j.out.gid.clone()),
            from_expect_amount: Some(dollars(j.out.cents)),
            from_expect_date: Some(j.out.date.to_string()),
        });
    }
    report(paired)
}

pub fn report(paired: &Paired) -> Vec<String> {
    let n = paired.joins.len();
    let s = paired.suggestions.iter().filter(|x| x.fee_cents.is_none()).count();
    if n == 0 && s == 0 && paired.held.is_empty() {
        return Vec::new();
    }
    let cats = paired.joins.iter().map(|j| j.dropped).sum::<usize>();
    let mut line = format!(
        "Auto-settle, own moves: {n} pair{} joined, settling {} of the page's own-move rows ({cats} categor{} dropped); {s} pair{} left as a one-click suggestion ({} rows)",
        if n == 1 { "" } else { "s" },
        n * 2,
        if cats == 1 { "y" } else { "ies" },
        if s == 1 { "" } else { "s" },
        s * 2
    );
    for (why, c) in &paired.held {
        line.push_str(&format!("; {c} held, {why}"));
    }
    vec![line]
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::collections::HashMap;

    fn day(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 9, d).unwrap()
    }

    fn acct(pk: i64, name: &str, kind: &str) -> crate::moneywiz::Account {
        crate::moneywiz::Account {
            pk,
            name: name.into(),
            kind: kind.into(),
            currency: "CAD".into(),
            opening_cents: 0,
            gid: format!("a{pk}"),
            archived: false,
            net_worth: true,
        }
    }

    fn row(pk: i64, account: i64, cents: i64, d: u32) -> MwTxn {
        MwTxn {
            pk,
            account,
            entity: if cents < 0 {
                "WithdrawTransaction"
            } else {
                "DepositTransaction"
            }
            .into(),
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

    fn world(rows: Vec<MwTxn>) -> Store {
        Store {
            file_name: String::new(),
            layout: String::new(),
            accounts: vec![
                acct(1, "Chequing", "BankChequeAccount"),
                acct(2, "Savings", "BankSavingAccount"),
                acct(3, "Card", "CreditCardAccount"),
            ],
            txns: rows,
            categories: Vec::new(),
            category_types: HashMap::new(),
            path_kinds: HashMap::new(),
            category_links: HashMap::new(),
            trades: HashMap::new(),
            holdings: Vec::new(),
        }
    }

    /// Chequing pays 900.00 out, Savings takes it in a day later.
    fn pair() -> Store {
        world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6)])
    }

    fn ev(pks: &[i64]) -> Evidence {
        Evidence {
            backed: pks.iter().map(|&p| (p, Vec::new())).collect(),
            ..Default::default()
        }
    }

    fn cat(s: &mut Store, pk: i64, path: &[&str], memo: &str) {
        let t = s.txns.iter_mut().find(|t| t.pk == pk).unwrap();
        t.category = path.iter().map(|x| x.to_string()).collect();
        t.memo = memo.into();
    }

    /// Rows with an equal bank row (no Transfer mark), for the page.
    fn proof(pks: &[i64]) -> HashMap<i64, bool> {
        pks.iter().map(|p| (*p, false)).collect()
    }

    fn run_with(s: &Store, e: &Evidence, marked: bool, l: &HashMap<i64, LinkState>) -> Paired<'static> {
        // The store outlives the test: leak it for the borrow.
        let s: &'static Store = Box::leak(Box::new(s.clone()));
        let pe = PairEvidence {
            marked: if marked {
                s.txns.iter().map(|t| t.pk).collect()
            } else {
                HashSet::new()
            },
        };
        pairs(s, e, &pe, l)
    }

    /// Every row carries the bank's Transfer mark: the amount, the bank rows
    /// and a transfer text all agree.
    fn run(s: &Store, e: &Evidence) -> Paired<'static> {
        run_with(s, e, true, &HashMap::new())
    }

    /// No row reads like a transfer or carries a mark.
    fn run_plain(s: &Store, e: &Evidence) -> Paired<'static> {
        run_with(s, e, false, &HashMap::new())
    }

    #[test]
    fn a_proven_pair_is_joined() {
        let r = run(&pair(), &ev(&[10, 11]));
        assert_eq!(r.joins.len(), 1);
        assert!(r.held.is_empty());
    }

    #[test]
    fn categories_the_bank_gave_or_cashcast_guessed_do_not_hold_it() {
        // (b) a card refund to the bank: the bank's own categories on both.
        let mut s = pair();
        cat(&mut s, 10, &["Financial"], "");
        cat(&mut s, 11, &["Bank", "Other"], "");
        let mut e = ev(&[10, 11]);
        e.backed.insert(10, vec!["Financial".into()]);
        e.backed.insert(11, vec!["Bank".into(), "Other".into()]);
        let r = run(&s, &e);
        assert_eq!(r.joins.len(), 1);
        assert_eq!(r.joins[0].dropped, 2);
        // (c) cashcast added the row with its own guess.
        let mut s = pair();
        s.txns[0].text = "UBER EATS 123".into();
        assert_eq!(guessed_category(&s.txns[0]), Some("Dining"));
        cat(&mut s, 10, &["Dining"], ADDED_MEMO);
        // Not held for a hand category (it names a shop, so it is held for that).
        assert!(!run(&s, &ev(&[10, 11])).held.contains_key(R_HAND));
        // The owner moved it to another category since: a choice.
        cat(&mut s, 10, &["Housing"], ADDED_MEMO);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_category_chosen_by_hand_is_a_strong_suggestion_not_a_write() {
        let mut s = pair();
        cat(&mut s, 10, &["Housing", "Rent"], "");
        let r = run(&s, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held[R_HAND], 1);
        assert_eq!(r.suggestions.len(), 1);
        assert_eq!((r.suggestions[0].out_pk, r.suggestions[0].inn_pk), (10, 11));
        assert!(r.suggestions[0].fee_cents.is_none());
    }

    #[test]
    fn two_candidates_hold_the_pair() {
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, 90000, 5),
        ]);
        let r = run(&s, &ev(&[10, 11, 12]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held["two or more rows could be the other half"], 1);
        // Two withdrawals for one deposit.
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, -90000, 7),
        ]);
        assert!(run(&s, &ev(&[10, 11, 12])).joins.is_empty());
    }

    #[test]
    fn a_linked_leg_that_equals_the_row_counts_as_a_candidate() {
        let mut leg = row(12, 3, 90000, 5);
        leg.entity = "TransferDepositTransaction".into();
        let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), leg]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_row_with_no_bank_row_holds_the_pair() {
        for gone in [10, 11] {
            let mut e = ev(&[10, 11]);
            e.backed.remove(&gone);
            let r = run(&pair(), &e);
            assert!(r.joins.is_empty());
        }
    }

    #[test]
    fn a_gift_or_untracked_account_holds_the_pair() {
        for pk in [1, 2] {
            let mut e = ev(&[10, 11]);
            e.barred.insert(pk);
            let r = run(&pair(), &e);
            assert!(r.joins.is_empty() && r.suggestions.is_empty());
            assert!(r.held.is_empty(), "a barred row is not counted: {:?}", r.held);
        }
    }

    #[test]
    fn rows_too_far_apart_or_in_one_account_are_no_pair() {
        let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 12)]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
        let s = world(vec![row(10, 1, -90000, 5), row(11, 1, 90000, 6)]);
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
    }

    #[test]
    fn a_row_another_fix_changes_is_left_alone() {
        let mut e = ev(&[10, 11]);
        e.taken.insert("g11".into());
        let r = run(&pair(), &e);
        assert!(r.joins.is_empty());
        assert_eq!(r.held["another fix already changes a row"], 1);
    }

    #[test]
    fn different_currencies_hold_the_pair() {
        let mut s = pair();
        s.accounts[1].currency = "USD".into();
        let r = run(&s, &ev(&[10, 11]));
        // Another currency is no candidate: nothing joins, nothing is reported.
        assert!(r.joins.is_empty() && r.held.is_empty() && r.suggestions.is_empty());
    }

    #[test]
    fn a_pair_with_a_small_fee_is_held_and_suggested_with_its_fee() {
        // (a) out 5,001.21, in 5,000.00.
        let s = world(vec![row(10, 1, -500_121, 5), row(11, 2, 500_000, 5)]);
        let mut s2 = s.clone();
        s2.txns[0].text = "TRANSFER TO SAVINGS".into();
        let r = run(&s2, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held[R_FEE], 1);
        assert_eq!(r.suggestions[0].fee_cents, Some(121));
        // No evidence of a transfer: nothing is suggested.
        let r = run_plain(&s, &ev(&[10, 11]));
        assert!(r.suggestions.is_empty() && r.joins.is_empty());
        // A gap above 2.00 is no fee.
        let mut big = s2.clone();
        big.txns[0].cents = -500_300;
        assert!(run(&big, &ev(&[10, 11])).suggestions.is_empty());
        // The bank's own Transfer mark is evidence too.
        let mut pe = PairEvidence::default();
        pe.marked.insert(10);
        let st: &'static Store = Box::leak(Box::new(s));
        assert_eq!(pairs(st, &ev(&[10, 11]), &pe, &HashMap::new()).suggestions.len(), 1);
    }

    #[test]
    fn the_fee_case_with_two_candidates_is_not_suggested() {
        let mut s = world(vec![
            row(10, 1, -500_121, 5),
            row(11, 2, 500_000, 5),
            row(12, 3, 500_050, 5),
        ]);
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        assert!(run(&s, &ev(&[10, 11, 12])).suggestions.is_empty());
    }

    #[test]
    fn the_plan_turns_the_deposit_into_a_transfer_with_the_withdrawal_as_its_source() {
        let s = pair();
        let r = run(&s, &ev(&[10, 11]));
        let mut plan = WriterPlan::default();
        let lines = apply(&s, &r, &mut plan);
        assert!(plan.rows.is_empty());
        let t = &plan.to_transfers[0];
        assert_eq!((t.gid.as_str(), t.from_gid.as_deref()), ("g11", Some("g10")));
        assert_eq!(t.from_name, "Chequing");
        assert_eq!(t.account_name, "Savings");
        assert_eq!(t.from_expect_amount, Some(-900.0));
        let text = lines.join("\n");
        assert!(text.contains("1 pair joined"), "{text}");
        assert!(!text.contains("CANARY") && !text.contains("900"), "{text}");
    }

    #[test]
    fn a_second_run_after_the_join_changes_nothing() {
        let mut wd = row(20, 1, -90000, 5);
        wd.entity = "TransferWithdrawTransaction".into();
        wd.other_account = Some(2);
        let mut dep = row(21, 2, 90000, 6);
        dep.entity = "TransferDepositTransaction".into();
        dep.other_account = Some(1);
        let s = world(vec![wd, dep]);
        let r = run(&s, &ev(&[20, 21]));
        assert!(r.joins.is_empty() && r.held.is_empty() && r.suggestions.is_empty());
        let mut plan = WriterPlan::default();
        assert!(apply(&s, &r, &mut plan).is_empty());
        assert!(plan.to_transfers.is_empty());
    }

    #[test]
    fn the_page_gets_a_strong_suggestion_only_for_a_proven_pair() {
        let s = pair();
        let (o, n) = (&s.txns[0], &s.txns[1]);
        let backed = proof(&[10, 11]);
        let none = HashSet::new();
        let why = strong_suggestion(&s, &backed, &none, o, n).unwrap();
        assert!(!why.contains("CANARY") && !why.contains("900"));
        // No bank row at all, an untracked account, or a second candidate.
        assert!(strong_suggestion(&s, &proof(&[]), &none, o, n).is_none());
        assert!(strong_suggestion(&s, &backed, &[2].into(), o, n).is_none());
        let two = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, 90000, 6),
        ]);
        assert!(strong_suggestion(&two, &proof(&[10, 11, 12]), &none, &two.txns[0], &two.txns[1]).is_none());
    }

    #[test]
    fn a_pair_with_no_text_of_a_transfer_is_a_suggestion_not_a_write() {
        // Rent out and a friend's e-transfer in, same amount: not proof.
        let r = run_plain(&pair(), &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.held[R_NO_TEXT], 1);
        assert_eq!(r.suggestions.len(), 1);
        // One side reads like a transfer: joined.
        let mut s = pair();
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        assert_eq!(run_plain(&s, &ev(&[10, 11])).joins.len(), 1);
        // The bank's Transfer mark on one side is enough.
        let mut pe = PairEvidence::default();
        pe.marked.insert(11);
        let st: &'static Store = Box::leak(Box::new(pair()));
        assert_eq!(pairs(st, &ev(&[10, 11]), &pe, &HashMap::new()).joins.len(), 1);
    }

    #[test]
    fn a_text_of_a_transfer_does_not_join_when_the_other_side_names_a_shop_or_a_person() {
        let mut s = pair();
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        s.txns[1].text = "INTERAC E-TRANSFER FROM A FRIEND".into();
        assert!(run_plain(&s, &ev(&[10, 11])).joins.is_empty());
        let mut s = pair();
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        s.txns[1].text = "UBER EATS 123".into();
        let r = run_plain(&s, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.suggestions.len(), 1);
    }

    #[test]
    fn a_leg_that_already_has_its_partner_is_not_a_candidate() {
        // Savings holds an equal deposit that is a linked leg of another
        // transfer: it cannot be the other half, so the plain pair is clear.
        let mut leg = row(12, 3, 90000, 5);
        leg.entity = "TransferDepositTransaction".into();
        leg.other_account = Some(1);
        let mut back = row(13, 1, -90000, 5);
        back.entity = "TransferWithdrawTransaction".into();
        back.other_account = Some(3);
        let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), leg, back]);
        let l = HashMap::from([(12, LinkState::To(13)), (13, LinkState::To(12))]);
        let r = run_with(&s, &ev(&[10, 11]), true, &l);
        assert_eq!(r.joins.len(), 1, "{:?}", r.held);
        // Linked one way only: still a candidate.
        let l = HashMap::from([(12, LinkState::To(13)), (13, LinkState::Empty)]);
        assert!(run_with(&s, &ev(&[10, 11]), true, &l).joins.is_empty());
    }

    #[test]
    fn rows_of_another_currency_are_not_candidates() {
        let mut s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), row(12, 3, 90000, 5)]);
        s.accounts[2].currency = "USD".into();
        assert_eq!(run(&s, &ev(&[10, 11])).joins.len(), 1);
    }

    #[test]
    fn one_pair_with_a_transfer_text_on_both_rows_wins_among_equal_candidates() {
        // Two deposits equal one withdrawal; only one pair is marked on both rows.
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, 90000, 6),
        ]);
        let mut pe = PairEvidence::default();
        pe.marked.extend([10, 11]);
        let st: &'static Store = Box::leak(Box::new(s));
        let r = pairs(st, &ev(&[10, 11, 12]), &pe, &HashMap::new());
        assert_eq!(r.joins.len(), 1);
        assert_eq!((r.joins[0].out.pk, r.joins[0].inn.pk), (10, 11));
        // Marked on both pairs: no winner.
        let mut pe = PairEvidence::default();
        pe.marked.extend([10, 11, 12]);
        assert!(pairs(st, &ev(&[10, 11, 12]), &pe, &HashMap::new()).joins.is_empty());
    }

    #[test]
    fn two_equal_pairs_between_two_accounts_match_in_date_order() {
        let s = world(vec![
            row(10, 1, -90000, 2),
            row(11, 1, -90000, 4),
            row(20, 2, 90000, 3),
            row(21, 2, 90000, 5),
        ]);
        let r = run(&s, &ev(&[10, 11, 20, 21]));
        let got: Vec<(i64, i64)> = r.joins.iter().map(|j| (j.out.pk, j.inn.pk)).collect();
        assert_eq!(got, [(10, 20), (11, 21)]);
        // One row has no bank row: nothing is matched by order.
        assert!(run(&s, &ev(&[10, 11, 20])).joins.is_empty());
        // Counts differ on the two sides.
        let s = world(vec![row(10, 1, -90000, 2), row(11, 1, -90000, 4), row(20, 2, 90000, 3)]);
        assert!(run(&s, &ev(&[10, 11, 20])).joins.is_empty());
    }

    #[test]
    fn spending_rows_that_share_an_amount_by_chance_are_not_reported() {
        // Two withdrawals and a deposit, no text of a transfer anywhere.
        let s = world(vec![
            row(10, 1, -90000, 5),
            row(11, 2, 90000, 6),
            row(12, 3, -90000, 6),
        ]);
        let r = run_plain(&s, &ev(&[10, 11, 12]));
        assert!(r.joins.is_empty() && r.held.is_empty() && r.suggestions.is_empty());
        // With a transfer text on one row it is reported.
        let r = run(&s, &ev(&[10, 11, 12]));
        assert_eq!(r.held["two or more rows could be the other half"], 1);
    }

    #[test]
    fn the_preview_says_how_many_page_rows_it_settles() {
        let s = pair();
        let r = run(&s, &ev(&[10, 11]));
        let line = report(&r).join("");
        assert!(line.contains("1 pair joined, settling 2 of the page's own-move rows"), "{line}");
        let r = run_plain(&s, &ev(&[10, 11]));
        assert!(report(&r).join("").contains("1 pair left as a one-click suggestion (2 rows)"));
    }

    /// Each guard removed would let one of these pairs through.
    #[test]
    fn every_guard_holds_a_pair_with_its_own_reason() {
        let text = |s: &mut Store, pk: i64, t: &str| {
            s.txns.iter_mut().find(|r| r.pk == pk).unwrap().text = t.into();
        };
        // Income: a payroll text, or an Employer or Income category, on the deposit.
        let mut s = pair();
        text(&mut s, 11, "ACME CORP PAYROLL");
        assert_eq!(run(&s, &ev(&[10, 11])).held[R_INCOME], 1);
        let mut s = pair();
        cat(&mut s, 11, &["Income", "Salary"], "");
        assert_eq!(run(&s, &ev(&[10, 11])).held[R_INCOME], 1);
        let mut s = pair();
        cat(&mut s, 11, &["Employer"], "");
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
        // A hand category on the deposit side.
        let mut s = pair();
        cat(&mut s, 11, &["Housing", "Rent"], "");
        let r = run(&s, &ev(&[10, 11]));
        assert_eq!(r.held[R_HAND], 1);
        assert!(r.joins.is_empty());
        // Return or Refund: joined only with transfer evidence on both rows.
        let mut s = pair();
        cat(&mut s, 11, &["Return"], "");
        let mut e = ev(&[10, 11]);
        e.backed.insert(11, vec!["Return".into()]);
        let mut pe = PairEvidence::default();
        pe.marked.insert(10);
        let st: &'static Store = Box::leak(Box::new(s));
        let r = pairs(st, &e, &pe, &HashMap::new());
        assert_eq!(r.held[R_REFUND], 1);
        pe.marked.insert(11);
        assert_eq!(pairs(st, &e, &pe, &HashMap::new()).joins.len(), 1);
        // An e-transfer to a landlord and one from a friend: held, a suggestion.
        let mut s = pair();
        text(&mut s, 10, "INTERAC E-TRFR LANDLORD");
        text(&mut s, 11, "INTERAC E-TRANSFER FROM A FRIEND");
        let r = run_plain(&s, &ev(&[10, 11]));
        assert!(r.joins.is_empty());
        assert_eq!(r.suggestions.len(), 1);
        // Pending on either side.
        let mut s = pair();
        s.txns[1].pending = true;
        assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
        // Taken by another fix, either side.
        for gid in ["g10", "g11"] {
            let mut e = ev(&[10, 11]);
            e.taken.insert(gid.into());
            let r = run(&pair(), &e);
            assert!(r.joins.is_empty());
            assert_eq!(r.held["another fix already changes a row"], 1);
        }
        // An exact pair and a fee-sized third row (from either side).
        for third in [row(12, 3, 89_900, 5), row(12, 3, -90_100, 5)] {
            let s = world(vec![row(10, 1, -90000, 5), row(11, 2, 90000, 6), third]);
            assert!(run(&s, &ev(&[10, 11])).joins.is_empty());
        }
    }

    #[test]
    fn the_page_gives_the_rules_own_reason() {
        let mut s = pair();
        let backed = proof(&[10, 11]);
        let none = HashSet::new();
        let (o, n) = (s.txns[0].clone(), s.txns[1].clone());
        let why = strong_suggestion(&s, &backed, &none, &o, &n).unwrap();
        assert!(why.contains(R_NO_TEXT), "{why}");
        assert!(!why.contains("Your category holds it"));
        // A transfer text on a side: the rule joins it.
        s.txns[0].text = "TRANSFER TO SAVINGS".into();
        let o = s.txns[0].clone();
        assert!(
            strong_suggestion(&s, &backed, &none, &o, &n)
                .unwrap()
                .contains("joins it on the next fix run")
        );
        // Income, pending and the pension's employer rows get no click.
        let mut inc = n.clone();
        inc.text = "ACME CORP PAYROLL".into();
        assert!(
            strong_suggestion(&s, &backed, &none, &o, &inc)
                .unwrap()
                .contains(R_INCOME)
        );
        let mut pend = n.clone();
        pend.pending = true;
        assert!(strong_suggestion(&s, &backed, &none, &o, &pend).is_none());
        // A fee-sized third row makes two answers.
        s.txns.push(row(12, 3, 89_900, 5));
        assert!(strong_suggestion(&s, &backed, &none, &o, &n).is_none());
    }

    #[test]
    fn the_page_suggests_a_pair_with_one_bank_row_and_says_what_is_missing() {
        let s = pair();
        let (o, n) = (s.txns[0].clone(), s.txns[1].clone());
        let none = HashSet::new();
        // Only the withdrawal has a bank row.
        let why = strong_suggestion(&s, &proof(&[10]), &none, &o, &n).unwrap();
        assert!(why.contains("left") && why.contains("the bank file shows it"), "{why}");
        assert!(why.contains("came in to") && why.contains("no bank file shows that side"), "{why}");
        assert!(why.contains("900.00") && why.contains("2026-09-05"), "{why}");
        // Only the deposit has one.
        let why = strong_suggestion(&s, &proof(&[11]), &none, &o, &n).unwrap();
        assert!(why.contains("no bank file shows that side"), "{why}");
        // No bank row on either side: no suggestion.
        assert!(strong_suggestion(&s, &proof(&[]), &none, &o, &n).is_none());
    }

    #[test]
    fn a_one_bank_row_pair_keeps_every_guard() {
        let none = HashSet::new();
        let one = |s: &Store| {
            let (o, n) = (s.txns[0].clone(), s.txns[1].clone());
            strong_suggestion(s, &proof(&[10]), &none, &o, &n)
        };
        assert!(one(&pair()).is_some());
        // A person: an e-transfer text on either side.
        for side in [0, 1] {
            let mut s = pair();
            s.txns[side].text = "INTERAC E-TRANSFER FROM A FRIEND".into();
            assert!(one(&s).is_none(), "person on side {side}");
        }
        // A shop: a spending category fits its text.
        let mut s = pair();
        s.txns[0].text = "UBER EATS 123".into();
        assert!(one(&s).is_none());
        // Income on the deposit.
        let mut s = pair();
        s.txns[1].text = "ACME CORP PAYROLL".into();
        assert!(one(&s).is_none());
        // An untracked account.
        let s = pair();
        let (o, n) = (s.txns[0].clone(), s.txns[1].clone());
        assert!(strong_suggestion(&s, &proof(&[10]), &[2].into(), &o, &n).is_none());
        // A second candidate (and a fee-sized one).
        for third in [row(12, 3, 90000, 6), row(12, 3, 89_900, 6)] {
            let mut s = pair();
            s.txns.push(third);
            assert!(one(&s).is_none());
        }
        // Pending, or in another currency.
        let mut s = pair();
        s.txns[1].pending = true;
        assert!(one(&s).is_none());
        let mut s = pair();
        s.accounts[1].currency = "USD".into();
        assert!(one(&s).is_none());
        // A category set by hand is named, not hidden.
        let mut s = pair();
        cat(&mut s, 10, &["Housing", "Rent"], "");
        assert!(one(&s).unwrap().contains("a category you set is dropped"));
    }
}
