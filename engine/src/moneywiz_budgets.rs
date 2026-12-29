//! `moneywiz budgets`: what each top-level expense category cost over the
//! last 12 full months, and a monthly rollover budget that spends less.
//!
//! A rollover budget carries what is left into the next month, so a monthly
//! amount of a year's target / 12 also covers rare big costs (two trips a
//! year). The target is the 12-month spend cut by `cut` percent, rounded to an
//! easy number. Totals only: no payee, account or single row, so it passes the
//! `agent:aggregates` gate.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};

use crate::moneywiz::{Budget, MwTxn, Store};
use crate::moneywiz_edit::BudgetEdit;
use crate::strategy::py::money;

type Month = (i32, u32);

fn months_before(today: NaiveDate, n: u32) -> Vec<Month> {
    let mut out = Vec::new();
    let (mut y, mut m) = (today.year(), today.month());
    for _ in 0..n {
        if m == 1 {
            y -= 1;
            m = 12;
        } else {
            m -= 1;
        }
        out.push((y, m));
    }
    out.reverse();
    out
}

/// Whole dollars with thousands commas, no sign: each table names its currency.
fn whole(cents: i64) -> String {
    let s = money((cents as f64 / 100.0).round()).replacen('$', "", 1);
    s.strip_suffix(".00").map_or(s.clone(), str::to_string)
}

/// Round a monthly amount in cents to an easy number of dollars: steps of
/// 10 under 100, 25 under 500, 50 under 2,000, then 100.
pub fn easy(cents: i64) -> i64 {
    let dollars = cents as f64 / 100.0;
    let step = if dollars < 100.0 {
        10.0
    } else if dollars < 500.0 {
        25.0
    } else if dollars < 2000.0 {
        50.0
    } else {
        100.0
    };
    ((dollars / step).round() * step).max(step) as i64
}

fn median(mut v: Vec<i64>) -> i64 {
    if v.is_empty() {
        return 0;
    }
    v.sort_unstable();
    let mid = v.len() / 2;
    if v.len() % 2 == 1 {
        v[mid]
    } else {
        (v[mid - 1] + v[mid]) / 2
    }
}

struct Spend {
    /// month -> spend in cents (refunds lower it)
    months: BTreeMap<Month, i64>,
    /// subcategory -> 12-month spend
    subs: BTreeMap<String, i64>,
}

