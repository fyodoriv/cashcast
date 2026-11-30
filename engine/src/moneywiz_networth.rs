//! Net worth at market prices, twice: from MoneyWiz (its cash and shares)
//! and from the files (each bank's balance and the broker's shares). Both
//! use the same prices, so a gap is a cash or share difference, never a
//! price. Prices come from a `price` lookup (Yahoo with consent
//! `net:market-data`), else from the broker's last trade.

use std::collections::BTreeMap;

use crate::moneywiz::{AccountPlan, Store};
use crate::moneywiz_invest::Row;

/// One tracked account, in CAD.
pub struct Line {
    pub account: String,
    pub moneywiz: f64,
    pub files: f64,
    /// Symbols valued at the broker's last trade price, not the market.
    pub file_priced: Vec<String>,
}

pub struct Report {
    pub lines: Vec<Line>,
    /// Currencies or symbols with no price at all (left out of both sides).
    pub unpriced: Vec<String>,
}

/// Crypto symbols priced as `SYMBOL-CAD`.
const COINS: [&str; 10] = [
    "BTC", "ETH", "ADA", "DASH", "LTC", "TON", "XMR", "ZEC", "SOL", "DOT",
];

/// The Yahoo ticker for a symbol held in an account of `currency`:
/// `[moneywiz.tickers]` first, a coin as SYMBOL-CAD, a CAD listing as
/// SYMBOL.TO, else the symbol. None for a name with spaces (a fund).
pub fn ticker(symbol: &str, currency: &str, tickers: &BTreeMap<String, String>) -> Option<String> {
    // A holding marked "(no quote)" is priced from its symbol's listing.
    let up = symbol.to_uppercase();
    if let Some(base) = up.strip_suffix(" (NO QUOTE)") {
        return ticker(&symbol[..base.len()], currency, tickers);
    }
    if let Some(t) = tickers.get(symbol) {
        return Some(t.clone()).filter(|t| !t.is_empty());
    }
    // A holding an earlier rename named after a Canadian listing.
    if let Some(t) = symbol.strip_suffix(".TO").and_then(|b| tickers.get(b)) {
        return Some(t.clone()).filter(|t| !t.is_empty());
    }
    if symbol.contains(' ') || symbol.is_empty() {
        return None;
    }
    // Already a listing: a holding renamed so MoneyWiz quotes it right.
    if symbol.contains('.') || symbol.contains('=') || symbol.ends_with("-CAD") {
        return Some(symbol.to_string());
    }
    if COINS.contains(&symbol) {
        return Some(format!("{symbol}-CAD"));
    }
    Some(if currency == "CAD" {
        format!("{symbol}.TO")
    } else {
        symbol.to_string()
    })
}

