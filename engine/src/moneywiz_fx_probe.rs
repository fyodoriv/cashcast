//! `moneywiz probe --transfers`: how MoneyWiz itself stores a transfer between
//! two accounts, for pairs in two currencies (and, for comparison, in one).
//!
//! It exists to answer one question before the writer is changed: which
//! columns of each leg MoneyWiz fills, with which sign, and how each relates to
//! the leg's own amount and the other leg's amount. The report prints only
//! column names (the schema), counts and patterns. Never an amount, a date, a
//! payee or an account name.
//!
//! For each column whose name holds AMOUNT, RATE or CURRENCY, each leg gets:
//! `empty` (no value), `zero`, or `present`; for a number its sign (`+`/`-`)
//! and which of these it equals within 0.5 %, by absolute value: this leg's
//! amount (`=this`), the other leg's amount (`=other`), the other over this
//! (`=other/this`), this over the other (`=this/other`); for a currency column
//! whether it names this leg's account currency or the other's.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use chrono::Datelike;
use rusqlite::{Connection, types::Value};

use crate::moneywiz::{LinkState, MwTxn, Store};

/// How close a value must be to count as equal to a reference, as a share.
const TOLERANCE: f64 = 0.005;

fn close(a: f64, b: f64) -> bool {
    b > 0.0 && (a - b).abs() <= TOLERANCE * b
}

/// A column of `ZSYNCOBJECT` the report looks at.
struct Col {
    name: String,
    numeric: bool,
}

fn columns(conn: &Connection) -> Result<Vec<Col>, String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(ZSYNCOBJECT)")
        .map_err(|e| format!("cannot read the MoneyWiz columns: {e}"))?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(1)?, r.get::<_, String>(2)?)))
        .map_err(|e| format!("cannot read the MoneyWiz columns: {e}"))?;
    let mut out = Vec::new();
    for row in rows {
        let (name, ty) = row.map_err(|e| format!("cannot read the MoneyWiz columns: {e}"))?;
        let up = name.to_uppercase();
        if ["AMOUNT", "RATE", "CURRENCY"].iter().any(|k| up.contains(k)) {
            let t = ty.to_uppercase();
            let numeric = ["FLOAT", "DOUBLE", "REAL", "INTEGER", "DECIMAL", "NUMERIC"]
                .iter()
                .any(|k| t.contains(k));
            out.push(Col { name, numeric });
        }
    }
    Ok(out)
}

/// The sign and relations of one number, without the number.
fn number(v: f64, this: f64, other: f64) -> String {
    if v == 0.0 {
        return "zero".into();
    }
    let a = v.abs();
    let mut rel: Vec<&str> = Vec::new();
    if close(a, this) {
        rel.push("=this");
    }
    if close(a, other) {
        rel.push("=other");
    }
    if this > 0.0 && other > 0.0 {
        if close(a, other / this) {
            rel.push("=other/this");
        }
        if close(a, this / other) {
            rel.push("=this/other");
        }
    }
    format!(
        "present {} {}",
        if v < 0.0 { "-" } else { "+" },
        if rel.is_empty() { "no match".to_string() } else { rel.join("|") }
    )
}

fn describe(col: &Col, v: &Value, this: f64, other: f64, cur_this: &str, cur_other: &str) -> String {
    match v {
        Value::Null => "empty".into(),
        Value::Integer(i) if col.numeric => number(*i as f64, this, other),
        Value::Real(f) if col.numeric => number(*f, this, other),
        Value::Text(s) if s.trim().is_empty() => "empty".into(),
        Value::Text(s) if col.name.to_uppercase().contains("CURRENCY") => {
            let s = s.trim().to_uppercase();
            if s == cur_this {
                "present =this currency".into()
            } else if s == cur_other {
                "present =other currency".into()
            } else {
                "present other currency".into()
            }
        }
        _ => "present".into(),
    }
}

fn cur(store: &Store, t: &MwTxn) -> String {
    store
        .account(t.account)
        .map(|a| a.currency.trim().to_uppercase())
        .unwrap_or_default()
}

/// The report text.
pub fn report(db: &Path, store: &Store, links: &HashMap<i64, LinkState>) -> Result<String, String> {
    crate::moneywiz::with_snapshot(db, |conn| render(conn, store, links))
}

