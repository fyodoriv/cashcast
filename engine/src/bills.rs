//! `cards bills`: every recurring bill or subscription, the card that pays
//! it now and the card that earns the most on it today, with one one-time
//! reminder per switch.
//!
//! Builds on `charges` (the recurring series) and `cards` (rates, caps and
//! the pick per category). Billers that take no card, or charge a fee for
//! one (rent services, tax, most utilities), are flagged and never switched.
//! The report names billers, accounts and amounts, so the CLI sends it
//! through the output gate (`agent:strategy`). Nothing here changes a
//! payment method or moves money: the owner makes each switch.

use std::collections::BTreeMap;
use std::fmt::Write;

use crate::cards::{self, Report, Wallet};
use crate::charges::{self, Alias, Series};
use crate::export::Txn;
use crate::money::fmt_cents;

/// A switch that gains less than this many cents a year is not worth a reminder.
pub const MIN_GAIN_YEAR: i64 = 100;
/// A bank-paid series under this many cents a charge is not a bill.
pub const MIN_BILL: i64 = 100;

const WHERE_DEFAULT: &str = "the biller's site or app: Account, Billing or Payment method";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Move it to the best card: a reminder.
    Switch,
    /// Paid from a bank account: check the biller takes cards with no fee first.
    Check,
    /// The biller charges a fee for card payments: keep it as it is.
    Fee,
    /// The biller takes no credit card.
    NoCard,
    /// Already on the best card, or the gain is too small.
    Keep,
    /// A bank row with no known biller or category (fees, transfers, bill
    /// payments): listed, never priced.
    Unknown,
}

#[derive(Debug, Clone)]
pub struct Line {
    pub merchant: String,
    pub account: String,
    pub currency: String,
    pub cadence: &'static str,
    pub median_cents: i64,
    pub per_year: i64,
    /// The reward category it codes as.
    pub category: String,
    /// The wallet card id that pays it now; None when a bank account pays it.
    pub pays_with: Option<String>,
    pub now_rate: f64,
    pub best: Option<String>,
    pub best_rate: f64,
    /// Cash back a year the best card adds, in cents.
    pub gain_year: i64,
    pub action: Action,
    pub why: String,
    pub manage: Option<String>,
}

fn alias<'a>(aliases: &'a [Alias], merchant: &str) -> Option<&'a Alias> {
    aliases.iter().find(|a| a.name == merchant)
}

/// The most common category path of the merchant's rows on that account.
fn category_path(txns: &[Txn], aliases: &[Alias], s: &Series) -> String {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for t in txns {
        if t.account == s.account
            && t.cents < 0
            && t.transfer.is_empty()
            && charges::merchant(&t.text, aliases) == s.merchant
        {
            *count.entry(t.category.join(" > ")).or_insert(0) += 1;
        }
    }
    count
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(p, _)| p)
        .unwrap_or_default()
}

fn card_of<'a>(wallet: &'a Wallet, account: &str) -> Option<&'a cards::Card> {
    wallet
        .cards
        .iter()
        .find(|c| c.accounts.iter().any(|a| a == account))
}