/// Wealthsimple holds US shares in CAD accounts, and a US symbol can also
/// name a Canadian CDR (AAPL.TO: about a seventh of the US price).
/// `held` is (symbol, account currency, the broker's last trade price in
/// that currency). The tickers, plus SYMBOL = SYMBOL for each holding
/// whose US listing is nearer its last trade than SYMBOL.TO. The owner's
/// own tickers stay as they are.
pub fn us_listings(
    held: &[(String, String, Option<f64>)],
    tickers: &BTreeMap<String, String>,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> BTreeMap<String, String> {
    let mut out = tickers.clone();
    for (symbol, currency, last) in held {
        let base = symbol.strip_suffix(".TO").unwrap_or(symbol);
        let Some(last) = last.filter(|p| *p > 0.0) else {
            continue;
        };
        let tsx = format!("{base}.TO");
        if base.is_empty()
            || out.contains_key(base)
            || ticker(base, currency, tickers).as_deref() != Some(tsx.as_str())
        {
            continue;
        }
        let on_tsx = market_price(&tsx, currency, tickers, price);
        let us_only = BTreeMap::from([(base.to_string(), base.to_string())]);
        let on_us = market_price(base, currency, &us_only, price);
        let off = |p: f64| (p / last).ln().abs();
        if let Some(us) = on_us
            && on_tsx.is_none_or(|t| off(us) < off(t))
        {
            out.insert(base.to_string(), base.to_string());
        }
    }
    out
}

/// MoneyWiz quotes a holding by its bare symbol and ignores the alias
/// (BTC read as a US fund, GOLD as a US company; owner 2026-11-30). The
/// name a holding needs so MoneyWiz's own quote is right: the listing
/// (`XIC.TO`, `BTC-CAD`), or, for a price read on the site, a name it
/// cannot quote (`GOLD (no quote)`). None when the name is fine, or when
/// the listing would not map back to the broker's symbol (`norm`).
pub fn quote_symbol(
    symbol: &str,
    currency: &str,
    tickers: &BTreeMap<String, String>,
    prices: &BTreeMap<String, String>,
) -> Option<String> {
    use crate::moneywiz_invest::norm;
    let spaced = |s: &str| s.chars().any(char::is_whitespace);
    if spaced(symbol) {
        // A fund name MoneyWiz never quotes: give back a mark an earlier
        // rename put on it (it missed non-breaking spaces).
        let up = symbol.to_uppercase();
        return [".TO", " (NO QUOTE)"]
            .iter()
            .find_map(|end| up.strip_suffix(end).map(|b| &symbol[..b.len()]))
            .filter(|base| spaced(base))
            .map(str::to_string);
    }
    if symbol.is_empty() {
        return None;
    }
    let no_quote = || Some(format!("{symbol} {NO_QUOTE}"));
    if set_price(symbol, prices).is_some() {
        return no_quote();
    }
    let t = ticker(symbol, currency, tickers)?;
    if t == symbol {
        None
    } else if norm(&t) == norm(symbol) {
        Some(t)
    } else {
        no_quote()
    }
}

/// The mark on a holding whose price cashcast sets from the broker's site.
pub const NO_QUOTE: &str = "(no quote)";

/// A listing with no live quote (`SPY.TO` does not exist): a name MoneyWiz
/// cannot quote, so it keeps the price cashcast sets. None for anything else.
pub fn no_quote_name(symbol: &str) -> Option<String> {
    if symbol.chars().any(char::is_whitespace) {
        return None;
    }
    [".TO", "-CAD"]
        .iter()
        .find_map(|end| symbol.strip_suffix(end))
        .filter(|base| !base.is_empty())
        .map(|base| format!("{base} {NO_QUOTE}"))
}

/// A price per unit read on the broker's site, in the account's currency:
/// `[moneywiz.prices]` "SYMBOL" = "PRICE@YYYY-MM-DD", for a holding with no
/// right quote (such as Wealthsimple's GOLD, owner 2026-11-29). None when
/// unset or not a price above zero.
pub fn set_price(symbol: &str, prices: &BTreeMap<String, String>) -> Option<f64> {
    // Names compare by words: older holdings use non-breaking spaces.
    let want = crate::moneywiz_invest::norm(symbol);
    let v = prices
        .iter()
        .find(|(k, _)| crate::moneywiz_invest::norm(k) == want)?
        .1;
    let (p, _) = v.split_once('@').unwrap_or((v, ""));
    p.trim().parse::<f64>().ok().filter(|p| *p > 0.0)
}

/// The price per unit `edit --fixes` gives a holding: a set price first,
/// else the market (no quote asked for a set price).
pub fn holding_price(
    symbol: &str,
    currency: &str,
    tickers: &BTreeMap<String, String>,
    prices: &BTreeMap<String, String>,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> Option<f64> {
    set_price(symbol, prices).or_else(|| market_price(symbol, currency, tickers, price))
}

/// `price(ticker)` gives (price, currency). Tracked accounts: those a sync,
/// an investment mapping or a balance read on a site follows.
pub fn report(
    store: &Store,
    plans: &[AccountPlan],
    rows: &[Row],
    tracked: &[String],
    tickers: &BTreeMap<String, String>,
    prices: &BTreeMap<String, String>,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> Report {
    let mut unpriced = Vec::new();
    let mut fx: BTreeMap<String, Option<f64>> = BTreeMap::new();
    let mut lines = Vec::new();
    let held: Vec<_> = rows
        .iter()
        .filter_map(|r| {
            let a = store.accounts.iter().find(|a| a.name == r.account)?;
            Some((
                r.symbol.clone(),
                a.currency.clone(),
                r.last_price.map(|(_, p)| p),
            ))
        })
        .collect();
    let tickers = &us_listings(&held, tickers, price);
    for name in tracked {
        let Some(a) = store.accounts.iter().find(|a| &a.name == name) else {
            continue;
        };
        let Some(to_cad) = rate(&mut fx, &a.currency, price) else {
            unpriced.push(a.currency.clone());
            continue;
        };
        let mw_cash = store.balance(a.pk) as f64 / 100.0;
        let bank_cash = plans
            .iter()
            .find(|p| p.mw == a.pk)
            .and_then(|p| p.bank_balance.as_ref())
            // A balance as of a day: MoneyWiz rows after it are not in any
            // file yet, so both sides carry them.
            .map_or(mw_cash, |b| {
                let later = b
                    .as_of
                    .map_or(0, |d| store.balance(a.pk) - store.balance_on(a.pk, d));
                (b.cents + later) as f64 / 100.0
            });
        let mut line = Line {
            account: a.name.clone(),
            moneywiz: mw_cash * to_cad,
            files: bank_cash * to_cad,
            file_priced: Vec::new(),
        };
        for r in rows.iter().filter(|r| r.account == a.name) {
            let mut market = set_price(&r.symbol, prices).map(|p| p * to_cad);
            if market.is_none()
                && let Some(t) = ticker(&r.symbol, &a.currency, tickers)
                && let Some((p, cur)) = price(&t)
                && let Some(x) = rate(&mut fx, &cur, price)
            {
                market = Some(p * x);
            }
            let each = match market {
                Some(p) => p,
                // The broker's last trade, in the account's currency.
                None => match r.last_price {
                    Some((_, p)) => {
                        line.file_priced.push(r.symbol.clone());
                        p * to_cad
                    }
                    None => {
                        unpriced.push(r.symbol.clone());
                        continue;
                    }
                },
            };
            line.moneywiz += r.moneywiz_shares * each;
            line.files += r.broker_shares * each;
        }
        lines.push(line);
    }
    unpriced.sort();
    unpriced.dedup();
    Report { lines, unpriced }
}

/// The market price of one share of `symbol` in `currency` (the holding's
/// account currency), or None with no ticker or no quote.
pub fn market_price(
    symbol: &str,
    currency: &str,
    tickers: &BTreeMap<String, String>,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> Option<f64> {
    let t = ticker(symbol, currency, tickers)?;
    let (p, cur) = price(&t)?;
    let mut fx = BTreeMap::new();
    let to_cad = rate(&mut fx, &cur, price)?;
    let from_cad = rate(&mut fx, currency, price)?;
    Some(p * to_cad / from_cad).filter(|p| *p > 0.0)
}

/// CAD for one unit of `cur`, cached per run.
fn rate(
    fx: &mut BTreeMap<String, Option<f64>>,
    cur: &str,
    price: &mut dyn FnMut(&str) -> Option<(f64, String)>,
) -> Option<f64> {
    let cur = cur.to_uppercase();
    if cur == "CAD" || cur.is_empty() {
        return Some(1.0);
    }
    *fx.entry(cur.clone())
        .or_insert_with(|| price(&format!("{cur}CAD=X")).map(|(p, _)| p))
}

pub fn render(r: &Report) -> String {
    let mw: f64 = r.lines.iter().map(|l| l.moneywiz).sum();
    let files: f64 = r.lines.iter().map(|l| l.files).sum();
    let mut out = format!(
        "\n## Net worth at market prices\n\nEach tracked account valued twice at the same prices: MoneyWiz's cash and shares, and the files' balances and shares.\n\n| | CAD |\n|---|---:|\n| MoneyWiz | {} |\n| Files | {} |\n| Gap | {} |\n\n| Account | MoneyWiz | Files | Gap | Priced at the last trade |\n|---|---:|---:|---:|---|\n",
        money(mw),
        money(files),
        money(mw - files)
    );
    for l in &r.lines {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} |\n",
            l.account,
            money(l.moneywiz),
            money(l.files),
            money(l.moneywiz - l.files),
            l.file_priced.join(", ")
        ));
    }
    if !r.unpriced.is_empty() {
        out.push_str(&format!(
            "\nNo price, left out: {}.\n",
            r.unpriced.join(", ")
        ));
    }
    out
}

fn money(x: f64) -> String {
    crate::money::fmt_cents((x * 100.0).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticker_picks_override_coin_listing_or_none() {
        let mut t = BTreeMap::new();
        t.insert("ABC".to_string(), "ABC.NE".to_string());
        t.insert("SKIP".to_string(), String::new());
        assert_eq!(ticker("ABC", "CAD", &t).as_deref(), Some("ABC.NE"));
        assert_eq!(ticker("SKIP", "CAD", &t), None);
        assert_eq!(ticker("BTC", "USD", &t).as_deref(), Some("BTC-CAD"));
        assert_eq!(ticker("XEQT", "CAD", &t).as_deref(), Some("XEQT.TO"));
        assert_eq!(ticker("VTI", "USD", &t).as_deref(), Some("VTI"));
        assert_eq!(ticker("Some Fund", "CAD", &t), None);
    }

    /// Quotes: CANUS is a US share (USD 300) with a Canadian CDR (CANUS.TO,
    /// CAD 50); CANX is a Canadian ETF (CANX.TO, CAD 40) that also names an
    /// unrelated US listing (USD 5).
    fn us_and_cdr_quotes(t: &str) -> Option<(f64, String)> {
        match t {
            "CANUS" => Some((300.0, "USD".into())),
            "CANUS.TO" => Some((50.0, "CAD".into())),
            "CANX" => Some((5.0, "USD".into())),
            "CANX.TO" => Some((40.0, "CAD".into())),
            "USDCAD=X" => Some((1.4, "CAD".into())),
            _ => None,
        }
    }

    #[test]
    fn a_us_share_in_a_cad_account_keeps_its_us_listing() {
        let held = vec![
            ("CANUS".to_string(), "CAD".to_string(), Some(410.0)),
            ("CANX".to_string(), "CAD".to_string(), Some(39.0)),
            ("CANUS.TO".to_string(), "CAD".to_string(), Some(420.0)),
        ];
        let t = us_listings(&held, &BTreeMap::new(), &mut us_and_cdr_quotes);
        assert_eq!(ticker("CANUS", "CAD", &t).as_deref(), Some("CANUS"));
        assert_eq!(ticker("CANX", "CAD", &t).as_deref(), Some("CANX.TO"));
        // A holding an earlier rename named after the CDR goes back.
        let p = BTreeMap::new();
        assert_eq!(
            quote_symbol("CANUS.TO", "CAD", &t, &p).as_deref(),
            Some("CANUS")
        );
        assert_eq!(quote_symbol("CANUS", "CAD", &t, &p), None);
        assert_eq!(
            quote_symbol("CANX", "CAD", &t, &p).as_deref(),
            Some("CANX.TO")
        );
        // An owner's own ticker always wins.
        let mut own = BTreeMap::new();
        own.insert("CANUS".to_string(), "CANUS.TO".to_string());
        let t = us_listings(&held, &own, &mut us_and_cdr_quotes);
        assert_eq!(ticker("CANUS", "CAD", &t).as_deref(), Some("CANUS.TO"));
    }

    #[test]
    fn rate_is_one_for_cad_and_cached_otherwise() {
        let mut fx = BTreeMap::new();
        let mut calls = 0;
        let mut price = |t: &str| {
            calls += 1;
            assert_eq!(t, "USDCAD=X");
            Some((1.25, "CAD".to_string()))
        };
        assert_eq!(rate(&mut fx, "CAD", &mut price), Some(1.0));
        assert_eq!(rate(&mut fx, "usd", &mut price), Some(1.25));
        assert_eq!(rate(&mut fx, "USD", &mut price), Some(1.25));
        drop(price);
        assert_eq!(calls, 1);
    }

    #[test]
    fn set_price_reads_a_price_read_on_the_site() {
        let mut p = BTreeMap::new();
        p.insert("CANARYAU".to_string(), "5207.25@2026-11-29".to_string());
        p.insert("BAD".to_string(), "abc@2026-11-29".to_string());
        p.insert("NEG".to_string(), "-1@2026-11-29".to_string());
        assert_eq!(set_price("CANARYAU", &p), Some(5207.25));
        assert_eq!(set_price("canaryau", &p), Some(5207.25));
        assert_eq!(set_price("BAD", &p), None);
        assert_eq!(set_price("NEG", &p), None);
        assert_eq!(set_price("XEQT", &p), None);
    }

    #[test]
    fn quote_symbol_names_the_listing_moneywiz_must_quote() {
        let mut t = BTreeMap::new();
        t.insert("CANTON".to_string(), "CANTON11419-USD".to_string());
        let mut p = BTreeMap::new();
        p.insert("CANGOLD".to_string(), "5207@2026-11-29".to_string());
        // MoneyWiz quotes the bare symbol: a CAD listing, a coin.
        assert_eq!(
            quote_symbol("CANX", "CAD", &t, &p).as_deref(),
            Some("CANX.TO")
        );
        assert_eq!(
            quote_symbol("BTC", "CAD", &t, &p).as_deref(),
            Some("BTC-CAD")
        );
        // Already a listing, a US listing, a fund name: no change.
        assert_eq!(quote_symbol("CANX.TO", "CAD", &t, &p), None);
        assert_eq!(quote_symbol("CANUS", "USD", &t, &p), None);
        assert_eq!(quote_symbol("Canary Fund A", "CAD", &t, &p), None);
        // A listing that does not map back to the broker's symbol: a name
        // MoneyWiz cannot quote; cashcast still prices it from the listing.
        assert_eq!(
            quote_symbol("CANTON", "CAD", &t, &p).as_deref(),
            Some("CANTON (no quote)")
        );
        assert_eq!(
            ticker("CANTON (NO QUOTE)", "CAD", &t).as_deref(),
            Some("CANTON11419-USD")
        );
        // A fund name with non-breaking spaces is a name, not a symbol.
        assert_eq!(quote_symbol("CANARY\u{a0}FUND", "CAD", &t, &p), None);
        // A price read on the site: a name MoneyWiz cannot quote.
        assert_eq!(
            quote_symbol("CANGOLD", "CAD", &t, &p).as_deref(),
            Some("CANGOLD (no quote)")
        );
        assert_eq!(quote_symbol("CANGOLD (no quote)", "CAD", &t, &p), None);
        assert_eq!(set_price("CANGOLD (no quote)", &p), Some(5207.0));
        // The broker's symbol and the renamed holding are one fund.
        use crate::moneywiz_invest::norm;
        assert_eq!(norm("CANX.TO"), norm("canx"));
        assert_eq!(norm("BTC-CAD"), norm("BTC"));
        assert_eq!(norm("CANGOLD (no quote)"), norm("CANGOLD"));
        assert_ne!(norm("CANTON11419-USD"), norm("CANTON"));
    }

    #[test]
    fn quote_symbol_gives_a_fund_name_its_name_back() {
        // An earlier rename missed non-breaking spaces and marked fund names.
        let (t, p) = (BTreeMap::new(), BTreeMap::new());
        assert_eq!(
            quote_symbol("CANARY\u{a0}FUND.TO", "CAD", &t, &p).as_deref(),
            Some("CANARY\u{a0}FUND")
        );
        assert_eq!(
            quote_symbol("CANARY\u{a0}FUND (no quote)", "CAD", &t, &p).as_deref(),
            Some("CANARY\u{a0}FUND")
        );
        // The store reads names upper case.
        assert_eq!(
            quote_symbol("CANARY\u{a0}FUND (NO QUOTE)", "CAD", &t, &p).as_deref(),
            Some("CANARY\u{a0}FUND")
        );
        // A symbol's own mark stays.
        assert_eq!(quote_symbol("CANGOLD (no quote)", "CAD", &t, &p), None);
        assert_eq!(quote_symbol("CANGOLD (NO QUOTE)", "CAD", &t, &p), None);
    }

    #[test]
    fn a_listing_with_no_live_quote_gets_a_name_moneywiz_cannot_quote() {
        assert_eq!(
            no_quote_name("CANUS.TO").as_deref(),
            Some("CANUS (no quote)")
        );
        assert_eq!(
            no_quote_name("CANCOIN-CAD").as_deref(),
            Some("CANCOIN (no quote)")
        );
        assert_eq!(no_quote_name("CANGOLD (no quote)"), None);
        assert_eq!(no_quote_name("CANX"), None);
        assert_eq!(no_quote_name("Canary Fund.TO"), None);
    }

    #[test]
    fn ticker_keeps_a_symbol_that_is_already_a_listing() {
        let t = BTreeMap::new();
        assert_eq!(ticker("CANX.TO", "CAD", &t).as_deref(), Some("CANX.TO"));
        assert_eq!(ticker("BTC-CAD", "CAD", &t).as_deref(), Some("BTC-CAD"));
        assert_eq!(
            ticker("CANGOLD (no quote)", "CAD", &t).as_deref(),
            Some("CANGOLD.TO")
        );
    }

    #[test]
    fn set_price_matches_a_name_with_non_breaking_spaces() {
        // Older MoneyWiz holdings spell a fund name with U+00A0 between words.
        let mut p = BTreeMap::new();
        p.insert("CANARY FUND  A".to_string(), "12.5@2026-11-29".to_string());
        assert_eq!(set_price("CANARY\u{a0}FUND\u{a0}A", &p), Some(12.5));
        assert_eq!(set_price(" canary fund a ", &p), Some(12.5));
    }

    #[test]
    fn report_values_a_set_price_before_any_quote() {
        let mut p = BTreeMap::new();
        p.insert("CANARYAU".to_string(), "5000@2026-11-29".to_string());
        let mut asked = Vec::new();
        let mut price = |t: &str| {
            asked.push(t.to_string());
            Some((57.0, "CAD".to_string()))
        };
        let each = holding_price("CANARYAU", "CAD", &BTreeMap::new(), &p, &mut price);
        assert_eq!(each, Some(5000.0));
        drop(price);
        assert!(asked.is_empty(), "a set price asks for no quote: {asked:?}");
    }

    #[test]
    fn render_sums_both_sides_and_the_gap() {
        let r = Report {
            lines: vec![Line {
                account: "Test account".into(),
                moneywiz: 100.0,
                files: 99.5,
                file_priced: vec!["FUND".into()],
            }],
            unpriced: vec!["ZZZ".into()],
        };
        let out = render(&r);
        assert!(out.contains("| Gap | "), "{out}");
        assert!(out.contains("FUND"), "{out}");
        assert!(out.contains("No price, left out: ZZZ."), "{out}");
    }
}