/// The report. `tops` empty: every top-level category with spending.
pub fn render(store: &Store, tops: &[String], today: NaiveDate, cut: u32) -> String {
    let year = months_before(today, 12);
    let now: Month = (today.year(), today.month());
    let first = NaiveDate::from_ymd_opt(year[0].0, year[0].1, 1).unwrap_or(today);
    // The currency of most rows in these months is the budget currency (an
    // old account in another currency may hold more rows overall); others
    // are listed apart.
    let mut cur_rows: BTreeMap<String, usize> = BTreeMap::new();
    for t in store.txns.iter().filter(|t| t.date >= first) {
        if let Some(a) = store.account(t.account) {
            *cur_rows.entry(a.currency.clone()).or_default() += 1;
        }
    }
    let home = cur_rows
        .iter()
        .max_by_key(|(_, n)| **n)
        .map_or(String::new(), |(c, _)| c.clone());
    let mut by: BTreeMap<String, Spend> = BTreeMap::new();
    let mut other: BTreeMap<(String, String), i64> = BTreeMap::new();
    let mut left_food = false;
    for t in &store.txns {
        let Some(top) = t.category.first() else {
            continue;
        };
        if t.date < first || t.is_correction() || t.entity.contains("Transfer") {
            continue;
        }
        // Only expense categories: income rows are not spending.
        if t.category_kind == Some(2) || crate::moneywiz_history::outside_investment(t) {
            continue;
        }
        if crate::budget_rules::is_food_group(top) {
            left_food = true;
            continue;
        }
        let name = match tops.iter().find(|w| w.eq_ignore_ascii_case(top)) {
            Some(w) => w.clone(),
            None if tops.is_empty() => top.clone(),
            None => continue,
        };
        let cur = store
            .account(t.account)
            .map_or(String::new(), |a| a.currency.clone());
        if cur != home {
            *other.entry((name, cur)).or_default() -= t.cents;
            continue;
        }
        let s = by.entry(name).or_insert_with(|| Spend {
            months: BTreeMap::new(),
            subs: BTreeMap::new(),
        });
        *s.months.entry((t.date.year(), t.date.month())).or_default() -= t.cents;
        if t.date.year() != now.0 || t.date.month() != now.1 {
            let sub = t
                .category
                .get(1)
                .cloned()
                .unwrap_or_else(|| "(no subcategory)".into());
            *s.subs.entry(sub).or_default() -= t.cents;
        }
    }
    let label = if home.is_empty() { "?" } else { &home };
    let mut out = format!(
        "# MoneyWiz budgets\n\nLast 12 full months: {}-{:02} to {}-{:02}, in {label}. \
         Target = 12-month spend minus {cut}%, divided by 12, rounded. \
         Set each as a monthly budget with rollover on: what you do not spend carries over, \
         so the monthly amount also pays for rare big costs.\n\n",
        year[0].0, year[0].1, year[11].0, year[11].1
    );
    if left_food {
        out.push_str(&format!("- {}\n", crate::budget_rules::FOOD_BUDGET_NOTE));
    }
    for w in tops {
        if !by.contains_key(w) && !crate::budget_rules::is_food_group(w) {
            out.push_str(&format!(
                "- No spending under \"{w}\" in these months. `moneywiz categories list` lists the names.\n"
            ));
        }
    }
    let mut rows: Vec<(&String, &Spend, i64)> = by
        .iter()
        .map(|(k, s)| (k, s, year.iter().filter_map(|m| s.months.get(m)).sum()))
        .filter(|(_, _, total)| *total > 0)
        .collect();
    rows.sort_by_key(|(_, _, total)| -total);
    if rows.is_empty() {
        out.push_str("No spending to budget.\n");
        return out;
    }
    out.push_str(
        "| Category | 12 months | Per month | Typical month | Biggest month | Months with spend | Target / month | Target / year | Saves / year | This month so far |\n\
         |---|---:|---:|---:|---:|---:|---:|---:|---:|---:|\n",
    );
    let mut sums = [0i64; 4];
    for (name, s, total) in &rows {
        let per: Vec<i64> = year
            .iter()
            .map(|m| s.months.get(m).copied().unwrap_or(0))
            .collect();
        let target = easy(total * (100 - cut as i64) / 100 / 12);
        let saves = total - target * 100 * 12;
        let so_far = s.months.get(&now).copied().unwrap_or(0);
        sums[0] += total;
        sums[1] += target;
        sums[2] += saves;
        sums[3] += so_far;
        out.push_str(&format!(
            "| {name} | {} | {} | {} | {} | {} of 12 | **{}** | {} | {} | {} |\n",
            whole(*total),
            whole(total / 12),
            whole(median(per.clone())),
            whole(per.iter().copied().max().unwrap_or(0)),
            per.iter().filter(|c| **c > 0).count(),
            whole(target * 100),
            whole(target * 1200),
            whole(saves),
            whole(so_far),
        ));
    }
    out.push_str(&format!(
        "| **All** | **{}** | **{}** | | | | **{}** | **{}** | **{}** | **{}** |\n\n",
        whole(sums[0]),
        whole(sums[0] / 12),
        whole(sums[1] * 100),
        whole(sums[1] * 1200),
        whole(sums[2]),
        whole(sums[3]),
    ));
    out.push_str(
        "\"Typical month\" is the median month. A typical month far below \"Per month\" means a few big costs: \
         rollover covers them.\n\n## Where the money went (12 months, top 5 subcategories)\n\n",
    );
    for (name, s, total) in &rows {
        let mut subs: Vec<(&String, &i64)> = s.subs.iter().filter(|(_, v)| **v > 0).collect();
        subs.sort_by_key(|(_, v)| -**v);
        let parts: Vec<String> = subs
            .iter()
            .take(5)
            .map(|(k, v)| {
                let pct = if *total > 0 { **v * 100 / total } else { 0 };
                format!("{k} {} ({pct}%)", whole(**v))
            })
            .collect();
        out.push_str(&format!("- **{name}**: {}\n", parts.join(", ")));
    }
    if !other.is_empty() {
        out.push_str("\n## Spent in other currencies (not in the targets)\n\n");
        for ((name, cur), v) in &other {
            if *v >= 50 {
                out.push_str(&format!("- {name}: {} {cur}\n", whole(*v)));
            }
        }
    }
    out
}

