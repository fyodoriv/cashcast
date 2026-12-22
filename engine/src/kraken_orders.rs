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

fn is_kraken(account: &str) -> bool {
    account.to_lowercase().contains("kraken")
}

/// Give the Kraken account's `account_checks` entry the date of the API read,
/// unless the entry has a newer one of its own. One key reads one account: when
/// two accounts are named Kraken, neither gets the date, and each says why.
/// False when nothing changed.
pub fn join(user: &UserHome, policy: &mut Value) -> bool {
    let Some((day, open)) = read(user) else {
        return false;
    };
    // The same list the five-day check counts: left-out accounts are not in it.
    let Ok(accounts) = crate::web_reports::status::evidence_accounts(user, policy) else {
        return false;
    };
    let named: Vec<&String> = accounts.iter().filter(|a| is_kraken(a)).collect();
    let Some(checks) = policy
        .get_mut("account_checks")
        .and_then(Value::as_array_mut)
    else {
        return false;
    };
    let mut changed = false;
    for check in checks {
        if !check["account"]
            .as_str()
            .is_some_and(|a| named.iter().any(|n| *n == a))
        {
            continue;
        }
        if named.len() > 1 {
            check["orders_note"] = json!(
                "two accounts are named Kraken (or more), so the API date is given to none"
            );
            changed = true;
            continue;
        }
        // ISO dates sort as text.
        let newer = check["orders_as_of"]
            .as_str()
            .is_some_and(|d| d.parse::<NaiveDate>().is_ok() && d > day.as_str());
        if !newer && check.get("orders").is_none() {
            check["orders_as_of"] = json!(day);
            check["open_orders"] = json!(open);
            changed = true;
        }
    }
    changed
}

/// What to do when a Kraken account has no recent pending-orders date.
pub fn hint(check: &Value) -> Option<String> {
    if !check["account"].as_str().is_some_and(is_kraken) {
        return None;
    }
    Some(check["orders_note"].as_str().map_or_else(
        || "`bin/cashcast api balances kraken` reads it; the key needs the Query open orders & trades permission".to_string(),
        str::to_string,
    ))
}

/// The words for a count of open orders; nothing for none.
pub fn said(open: u64) -> Option<String> {
    match open {
        0 => None,
        1 => Some("1 open order".into()),
        n => Some(format!("{n} open orders")),
    }
}
