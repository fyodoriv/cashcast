use super::{clean, delta, document::Snapshot, dollars};
use crate::{
    config::MoneyWiz,
    ledger::Holdings,
    moneywiz_invest::{norm, spec_takes},
    moneywiz_networth as quotes,
};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Position {
    pub account: String,
    pub bucket: String,
    pub symbol: String,
    pub units: f64,
    pub value: Option<f64>,
    pub cost: Option<f64>,
    pub source: String,
    pub excluded: bool,
    pub shared: bool,
}
impl Position {
    pub fn change(&self) -> Option<f64> {
        Some(self.value? - self.cost?)
    }
    pub fn key(&self) -> String {
        format!("{} / {}", self.account, self.symbol)
    }
}

// Trade account identifiers live only in the ledger. Resolve them to private profile labels
// before aggregating. Transfers and opening positions can make the trade sum incomplete.
pub(super) fn positions(
    h: &Holdings,
    m: &MoneyWiz,
    excluded: &BTreeSet<String>,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> Vec<Position> {
    let mut lots: BTreeMap<_, BTreeMap<String, f64>> = BTreeMap::new();
    let mut last = BTreeMap::new();
    let (adjustments, _) =
        crate::moneywiz_invest::holding_adjustments(&h.trades, &m.investments, &m.holdings);
    for t in h.trades.iter().chain(&adjustments) {
        let names: Vec<_> = m
            .investments
            .iter()
            .filter(|(_, v)| spec_takes(v, &t.format, t.bucket, &t.account))
            .map(|(n, _)| n.clone())
            .collect();
        let account = if names.len() == 1 {
            names[0].clone()
        } else {
            format!("Unassigned {}", t.bucket)
        };
        let key = (t.bucket, norm(&t.symbol));
        *lots.entry(key).or_default().entry(account).or_default() += t.shares;
        if let Some(cad) = t.cad
            && t.shares != 0.0
            && cad != 0.0
        {
            last.insert(norm(&t.symbol), (t.date, (cad / t.shares).abs()));
        }
    }
    let held: Vec<_> = h
        .assets
        .iter()
        .filter(|a| quotes::set_price(&a.symbol, &m.prices).is_none())
        .map(|a| {
            (
                norm(&a.symbol),
                "CAD".into(),
                last.get(&norm(&a.symbol)).map(|p| p.1),
            )
        })
        .collect();
    let tickers = quotes::us_listings(&held, &m.tickers, price);
    let mut out = Vec::new();
    for a in &h.assets {
        if a.quantity.abs() < 1e-10 {
            continue;
        }
        let sym = norm(&a.symbol);
        let bucket = &a.account_bucket;
        let mut accounts = lots
            .remove(&(bucket.as_str(), sym.clone()))
            .unwrap_or_default();
        accounts.retain(|_, q| q.abs() > 1e-9);
        // A historical fee in another wallet can leave a negative residual.
        // Only accept an explicit account count matching both the adjusted
        // units and the entire ledger holding. Keep the discrepancy visible.
        let verified = accounts.iter().find_map(|(name, q)| {
            let (entry, date) = m.holdings.get(name)?.split_once('@')?;
            let (asset, units) = entry.split_once(':')?;
            (norm(asset) == sym
                && (units.parse::<f64>().ok()? - a.quantity).abs() < 1e-8
                && (*q - a.quantity).abs() < 1e-8
                && accounts.values().filter(|v| **v > 0.0).count() == 1)
                .then(|| date.to_string())
        });
        let residual = verified.is_some() && accounts.values().any(|q| *q < 0.0);
        if residual {
            accounts.retain(|_, q| *q > 0.0);
        }
        let gap = a.quantity - accounts.values().sum::<f64>();
        if accounts.is_empty() || accounts.values().any(|q| *q < 0.0) || gap.abs() > 1e-6 {
            accounts = BTreeMap::from([(format!("Unassigned {bucket}"), a.quantity)]);
        }
        let shared = accounts.keys().any(|n| excluded.contains(n));
        let (unit, source) = if let Some(p) = quotes::set_price(&sym, &m.prices) {
            let date = m
                .prices
                .iter()
                .find(|(k, _)| norm(k) == sym)
                .and_then(|(_, s)| s.split_once('@'))
                .map_or("undated", |x| x.1);
            (Some(p), format!("Profile {date}"))
        } else if let Some(p) = quotes::market_price(&sym, "CAD", &tickers, price) {
            (Some(p), "Market estimate".to_string())
        } else {
            (None, "No quote".to_string())
        };
        let source = if residual {
            format!(
                "{source} · count {} · reconcile other wallet fee",
                verified.unwrap_or_default()
            )
        } else {
            source
        };
        for (account, units) in accounts {
            let omit = excluded.contains(&account) || account.starts_with("Unassigned ");
            let cost =
                (!a.cost_unknown && !shared && !omit).then_some(a.acb_cad * units / a.quantity);
            out.push(Position {
                account,
                bucket: bucket.clone(),
                symbol: a.symbol.clone(),
                units,
                value: unit.map(|p| p * units),
                cost,
                source: source.clone(),
                excluded: omit,
                shared,
            });
        }
    }
    out.sort_by(|a, b| (&a.account, &a.symbol).cmp(&(&b.account, &b.symbol)));
    out
}

// An excluded owner may already have sold out. Use the filtered cost even
// when only one owner still holds the investment.
pub(super) fn personal_costs(rows: &mut [Position], personal: &Holdings) {
    let mut totals = BTreeMap::new();
    for p in rows.iter().filter(|p| !p.excluded) {
        *totals
            .entry((p.bucket.clone(), norm(&p.symbol)))
            .or_insert(0.0) += p.units;
    }
    for p in rows.iter_mut().filter(|p| !p.excluded) {
        let key = (p.bucket.clone(), norm(&p.symbol));
        p.cost = personal
            .assets
            .iter()
            .find(|a| {
                a.account_bucket == p.bucket
                    && norm(&a.symbol) == key.1
                    && !a.cost_unknown
                    && a.quantity > 0.0
                    && (a.quantity - totals[&key]).abs() < 1e-6
            })
            .map(|a| a.acb_cad * p.units / a.quantity);
    }
}

pub(super) fn render(rows: &[Position], s: &mut Snapshot, old: Option<&Snapshot>) -> String {
    let mut groups: BTreeMap<&str, Vec<&Position>> = BTreeMap::new();
    for r in rows {
        groups.entry(&r.account).or_default().push(r);
        if !r.excluded {
            s.units.insert(r.key(), r.units);
        }
    }
    let mut accounts = String::from(
        "\n## Accounts\n\n|Account|Positions|Value|Change since review|Unrealized|\n|---|---:|---:|---:|---:|\n",
    );
    let mut detail = String::new();
    let mut subtotal = 0.0;
    let mut count = 0;
    let mut missing = 0;
    for (name, ps) in groups {
        let excluded = ps[0].excluded;
        let value: Option<f64> = ps.iter().map(|p| p.value).sum();
        let pnl: Option<f64> = ps.iter().map(|p| p.change()).sum();
        let diff = old.and_then(|o| Some(value? - o.values.get(name).copied().flatten()?));
        if !excluded {
            s.values.insert(name.to_string(), value);
            for p in &ps {
                if let Some(v) = p.value {
                    subtotal += v;
                    count += 1;
                } else {
                    missing += 1;
                }
            }
        }
        let title = if excluded {
            format!("{} · excluded", clean(name))
        } else {
            clean(name)
        };
        accounts += &format!(
            "|{title}|{}|{}|{}|{}|\n",
            ps.len(),
            dollars(value),
            delta(diff),
            delta(pnl)
        );
        detail += &format!(
            "\n### {title}\n\n|Investment|Units|Unit change|Cost CAD|Value CAD|Unrealized|Price source|\n|---|---:|---:|---:|---:|---:|---|\n"
        );
        for p in ps {
            let change = old
                .filter(|o| !excluded && o.units.contains_key(&p.key()))
                .map(|o| format!("{:+.6}", p.units - o.units[&p.key()]))
                .unwrap_or_else(|| "—".into());
            let basis = if p.shared && p.cost.is_some() {
                format!("{} · verify owner", dollars(p.cost))
            } else if p.shared {
                "Check owner".into()
            } else {
                dollars(p.cost)
            };
            detail += &format!(
                "|{}|{:.8}|{change}|{basis}|{}|{}|{}|\n",
                clean(&p.symbol),
                p.units,
                dollars(p.value),
                delta(p.change()),
                clean(&p.source)
            );
        }
    }
    let mut result = format!(
        "\n## Portfolio coverage\n\nThe model estimates your securities and crypto at {} across {count} priced {}. {} This total excludes cash, excluded accounts and holdings without an assigned account.\n",
        dollars((count > 0).then_some(subtotal)),
        if count == 1 { "holding" } else { "holdings" },
        match missing {
            0 if count == 0 => "No verified positions to value.".into(),
            0 => "All included holdings have a price.".into(),
            1 => "One position has no price.".into(),
            _ => format!("{missing} positions have no price."),
        }
    );
    result += &accounts;
    result += "\nPurchases, sales and transfers also affect the change in value since your last review. The unrealized gain or loss compares the current value with the recorded cost in Canadian dollars. A dash means the figure is unavailable. Confirm ownership before using a shared cost for tax purposes.\n";
    if let Some(o) = old {
        for k in o.units.keys().filter(|k| !s.units.contains_key(*k)) {
            result += &format!(
                "\nYour previous review included {}. It is missing from the latest records. Check the provider’s activity history before treating this as a sale.\n",
                clean(k)
            );
        }
    }
    result + &detail
}
