//! After the save: each planned two-currency transfer (`ToTransfer::fx`) holds
//! the owner's own layout in the raw columns of both legs: each leg's own
//! amount, the other leg's amount, both currencies and the rate. The amounts
//! the store reads (`verify`) say nothing of the currency and rate columns, so
//! this reads them from a snapshot of the database. Runs for `verify-edits`,
//! and so for `edit --copy-only` on its copy. Messages name a column and a
//! transfer number only: never an amount, a payee or an account name.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, types::Value};

use crate::moneywiz::{LinkState, Store};
use crate::moneywiz_edit::{FxLayout, WriterPlan, sent_legs};

/// The columns of one leg this check reads.
const COLUMNS: [&str; 9] = [
    "ZAMOUNT1",
    "ZORIGINALAMOUNT",
    "ZORIGINALRECIPIENTAMOUNT",
    "ZORIGINALSENDERAMOUNT",
    "ZCURRENCYEXCHANGERATE",
    "ZORIGINALEXCHANGERATE",
    "ZORIGINALCURRENCY",
    "ZORIGINALRECIPIENTCURRENCY",
    "ZORIGINALSENDERCURRENCY",
];

type Leg = HashMap<&'static str, Value>;

fn number(leg: &Leg, col: &str) -> Option<f64> {
    match leg.get(col)? {
        Value::Real(v) => Some(*v),
        Value::Integer(v) => Some(*v as f64),
        _ => None,
    }
}

fn text<'a>(leg: &'a Leg, col: &str) -> Option<&'a str> {
    match leg.get(col)? {
        Value::Text(s) => Some(s.trim()),
        _ => None,
    }
}

/// What both legs must hold for `fx`, as the owner's own transfers store it.
/// Returns the columns that are not as planned, per side.
fn compare(wd: &Leg, dep: &Leg, fx: &FxLayout) -> Vec<String> {
    let mut bad = Vec::new();
    let near = |v: Option<f64>, want: f64| v.is_some_and(|v| (v - want).abs() <= 0.005);
    let rate = |v: Option<f64>| v.is_some_and(|v| (v - fx.rate).abs() <= 1e-6 * fx.rate.abs().max(1.0));
    let mut check = |side: &str, col: &str, ok: bool| {
        if !ok {
            bad.push(format!("{side} {col}"));
        }
    };
    check("withdrawal", "ZAMOUNT1", near(number(wd, "ZAMOUNT1"), -fx.from_amount));
    check("withdrawal", "ZORIGINALAMOUNT", near(number(wd, "ZORIGINALAMOUNT"), -fx.from_amount));
    check("withdrawal", "ZORIGINALRECIPIENTAMOUNT", near(number(wd, "ZORIGINALRECIPIENTAMOUNT"), fx.to_amount));
    check("withdrawal", "ZCURRENCYEXCHANGERATE", rate(number(wd, "ZCURRENCYEXCHANGERATE")));
    check("withdrawal", "ZORIGINALEXCHANGERATE", rate(number(wd, "ZORIGINALEXCHANGERATE")));
    check("withdrawal", "ZORIGINALCURRENCY", text(wd, "ZORIGINALCURRENCY") == Some(fx.from_currency.as_str()));
    check("withdrawal", "ZORIGINALRECIPIENTCURRENCY", text(wd, "ZORIGINALRECIPIENTCURRENCY") == Some(fx.to_currency.as_str()));
    check("deposit", "ZAMOUNT1", near(number(dep, "ZAMOUNT1"), fx.to_amount));
    check("deposit", "ZORIGINALAMOUNT", near(number(dep, "ZORIGINALAMOUNT"), fx.to_amount));
    check("deposit", "ZORIGINALSENDERAMOUNT", near(number(dep, "ZORIGINALSENDERAMOUNT"), -fx.from_amount));
    check("deposit", "ZCURRENCYEXCHANGERATE", rate(number(dep, "ZCURRENCYEXCHANGERATE")));
    check("deposit", "ZORIGINALEXCHANGERATE", rate(number(dep, "ZORIGINALEXCHANGERATE")));
    check("deposit", "ZORIGINALCURRENCY", text(dep, "ZORIGINALCURRENCY") == Some(fx.to_currency.as_str()));
    check("deposit", "ZORIGINALSENDERCURRENCY", text(dep, "ZORIGINALSENDERCURRENCY") == Some(fx.from_currency.as_str()));
    bad
}

fn read(conn: &Connection, pk: i64) -> Result<Leg, String> {
    let sql = format!("SELECT {} FROM ZSYNCOBJECT WHERE Z_PK = ?1", COLUMNS.join(", "));
    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| format!("cannot read the two-currency columns: {e}"))?;
    stmt.query_row([pk], |r| {
        COLUMNS
            .iter()
            .enumerate()
            .map(|(i, c)| Ok((*c, r.get::<_, Value>(i)?)))
            .collect()
    })
    .map_err(|e| format!("cannot read a transfer leg: {e}"))
}

