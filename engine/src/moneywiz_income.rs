//! `moneywiz income`: money in under one top-level MoneyWiz category (default
//! `Employer`), per month and per subcategory, read from the MoneyWiz
//! database. Totals, counts and the typical deposit only: no payee, account
//! or single row, so it passes the `agent:aggregates` gate.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};

use crate::moneywiz::Store;
use crate::strategy::py::money;

/// A month as (year, month).
type Month = (i32, u32);

fn month_name((y, m): Month) -> String {
    format!("{y}-{m:02}")
}

/// The `n` months before `today`'s month, oldest first.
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

/// A 12-month total per month, rounded to the nearest cent (integer division
/// would drop the remainder).
fn per_month(cents: i64) -> i64 {
    (cents as f64 / 12.0).round() as i64
}

fn cad(cents: i64) -> String {
    // No currency sign: each table names its currency.
    money(cents as f64 / 100.0).replacen('$', "", 1)
}

/// The report: a table per currency of the last `months` full months plus
/// this month to date, then a 12-month summary per subcategory.
pub fn render(store: &Store, top: &str, today: NaiveDate, months: u32) -> String {
    let mut out = format!("# MoneyWiz income: {top}\n\n");
    // (currency, sub) -> month -> deposits in cents
    let mut by: BTreeMap<(String, String), BTreeMap<Month, Vec<i64>>> = BTreeMap::new();
    // (currency, sub, account name, entity) -> month -> deposits, for the breakdowns
    type Key = (String, String, String, String);
    let mut detail: BTreeMap<Key, BTreeMap<Month, Vec<i64>>> = BTreeMap::new();
    let mut corrections = 0;
    for t in &store.txns {
        let Some(first) = t.category.first() else {
            continue;
        };
        if !first.eq_ignore_ascii_case(top) || crate::moneywiz_history::outside_investment(t) {
            continue;
        }
        if t.is_correction() {
            corrections += 1;
            continue;
        }
        let acct = store.account(t.account);
        let cur = acct.map_or(String::new(), |a| a.currency.clone());
        let name = acct.map_or("(unknown account)".into(), |a| a.name.clone());
        let sub = t
            .category
            .get(1)
            .cloned()
            .unwrap_or_else(|| "(no subcategory)".into());
        detail
            .entry((cur.clone(), sub.clone(), name, t.entity.clone()))
            .or_default()
            .entry((t.date.year(), t.date.month()))
            .or_default()
            .push(t.cents);
        by.entry((cur, sub))
            .or_default()
            .entry((t.date.year(), t.date.month()))
            .or_default()
            .push(t.cents);
    }
    if by.is_empty() {
        out.push_str(&format!(
            "No rows under a top-level category named \"{top}\". `moneywiz categories` lists the names.\n"
        ));
        return out;
    }
    let window = months_before(today, months);
    let now: Month = (today.year(), today.month());
    let year = months_before(today, 12);
    // A currency with no row in the window adds only empty tables: skip it.
    let currencies: BTreeSet<String> = by
        .iter()
        .filter(|(_, bm)| window.iter().chain([&now]).any(|m| bm.contains_key(m)))
        .map(|((c, _), _)| c.clone())
        .collect();
    for cur in &currencies {
        let subs: Vec<&String> = by
            .keys()
            .filter(|(c, _)| c == cur)
            .map(|(_, s)| s)
            .collect();
        let label = if cur.is_empty() { "unknown currency" } else { cur };
        out.push_str(&format!("## Per month ({label})\n\n| Month |"));
        for s in &subs {
            out.push_str(&format!(" {s} |"));
        }
        out.push_str(" Total |\n|---|");
        for _ in &subs {
            out.push_str("---:|");
        }
        out.push_str("---:|\n");
        for m in window.iter().chain(std::iter::once(&now)) {
            let name = if *m == now {
                format!("{} (to date)", month_name(*m))
            } else {
                month_name(*m)
            };
            out.push_str(&format!("| {name} |"));
            let mut total = 0;
            for s in &subs {
                let rows = by
                    .get(&(cur.clone(), (*s).clone()))
                    .and_then(|bm| bm.get(m));
                let sum: i64 = rows.map_or(0, |r| r.iter().sum());
                let n = rows.map_or(0, Vec::len);
                total += sum;
                if n == 0 {
                    out.push_str(" — |");
                } else {
                    out.push_str(&format!(" {} ({n}) |", cad(sum)));
                }
            }
            out.push_str(&format!(" {} |\n", cad(total)));
        }
        out.push_str(&format!(
            "\n## Last 12 full months ({label}, {} to {})\n\n\
             | Subcategory | Deposits | Total | Per month | Typical deposit |\n|---|---:|---:|---:|---:|\n",
            month_name(year[0]),
            month_name(year[11])
        ));
        let mut all = 0;
        for s in &subs {
            let bm = &by[&(cur.clone(), (*s).clone())];
            let rows: Vec<i64> = year
                .iter()
                .filter_map(|m| bm.get(m))
                .flatten()
                .copied()
                .collect();
            let sum: i64 = rows.iter().sum();
            all += sum;
            out.push_str(&format!(
                "| {s} | {} | {} | {} | {} |\n",
                rows.len(),
                cad(sum),
                cad(per_month(sum)),
                cad(median(rows.clone()))
            ));
        }
        out.push_str(&format!(
            "| **All** | | **{}** | **{}** | |\n\n",
            cad(all),
            cad(per_month(all))
        ));
        // Where the rows sit and how big they are: a pay cheque is one large
        // deposit per pay day, so small rows or transfers point to rows filed
        // under this category by mistake.
        let in_year = |bm: &BTreeMap<Month, Vec<i64>>| -> Vec<i64> {
            year.iter()
                .filter_map(|m| bm.get(m))
                .flatten()
                .copied()
                .collect()
        };
        let mut rows_by: Vec<(String, Vec<i64>)> = detail
            .iter()
            .filter(|((c, ..), _)| c == cur)
            .map(|((_, s, a, e), bm)| (format!("{s} | {a} | {e}"), in_year(bm)))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        rows_by.sort_by_key(|(_, v)| -v.iter().sum::<i64>());
        if !rows_by.is_empty() {
            out.push_str(&format!(
                "### By account and row type ({label}, last 12 full months)\n\n\
                 | Subcategory | Account | Row type | Rows | Total | Typical row |\n|---|---|---|---:|---:|---:|\n"
            ));
            for (k, v) in &rows_by {
                let sum: i64 = v.iter().sum();
                out.push_str(&format!(
                    "| {k} | {} | {} | {} |\n",
                    v.len(),
                    cad(sum),
                    cad(median(v.clone()))
                ));
            }
            out.push('\n');
        }
        const BANDS: [(i64, i64, &str); 5] = [
            (i64::MIN, 0, "under 0 (refunds)"),
            (0, 50_000, "0 to 500"),
            (50_000, 200_000, "500 to 2,000"),
            (200_000, 1_000_000, "2,000 to 10,000"),
            (1_000_000, i64::MAX, "10,000 and up"),
        ];
        for s in &subs {
            let rows = in_year(&by[&(cur.clone(), (*s).clone())]);
            if rows.len() < 2 {
                continue;
            }
            out.push_str(&format!(
                "### {s} by row size ({label}, last 12 full months)\n\n\
                 | Row size | Rows | Total | Typical row |\n|---|---:|---:|---:|\n"
            ));
            for (lo, hi, name) in BANDS {
                let v: Vec<i64> = rows.iter().copied().filter(|c| *c >= lo && *c < hi).collect();
                if v.is_empty() {
                    continue;
                }
                let sum: i64 = v.iter().sum();
                out.push_str(&format!(
                    "| {name} | {} | {} | {} |\n",
                    v.len(),
                    cad(sum),
                    cad(median(v))
                ));
            }
            out.push('\n');
        }
    }
    out.push_str(
        "Amounts are what MoneyWiz recorded as money in (after tax and payroll deductions for pay). \
         \"Typical deposit\" is the median row. A cell reads total (rows).\n",
    );
    if corrections > 0 {
        out.push_str(&format!(
            "Left out {corrections} cashcast correction row(s) in this category.\n"
        ));
    }
    out
}