/// The first day of the budget period that holds `today`: the latest monthly
/// anniversary of the budget's start day (the 1st when it has no start).
fn period_start(start: Option<NaiveDate>, today: NaiveDate) -> NaiveDate {
    let day = start.map_or(1, |s| s.day());
    let on = |y: i32, m: u32| {
        (1..=day)
            .rev()
            .find_map(|d| NaiveDate::from_ymd_opt(y, m, d))
            .unwrap_or(today)
    };
    let this = on(today.year(), today.month());
    if this <= today {
        return this;
    }
    let (y, m) = if today.month() == 1 {
        (today.year() - 1, 12)
    } else {
        (today.year(), today.month() - 1)
    };
    on(y, m)
}

fn listed(items: &BTreeMap<String, i64>) -> String {
    items
        .iter()
        .map(|(n, c)| format!("{n} {}", whole(*c)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// `moneywiz budgets --check`: each budget set in MoneyWiz against the rows.
/// A budget counts a row only when the row's category is ticked in the budget
/// and the row's account is linked to it, so a new card or a new subcategory
/// silently drops out. Names and totals only, as for `render`.
pub fn check(store: &Store, budgets: &[Budget], today: NaiveDate) -> String {
    let mut out = String::from("# MoneyWiz budgets check\n\n");
    if budgets.is_empty() {
        out.push_str("MoneyWiz holds no budget.\n");
        return out;
    }
    let year_ago = months_before(today, 12)
        .first()
        .and_then(|&(y, m)| NaiveDate::from_ymd_opt(y, m, 1))
        .unwrap_or(today);
    out.push_str(
        "| Budget | Per period | Rollover | Period from | Categories | Accounts | Spent (the budget's accounts) | Spent (all accounts) | Left | Check |\n\
         |---|---:|---|---|---:|---:|---:|---:|---:|---|\n",
    );
    let mut notes = Vec::new();
    let mut good = 0;
    for b in budgets {
        let from = period_start(b.start, today);
        let spending = |t: &&MwTxn| {
            !t.is_correction()
                && !t.entity.contains("Transfer")
                && t.category_kind != Some(2)
                && !crate::moneywiz_history::outside_investment(t)
                && store
                    .account(t.account)
                    .is_some_and(|a| b.currency.is_empty() || a.currency == b.currency)
        };
        let under = |t: &MwTxn| {
            // A row on the parent of a ticked category counts here too, so it
            // is reported as not ticked instead of vanishing.
            b.categories.iter().any(|c| {
                let n = t.category.len().min(c.len());
                !t.category.is_empty() && t.category[..n] == c[..n]
            })
        };
        let (mut spent, mut spent_all) = (0i64, 0i64);
        let mut off_accounts: BTreeMap<String, i64> = BTreeMap::new();
        let mut off_categories: BTreeMap<String, i64> = BTreeMap::new();
        for t in store.txns.iter().filter(spending) {
            if t.date < year_ago || t.date > today || !under(t) {
                continue;
            }
            let now = t.date >= from;
            let ticked = b.categories.contains(&t.category);
            if now {
                spent_all -= t.cents;
            }
            if ticked && b.accounts.contains(&t.account) {
                if now {
                    spent -= t.cents;
                }
            } else if !ticked {
                *off_categories.entry(t.category.join(" > ")).or_default() -= t.cents;
            } else {
                let name = store
                    .account(t.account)
                    .map_or("?".to_string(), |a| a.name.clone());
                *off_accounts.entry(name).or_default() -= t.cents;
            }
        }
        let mut problems = Vec::new();
        if b.categories.is_empty() {
            problems.push("no category ticked".to_string());
            notes.push(format!(
                "- **{}**: no category is ticked, so it counts no row. In MoneyWiz open the budget, Edit, Select Categories, and tick the categories it covers.",
                b.name
            ));
        }
        if b.accounts.is_empty() {
            problems.push("no account linked".to_string());
            notes.push(format!(
                "- **{}**: no account is linked, so it counts no row. In MoneyWiz open the budget, Edit, Accounts, and tick the accounts it covers.",
                b.name
            ));
        }
        if !off_accounts.is_empty() {
            problems.push(format!("{} account(s) not linked", off_accounts.len()));
            notes.push(format!(
                "- **{}**: rows in its categories sit in accounts the budget does not count (last 12 months): {}. In MoneyWiz open the budget, Edit, Accounts, and tick them.",
                b.name,
                listed(&off_accounts)
            ));
        }
        if !off_categories.is_empty() {
            problems.push(format!(
                "{} subcategory(ies) not ticked",
                off_categories.len()
            ));
            notes.push(format!(
                "- **{}**: subcategories under its categories hold rows but are not ticked (last 12 months): {}. In MoneyWiz open the budget, Edit, Select Categories, and tick them.",
                b.name,
                listed(&off_categories)
            ));
        }
        if !b.empty_twins.is_empty() {
            problems.push("an empty copy of a category is ticked".to_string());
            notes.push(format!(
                "- **{}**: these categories exist twice, and the ticked copy holds no rows: {}. Tick the copy that holds rows.",
                b.name,
                b.empty_twins
                    .iter()
                    .map(|p| p.join(" > "))
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        if problems.is_empty() {
            good += 1;
        }
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            b.name,
            whole(b.cents),
            if b.rollover { "on" } else { "off" },
            from,
            b.categories.len(),
            b.accounts.len(),
            whole(spent),
            whole(spent_all),
            if b.rollover {
                format!("{} + rollover", whole(b.cents - spent))
            } else {
                whole(b.cents - spent)
            },
            if problems.is_empty() {
                "counts every row".to_string()
            } else {
                problems.join("; ")
            }
        ));
    }
    out.push_str(&format!(
        "\n{good} of {} budgets count every row of their categories.\n",
        budgets.len()
    ));
    if !notes.is_empty() {
        out.push_str("\n## To fix in MoneyWiz\n\n");
        out.push_str(&notes.join("\n"));
        out.push('\n');
    }
    out.push_str(
        "\n\"Spent (the budget's accounts)\" is what MoneyWiz shows for this period: rows in a ticked category and a linked account. \"Spent (all accounts)\" adds rows the budget leaves out. Compare the first with the Budgets tab.\n",
    );
    out
}

/// `moneywiz budgets --fix`: the changes that make every budget count every
/// row of its categories, and the deletes the owner named in
/// `[moneywiz.budgets] delete`. A budget is found by its name, so a name
/// held by two budgets is a problem, not an edit. A subcategory or a parent
/// of a ticked category that holds spending rows in the last 12 months gets
/// ticked. Accounts are not touched.
pub fn fix_edits(
    store: &Store,
    budgets: &[Budget],
    delete: &[String],
    today: NaiveDate,
) -> (Vec<BudgetEdit>, Vec<String>) {
    let year_ago = months_before(today, 12)
        .first()
        .and_then(|&(y, m)| NaiveDate::from_ymd_opt(y, m, 1))
        .unwrap_or(today);
    let mut edits = Vec::new();
    let mut problems = Vec::new();
    let mut named: BTreeMap<&str, usize> = BTreeMap::new();
    for b in budgets {
        *named.entry(b.name.as_str()).or_default() += 1;
    }
    for name in delete {
        match named.get(name.as_str()) {
            None => problems.push(format!("no budget named \"{name}\" to delete")),
            Some(1) => {
                if let Some(b) = budgets.iter().find(|b| &b.name == name) {
                    edits.push(BudgetEdit {
                        name: name.clone(),
                        expect_categories: b.categories.len(),
                        tick: Vec::new(),
                        delete: true,
                    });
                }
            }
            Some(n) => problems.push(format!(
                "{n} budgets are named \"{name}\"; delete one in MoneyWiz first"
            )),
        }
    }
    for b in budgets.iter().filter(|b| !delete.contains(&b.name)) {
        let mut missing: Vec<Vec<String>> = Vec::new();
        for t in &store.txns {
            let counts = !t.is_correction()
                && !t.entity.contains("Transfer")
                && t.category_kind != Some(2)
                && !crate::moneywiz_history::outside_investment(t)
                && store
                    .account(t.account)
                    .is_some_and(|a| b.currency.is_empty() || a.currency == b.currency)
                && t.date >= year_ago
                && t.date <= today
                && !t.category.is_empty()
                && b.categories.iter().any(|c| {
                    let n = t.category.len().min(c.len());
                    t.category[..n] == c[..n]
                });
            if counts && !b.categories.contains(&t.category) && !missing.contains(&t.category) {
                missing.push(t.category.clone());
            }
        }
        if missing.is_empty() {
            continue;
        }
        if named.get(b.name.as_str()) != Some(&1) {
            let p = format!(
                "{} budgets are named \"{}\"; rename one in MoneyWiz first",
                named.get(b.name.as_str()).copied().unwrap_or(0),
                b.name
            );
            if !problems.contains(&p) {
                problems.push(p);
            }
            continue;
        }
        missing.sort();
        edits.push(BudgetEdit {
            name: b.name.clone(),
            expect_categories: b.categories.len(),
            tick: missing,
            delete: false,
        });
    }
    edits.sort_by(|a, b| a.name.cmp(&b.name));
    edits.dedup_by(|a, b| a.name == b.name);
    (edits, problems)
}

/// The dry run's text for `budgets --fix`: counts and budget names only.
pub fn render_fix(edits: &[BudgetEdit], problems: &[String]) -> String {
    let mut out = String::from("# MoneyWiz budgets fix\n\n");
    let ticks: usize = edits.iter().map(|e| e.tick.len()).sum();
    let deletes = edits.iter().filter(|e| e.delete).count();
    if edits.is_empty() {
        out.push_str("Nothing to change: every budget counts every row of its categories.\n");
    } else {
        out.push_str(&format!(
            "{} budget change(s): {ticks} categories to tick, {deletes} budget(s) to delete.\n\n",
            edits.len()
        ));
        for e in edits {
            if e.delete {
                out.push_str(&format!("- {}: delete\n", e.name));
            } else {
                out.push_str(&format!("- {}: tick {} categories\n", e.name, e.tick.len()));
            }
        }
    }
    for p in problems {
        out.push_str(&format!("\nSkipped: {p}\n"));
    }
    out
}

/// After a write: each budget edit is in the database at `db`. Returns the
/// report line and how many edits are missing.
pub fn verify_fix(db: &std::path::Path, edits: &[BudgetEdit]) -> (String, usize) {
    if edits.is_empty() {
        return (String::new(), 0);
    }
    let now = match crate::moneywiz::budgets(db) {
        Ok(b) => b,
        Err(e) => return (format!("Budgets could not be read: {e}\n"), edits.len()),
    };
    let mut bad = 0;
    for e in edits {
        let found = now.iter().find(|b| b.name == e.name);
        let ok = if e.delete {
            found.is_none()
        } else {
            found.is_some_and(|b| e.tick.iter().all(|c| b.categories.contains(c)))
        };
        if !ok {
            bad += 1;
        }
    }
    (
        format!(
            "Verified {} of {} budget changes.\n",
            edits.len() - bad,
            edits.len()
        ),
        bad,
    )
}
