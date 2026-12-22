//! The last successful read of Kraken's open orders: its date and how many
//! orders were open. Nothing else about an order is kept. The five-day check
//! uses the date as the Kraken account's pending-orders date.

use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::core::paths::UserHome;

const FILE: &str = "kraken-orders.json";

/// Record a successful read. A failed read must not call this.
pub fn save(user: &UserHome, day: NaiveDate, open: usize) -> Result<(), String> {
    std::fs::create_dir_all(user.data()).map_err(|e| e.to_string())?;
    let text = json!({"orders_as_of": day.to_string(), "open_orders": open}).to_string();
    crate::write_private(&user.data().join(FILE), &text)
}

fn read(user: &UserHome) -> Option<(String, u64)> {
    let text = std::fs::read_to_string(user.data().join(FILE)).ok()?;
    let v: Value = serde_json::from_str(&text).ok()?;
    let day = v["orders_as_of"].as_str()?;
    day.parse::<NaiveDate>().ok()?;
    Some((day.to_string(), v["open_orders"].as_u64()?))
}

/// Give each Kraken entry of `account_checks` the date of the API read, unless
/// the entry has a newer one of its own. False when nothing changed.
pub fn join(user: &UserHome, policy: &mut Value) -> bool {
    let Some((day, open)) = read(user) else {
        return false;
    };
    let Some(checks) = policy
        .get_mut("account_checks")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let mut changed = false;
    for check in checks {
        let kraken = check["account"]
            .as_str()
            .is_some_and(|a| a.to_lowercase().contains("kraken"));
        // ISO dates sort as text.
        let newer = check["orders_as_of"].as_str().is_some_and(|d| {
            d.parse::<NaiveDate>().is_ok() && d > day.as_str()
        });
        if kraken && !newer && check.get("orders").is_none() {
            check["orders_as_of"] = json!(day);
            check["open_orders"] = json!(open);
            changed = true;
        }
    }
    changed
}

/// The words for a count of open orders; nothing for none.
pub fn said(open: u64) -> Option<String> {
    match open {
        0 => None,
        1 => Some("1 open order".into()),
        n => Some(format!("{n} open orders")),
    }
}
