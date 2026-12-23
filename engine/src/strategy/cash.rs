//! The one definition of cash (decision 0020).
//!
//! Cash is every account the owner can spend from within days, in CAD at
//! today's rate: bank accounts (chequing and savings), cash wallets and
//! foreign-currency balances, plus the cash a service API reports. It is
//! not an investment, not crypto and not money held for someone else
//! (`[moneywiz.not_tracked]`). Card debt is shown apart, as debt.
//!
//! Every view and command that says "cash" reads `position`. The Net total
//! builds its cash lines in the same pass (`net_total::items_and_cash`), so
//! its Cash row, the reserve check, the investing gate, the transfer plan
//! and the forecast's opening cash cannot differ on one day.

use super::net_total::items_and_cash;
use super::py;
use super::situation::{Situation, Unported};

/// One account's cash in CAD, with the day its balance was read.
#[derive(Debug, Clone)]
pub struct CashLine {
    pub name: String,
    pub cad: f64,
    /// `YYYY-MM-DD` when known.
    pub as_of: Option<String>,
}

/// All cash lines, their total, and the oldest read date among them.
#[derive(Debug, Clone)]
pub struct CashPosition {
    pub lines: Vec<CashLine>,
    pub total: f64,
    /// The oldest balance date in `lines`: the cash is only as fresh as this.
    pub as_of: Option<String>,
}

/// The cash position, or None when no cash balance is known yet.
pub fn position(sit: &Situation) -> Result<Option<CashPosition>, Unported> {
    let mut lines = Vec::new();
    // What cannot be counted yet (no CAD rate) is listed by the Net total, once.
    items_and_cash(sit, &mut lines)?;
    if lines.is_empty() {
        return Ok(None);
    }
    let total = py::round(lines.iter().map(|l| l.cad).sum::<f64>(), 2);
    // A line with no usable date makes the oldest reading unknown.
    let unknown = lines
        .iter()
        .any(|l| l.as_of.as_deref() == Some(crate::accounts::UNKNOWN_DAY));
    let as_of = lines
        .iter()
        .filter_map(|l| l.as_of.as_deref())
        .filter_map(|d| d.get(..10))
        .filter(|d| d.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .min()
        .map(str::to_string);
    let as_of = if unknown {
        Some(crate::accounts::UNKNOWN_DAY.to_string())
    } else {
        as_of
    };
    Ok(Some(CashPosition {
        lines,
        total,
        as_of,
    }))
}

/// Replace the forecast's opening cash with the one definition, so the
/// forecast starts from the same number as every other view. Does nothing
/// when no cash balance is known (the forecast then reports what it needs).
pub fn apply_opening(
    inputs: &mut crate::forecast::model::Inputs,
    sit: &Situation,
) -> Result<(), Unported> {
    use rust_decimal::Decimal;
    use rust_decimal::prelude::FromPrimitive;
    let floor = inputs.floor();
    let fallback = super::forecast::f(floor);
    if let Some(gate) = super::reserve::invest_gate(sit, Some(fallback))? {
        let gate = Decimal::from_f64(gate).unwrap_or_default();
        // Never below the forecast's own floor.
        inputs.invest_margin = (gate - floor).round_dp(2).max(Decimal::ZERO);
    }
    let Some(position) = position(sit)? else {
        return Ok(());
    };
    inputs.opening_accounts = position
        .lines
        .iter()
        .map(|l| {
            (
                l.name.clone(),
                Decimal::from_f64(l.cad).unwrap_or_default().round_dp(2),
            )
        })
        .collect();
    // The cash holds nothing after the day of its balances: count the first month from the
    // day that covers most of the cash (a small old balance does not set it).
    let balances: Vec<(Decimal, Option<chrono::NaiveDate>)> = position
        .lines
        .iter()
        .map(|l| {
            let day = l
                .as_of
                .as_deref()
                .and_then(|d| d.get(..10))
                .and_then(|d| chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok());
            (Decimal::from_f64(l.cad).unwrap_or_default(), day)
        })
        .collect();
    inputs.count_from_balances(&balances);
    // The same number as the investing gate: `savings::investable_cash`.
    match super::savings::investable_cash(sit)? {
        Some(v) => {
            let apart = Decimal::from_f64(position.total - v).unwrap_or_default();
            inputs.kept_apart = apart.round_dp(2);
        }
        None => {
            let unmatched = super::savings::unmatched_never(sit)?;
            inputs.invest_unknown = Some(super::savings::unmatched_note(&unmatched));
        }
    }
    Ok(())
}