/// Every active recurring bill with its best card and what to do.
pub fn plan(
    wallet: &Wallet,
    report: &Report,
    all: &[Series],
    txns: &[Txn],
    aliases: &[Alias],
) -> Vec<Line> {
    let active: Vec<&Series> = all
        .iter()
        .filter(|s| s.active && s.cadence.is_some())
        .collect();
    // One line per bill: a bank export and MoneyWiz can hold the same charges
    // under two account names, posted days apart. Same merchant, cadence and
    // usual amount is one bill; the copy on a wallet card wins, and the line
    // names the other account (a true duplicate is what `charges` reports).
    let same = |a: &Series, b: &Series| {
        a.merchant == b.merchant
            && a.cadence == b.cadence
            && (charges::mirrored(a, b)
                || (a.median_cents - b.median_cents).abs() * 50 <= a.median_cents.max(1))
    };
    let mut kept: Vec<(&Series, Vec<String>)> = Vec::new();
    for s in active {
        if let Some((k, also)) = kept.iter_mut().find(|(k, _)| same(k, s)) {
            if card_of(wallet, &k.account).is_none() && card_of(wallet, &s.account).is_some() {
                also.push(k.account.clone());
                *k = s;
            } else {
                also.push(s.account.clone());
            }
            continue;
        }
        kept.push((s, Vec::new()));
    }
    let mut out = Vec::new();
    for (s, also) in kept {
        let cadence = s.cadence.expect("filtered");
        let info = alias(aliases, &s.merchant);
        let category = if !s.currency.is_empty() && s.currency != "CAD" {
            "foreign".to_string()
        } else if let Some(c) = info.and_then(|a| a.category.clone()) {
            c
        } else {
            cards::reward_category(&category_path(txns, aliases, s), &wallet.overrides).to_string()
        };
        let pays_with = card_of(wallet, &s.account).map(|c| c.id.clone());
        let now_rate = pays_with
            .as_deref()
            .map_or(0.0, |id| cards::rate_for(wallet, report, id, &category));
        let pick = report.picks.iter().find(|p| p.category == category);
        let (best, best_rate) = match pick.filter(|p| !p.card.is_empty()) {
            Some(p) => (Some(p.card.clone()), p.rate),
            None => wallet
                .cards
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        cards::rate_for(wallet, report, &c.id, &category),
                    )
                })
                .fold(
                    (None, 0.0),
                    |acc, (id, r)| {
                        if r > acc.1 { (Some(id), r) } else { acc }
                    },
                ),
        };
        let per_year = cadence.per_year();
        let yearly = s.median_cents * per_year;
        let gain_year = if best.is_some() && best != pays_with {
            ((yearly as f64) * (best_rate - now_rate)).round().max(0.0) as i64
        } else {
            0
        };
        let notes = info.and_then(|a| a.notes.clone()).unwrap_or_default();
        let (action, why) = match info.and_then(|a| a.card.as_deref()) {
            Some("no") => (Action::NoCard, format!("takes no credit card. {notes}")),
            Some(_) => (
                Action::Fee,
                format!("a card payment costs a fee that eats the cash back. {notes}"),
            ),
            None if category == "rent" => (
                Action::Fee,
                "rent by card goes through a service with a fee; `cards now` plans the rent card"
                    .into(),
            ),
            None if category == "bank_only" => (
                Action::NoCard,
                "its category (tax, loan, transfer, savings) is paid from the bank".into(),
            ),
            None if best.is_none() => (Action::Keep, "no card in the wallet earns on it".into()),
            // Bank rows with no known biller or category (fees, transfers,
            // bill payments): too vague to price a switch.
            None if pays_with.is_none()
                && (info.is_none() && category == "other" || s.median_cents < MIN_BILL) =>
            {
                (Action::Unknown, String::new())
            }
            None if pays_with.is_none() => (
                Action::Check,
                format!(
                    "{} is not a card in profile.toml: if it is one, add it to that card's `accounts`; if it is a bank account, first check that the biller takes cards with no fee",
                    s.account
                ),
            ),
            None if gain_year < MIN_GAIN_YEAR => (
                Action::Keep,
                if best == pays_with {
                    "already on the best card".into()
                } else {
                    format!("gain under {} a year", fmt_cents(MIN_GAIN_YEAR))
                },
            ),
            None => (Action::Switch, String::new()),
        };
        let gain_year = if matches!(action, Action::Fee | Action::NoCard | Action::Unknown) {
            0
        } else {
            gain_year
        };
        let mut why = why.trim().to_string();
        if action == Action::Switch
            && let Some((left, resets)) = pick.and_then(|p| p.cap_left)
            && left < yearly
        {
            why = format!(
                "cap left {}{}: the rate drops once it is used",
                fmt_cents(left),
                resets.map_or(String::new(), |d| format!(" until {d}"))
            );
        }
        if !also.is_empty() {
            let note = format!(
                "the same charges also show on {}: one bill in two files, or a duplicate (`charges`)",
                also.join(", ")
            );
            why = if why.is_empty() {
                note
            } else {
                format!("{why}; {note}")
            };
        }
        out.push(Line {
            merchant: s.merchant.clone(),
            account: s.account.clone(),
            currency: s.currency.clone(),
            cadence: cadence.name(),
            median_cents: s.median_cents,
            per_year,
            category,
            pays_with,
            now_rate,
            best,
            best_rate,
            gain_year,
            action,
            why,
            manage: info.and_then(|a| a.manage.clone()),
        });
    }
    let rank = |a: Action| match a {
        Action::Switch => 0,
        Action::Check => 1,
        Action::Fee | Action::NoCard => 2,
        Action::Keep => 3,
        Action::Unknown => 4,
    };
    out.sort_by(|a, b| {
        rank(a.action)
            .cmp(&rank(b.action))
            .then(b.gain_year.cmp(&a.gain_year))
            .then(a.merchant.cmp(&b.merchant))
    });
    out
}