fn render(conn: &Connection, store: &Store, links: &HashMap<i64, LinkState>) -> Result<String, String> {
    let cols = columns(conn)?;
    let list = cols.iter().map(|c| c.name.as_str()).collect::<Vec<_>>();
    let select = if cols.is_empty() {
        None
    } else {
        Some(format!("SELECT {} FROM ZSYNCOBJECT WHERE Z_PK = ?1", list.join(", ")))
    };
    let mut stmt = match &select {
        Some(sql) => Some(conn.prepare(sql).map_err(|e| format!("cannot read the legs: {e}"))?),
        None => None,
    };
    let mut read = |pk: i64| -> Result<Vec<Value>, String> {
        let Some(stmt) = stmt.as_mut() else {
            return Ok(Vec::new());
        };
        stmt.query_row([pk], |r| (0..cols.len()).map(|i| r.get::<_, Value>(i)).collect())
            .map_err(|e| format!("cannot read a transfer leg: {e}"))
    };
    let mut linked = 0usize;
    let mut two: BTreeMap<String, usize> = BTreeMap::new();
    let mut same: BTreeMap<String, usize> = BTreeMap::new();
    // Two-currency patterns by the withdrawal leg's year: has the layout
    // changed over the years?
    let mut by_year: BTreeMap<i32, BTreeMap<String, usize>> = BTreeMap::new();
    let (mut n_two, mut n_same) = (0usize, 0usize);
    for w in store.txns.iter().filter(|t| t.entity == "TransferWithdrawTransaction") {
        let Some(LinkState::To(q)) = links.get(&w.pk) else {
            continue;
        };
        let Some(d) = store.txns.iter().find(|t| t.pk == *q) else {
            continue;
        };
        if d.entity != "TransferDepositTransaction"
            || !matches!(links.get(&d.pk), Some(LinkState::To(back)) if *back == w.pk)
        {
            continue;
        }
        linked += 1;
        let (cw, cd) = (cur(store, w), cur(store, d));
        let (aw, ad) = (w.cents.abs() as f64 / 100.0, d.cents.abs() as f64 / 100.0);
        let (vw, vd) = (read(w.pk)?, read(d.pk)?);
        let leg = |label: &str, v: &[Value], this: f64, other: f64, ct: &str, co: &str| {
            let parts: Vec<String> = cols
                .iter()
                .zip(v)
                .map(|(c, x)| format!("{} {}", c.name, describe(c, x, this, other, ct, co)))
                .collect();
            format!("{label} [{}]", parts.join("; "))
        };
        let pattern = format!(
            "{} | {}",
            leg("withdrawal leg", &vw, aw, ad, &cw, &cd),
            leg("deposit leg", &vd, ad, aw, &cd, &cw)
        );
        if cw != cd {
            n_two += 1;
            let key = format!("{cw}->{cd}: {pattern}");
            *by_year.entry(w.date.year()).or_default().entry(key.clone()).or_default() += 1;
            *two.entry(key).or_default() += 1;
        } else {
            n_same += 1;
            *same.entry(pattern).or_default() += 1;
        }
    }
    let mut out = String::new();
    out.push_str("Transfers in two currencies that MoneyWiz holds (counts and patterns only: no amount, date, payee or account name)\n\n");
    out.push_str(&format!(
        "- Transfer pairs linked both ways: {linked}; in two currencies: {n_two}; in one currency: {n_same}.\n"
    ));
    out.push_str(&format!(
        "- Columns checked ({}): {}.\n",
        list.len(),
        if list.is_empty() { "none".to_string() } else { list.join(", ") }
    ));
    out.push_str("- Each column reads: empty | zero | present, then sign, then what it equals within 0.5 % (this = the leg's own amount, other = the other leg's amount).\n\n");
    out.push_str(&format!("Two currencies: {n_two} pairs, {} patterns\n\n", two.len()));
    for (p, n) in &two {
        out.push_str(&format!("- {n} pair{}, {p}\n", if *n == 1 { "" } else { "s" }));
    }
    out.push_str("\nTwo currencies by year of the withdrawal leg: pairs, patterns\n\n");
    for (year, patterns) in &by_year {
        out.push_str(&format!(
            "- {year}: {} pairs, {} patterns\n",
            patterns.values().sum::<usize>(),
            patterns.len()
        ));
        for (p, n) in patterns {
            out.push_str(&format!("  - {n} pair{}, {p}\n", if *n == 1 { "" } else { "s" }));
        }
    }
    out.push_str(&format!(
        "\nOne currency, for comparison: {n_same} pairs, {} patterns\n\n",
        same.len()
    ));
    for (p, n) in &same {
        out.push_str(&format!("- {n} pair{}, {p}\n", if *n == 1 { "" } else { "s" }));
    }
    Ok(out)
}