/// One line per planned two-currency transfer that is not as planned.
pub fn verify(
    db: &Path,
    store: &Store,
    plan: &WriterPlan,
    links: &HashMap<i64, LinkState>,
) -> Vec<String> {
    if plan.to_transfers.iter().all(|e| e.fx.is_none()) {
        return Vec::new();
    }
    let run = |conn: &Connection| -> Result<Vec<String>, String> {
        let mut bad = Vec::new();
        for (n, e) in plan.to_transfers.iter().enumerate() {
            let Some(fx) = e.fx.as_ref() else { continue };
            let pair = sent_legs(store, e).find_map(|l| match links.get(&l.pk) {
                Some(LinkState::To(q)) => Some((l.pk, *q)),
                _ => None,
            });
            let Some((w, d)) = pair else {
                bad.push(format!("two-currency transfer #{}: the legs are not found", n + 1));
                continue;
            };
            let off = compare(&read(conn, w)?, &read(conn, d)?, fx);
            if !off.is_empty() {
                bad.push(format!(
                    "two-currency transfer #{}: not as planned: {}",
                    n + 1,
                    off.join(", ")
                ));
            }
        }
        Ok(bad)
    };
    match crate::moneywiz::with_snapshot(db, run) {
        Ok(bad) => bad,
        Err(e) => vec![format!("two-currency fields not checked: {e}")],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fx() -> FxLayout {
        FxLayout {
            from_currency: "CAD".into(),
            to_currency: "USD".into(),
            from_amount: 138.0,
            to_amount: 100.0,
            rate: 100.0 / 138.0,
        }
    }

    fn leg(pairs: &[(&'static str, Value)]) -> Leg {
        pairs.iter().cloned().collect()
    }

    fn good() -> (Leg, Leg) {
        let r = Value::Real(100.0 / 138.0);
        (
            leg(&[
                ("ZAMOUNT1", Value::Real(-138.0)),
                ("ZORIGINALAMOUNT", Value::Real(-138.0)),
                ("ZORIGINALRECIPIENTAMOUNT", Value::Real(100.0)),
                ("ZCURRENCYEXCHANGERATE", r.clone()),
                ("ZORIGINALEXCHANGERATE", r.clone()),
                ("ZORIGINALCURRENCY", Value::Text("CAD".into())),
                ("ZORIGINALRECIPIENTCURRENCY", Value::Text("USD".into())),
            ]),
            leg(&[
                ("ZAMOUNT1", Value::Real(100.0)),
                ("ZORIGINALAMOUNT", Value::Real(100.0)),
                ("ZORIGINALSENDERAMOUNT", Value::Real(-138.0)),
                ("ZCURRENCYEXCHANGERATE", r.clone()),
                ("ZORIGINALEXCHANGERATE", r),
                ("ZORIGINALCURRENCY", Value::Text("USD".into())),
                ("ZORIGINALSENDERCURRENCY", Value::Text("CAD".into())),
            ]),
        )
    }

    #[test]
    fn the_owners_layout_passes() {
        let (w, d) = good();
        assert!(compare(&w, &d, &fx()).is_empty());
    }

    #[test]
    fn a_wrong_amount_currency_or_rate_names_its_column() {
        let (mut w, mut d) = good();
        w.insert("ZORIGINALRECIPIENTAMOUNT", Value::Real(0.0));
        d.insert("ZORIGINALSENDERCURRENCY", Value::Text("EUR".into()));
        d.insert("ZORIGINALEXCHANGERATE", Value::Real(1.0));
        let bad = compare(&w, &d, &fx());
        assert_eq!(
            bad,
            [
                "withdrawal ZORIGINALRECIPIENTAMOUNT",
                "deposit ZORIGINALEXCHANGERATE",
                "deposit ZORIGINALSENDERCURRENCY"
            ]
        );
    }

    #[test]
    fn the_legs_are_read_from_the_raw_columns_and_compared() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute(
            &format!(
                "CREATE TABLE ZSYNCOBJECT (Z_PK INTEGER PRIMARY KEY, {})",
                COLUMNS
                    .iter()
                    .map(|c| if c.contains("CURRENCY") && !c.contains("RATE") { format!("{c} VARCHAR") } else { format!("{c} FLOAT") })
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            [],
        )
        .unwrap();
        let rate = 100.0 / 138.0;
        conn.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK, ZAMOUNT1, ZORIGINALAMOUNT, ZORIGINALRECIPIENTAMOUNT, ZCURRENCYEXCHANGERATE, ZORIGINALEXCHANGERATE, ZORIGINALCURRENCY, ZORIGINALRECIPIENTCURRENCY) VALUES (1, -138.0, -138.0, 100.0, ?1, ?1, 'CAD', 'USD')",
            [rate],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ZSYNCOBJECT (Z_PK, ZAMOUNT1, ZORIGINALAMOUNT, ZORIGINALSENDERAMOUNT, ZCURRENCYEXCHANGERATE, ZORIGINALEXCHANGERATE, ZORIGINALCURRENCY, ZORIGINALSENDERCURRENCY) VALUES (2, 100.0, 100.0, -138.0, ?1, ?1, 'USD', 'CAD')",
            [rate],
        )
        .unwrap();
        let (w, d) = (read(&conn, 1).unwrap(), read(&conn, 2).unwrap());
        assert!(compare(&w, &d, &fx()).is_empty());
        conn.execute("UPDATE ZSYNCOBJECT SET ZORIGINALCURRENCY = 'EUR' WHERE Z_PK = 2", []).unwrap();
        let d = read(&conn, 2).unwrap();
        assert_eq!(compare(&w, &d, &fx()), ["deposit ZORIGINALCURRENCY"]);
    }

    #[test]
    fn an_empty_column_is_not_as_planned() {
        let (mut w, d) = good();
        w.insert("ZCURRENCYEXCHANGERATE", Value::Null);
        assert_eq!(compare(&w, &d, &fx()), ["withdrawal ZCURRENCYEXCHANGERATE"]);
    }
}