fn pct(rate: f64) -> String {
    let p = rate * 100.0;
    if (p - p.round()).abs() < 0.005 {
        format!("{p:.0}%")
    } else {
        format!("{p:.2}%")
    }
}

fn name(wallet: &Wallet, id: &str) -> String {
    wallet
        .cards
        .iter()
        .find(|c| c.id == id)
        .map_or(id.to_string(), |c| c.name.clone())
}

fn slug(text: &str) -> String {
    text.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

fn amount(l: &Line) -> String {
    let n = fmt_cents(l.median_cents);
    if l.currency.is_empty() || l.currency == "CAD" {
        n
    } else {
        format!("{n} {}", l.currency)
    }
}

/// The task id of a switch: stable while the bill and the target card stay.
pub fn task_id(l: &Line) -> String {
    format!(
        "bill-card-{}-{}",
        slug(&l.merchant),
        l.best.as_deref().unwrap_or_default()
    )
}

/// One `[[tasks]]` block per switch, for profile.toml: one-time `settings`
/// tasks that `sync all` sends to Reminders. Never `every`.
pub fn tasks_toml(wallet: &Wallet, lines: &[Line]) -> String {
    let mut tasks = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for l in lines.iter().filter(|l| l.action == Action::Switch) {
        // Two plans of one merchant: the second id gets "-2", and so on.
        let base = task_id(l);
        let n = ids.iter().filter(|i| **i == base).count();
        ids.push(base.clone());
        let id = if n == 0 {
            base
        } else {
            format!("{base}-{}", n + 1)
        };
        let to = name(wallet, l.best.as_deref().unwrap_or_default());
        let from = l
            .pays_with
            .as_deref()
            .map_or(l.account.clone(), |id| name(wallet, id));
        let mut t = toml::Table::new();
        t.insert("id".into(), id.into());
        t.insert(
            "title".into(),
            format!("Move {} to {to}", l.merchant).into(),
        );
        t.insert(
            "notes".into(),
            format!(
                "Where: {}. Why: {} earns {} on {to}, {} on {from} now: about {} a year more ({} {}).{}",
                l.manage.as_deref().unwrap_or(WHERE_DEFAULT),
                l.category,
                pct(l.best_rate),
                pct(l.now_rate),
                fmt_cents(l.gain_year),
                l.cadence,
                amount(l),
                if l.why.is_empty() {
                    String::new()
                } else {
                    format!(" Note: {}.", l.why)
                }
            )
            .into(),
        );
        t.insert("kind".into(), "settings".into());
        tasks.push(toml::Value::Table(t));
    }
    if tasks.is_empty() {
        return String::new();
    }
    let mut doc = toml::Table::new();
    doc.insert("tasks".into(), toml::Value::Array(tasks));
    toml::to_string(&doc).unwrap_or_default()
}

/// The bills report, with the reminder blocks at the end.
pub fn render(wallet: &Wallet, lines: &[Line], today: chrono::NaiveDate) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "# Bills and the card that pays them ({today})\n");
    let _ = writeln!(
        o,
        "For the owner only: it names billers, accounts and amounts. Bills are active recurring charges from the inbox (`charges`); rates and caps are as they stand today (`cards now`).\n"
    );
    let _ = writeln!(o, "Bills found: {}.", lines.len());
    let pays = |l: &Line| match &l.pays_with {
        Some(id) => format!("{} ({})", name(wallet, id), pct(l.now_rate)),
        None => format!("{} (not a wallet card)", l.account),
    };
    let best = |l: &Line| {
        l.best.as_deref().map_or("—".to_string(), |id| {
            format!("{} ({})", name(wallet, id), pct(l.best_rate))
        })
    };
    let pick =
        |a: &[Action]| -> Vec<&Line> { lines.iter().filter(|l| a.contains(&l.action)).collect() };
    let switch = pick(&[Action::Switch]);
    let _ = writeln!(o, "\n## Switch ({})\n", switch.len());
    if switch.is_empty() {
        let _ = writeln!(o, "None: every bill a card can pay is on its best card.");
    } else {
        let _ = writeln!(
            o,
            "| Bill | Every | Usual | Spending | Pays now | Move to | Gain a year | Where to change |"
        );
        let _ = writeln!(o, "|---|---|---|---|---|---|---|---|");
        for l in &switch {
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} | **{}** | {} | {}{} |",
                l.merchant,
                l.cadence,
                amount(l),
                l.category,
                pays(l),
                best(l),
                fmt_cents(l.gain_year),
                l.manage.as_deref().unwrap_or(WHERE_DEFAULT),
                if l.why.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", l.why)
                }
            );
        }
        let total: i64 = switch.iter().map(|l| l.gain_year).sum();
        let _ = writeln!(o, "\nTotal gain: about {} a year.", fmt_cents(total));
    }
    let simple = |o: &mut String, title: &str, list: Vec<&Line>, gain: bool| {
        let _ = writeln!(o, "\n## {title} ({})\n", list.len());
        if list.is_empty() {
            let _ = writeln!(o, "None.");
            return;
        }
        for l in list {
            let _ = writeln!(
                o,
                "- {} ({} {}, {}): pays with {}; best card {}{}. {}",
                l.merchant,
                l.cadence,
                amount(l),
                l.category,
                pays(l),
                best(l),
                if gain && l.gain_year > 0 {
                    format!(", about {} a year more", fmt_cents(l.gain_year))
                } else {
                    String::new()
                },
                l.why
            );
        }
    };
    simple(&mut o, "Check first", pick(&[Action::Check]), true);
    simple(
        &mut o,
        "Do not switch",
        pick(&[Action::Fee, Action::NoCard]),
        false,
    );
    simple(
        &mut o,
        "Already on the best card",
        pick(&[Action::Keep]),
        false,
    );
    let unknown = pick(&[Action::Unknown]);
    let _ = writeln!(
        o,
        "\n## Bank rows not known as a bill ({})\n",
        unknown.len()
    );
    if unknown.is_empty() {
        let _ = writeln!(o, "None.");
    } else {
        let _ = writeln!(
            o,
            "Recurring bank rows with no known biller or category (fees, transfers, bill payments). Not priced. If one is a bill a card could pay, add a `[[merchants]]` entry with its `category`.\n"
        );
        for l in unknown {
            let _ = writeln!(
                o,
                "- {} ({} {}) from {}",
                l.merchant,
                l.cadence,
                amount(l),
                l.account
            );
        }
    }
    let blocks = tasks_toml(wallet, lines);
    let _ = writeln!(o, "\n## Reminders to add\n");
    if blocks.is_empty() {
        let _ = writeln!(o, "None.");
    } else {
        let _ = writeln!(
            o,
            "One one-time task per switch. Only after the owner confirms the list: add the blocks to profile.toml, then `bin/cashcast sync all` puts them in Reminders. Tick each one when the biller shows the new card.\n"
        );
        let _ = writeln!(o, "```toml\n{}```", blocks);
    }
    o
}
