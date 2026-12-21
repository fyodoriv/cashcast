//! Exchange rates for reports that add amounts of several currencies
//! (`moneywiz history`). A row is converted at a rate of its own day, never
//! one rate for all history.
//!
//! Sources, in this order:
//! 1. The Bank of Canada daily average (`FX<code>CAD`, Valet API, cached per
//!    day by `live_facts::fx_daily`): the last rate on or before the row's day,
//!    at most 10 days old.
//! 2. `knowledge/data/fx_monthly.toml`: one sourced rate per month, for a
//!    currency the Bank of Canada does not publish (GEL, CRC) or no longer
//!    publishes (RUB after 2026-04). The row takes its own month's rate.
//! 3. The last older Bank of Canada rate, flagged as old.
//!
//! A currency with none of these has no rate: the caller lists it as not
//! converted. Nothing here ever invents a rate.

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate};

/// A Bank of Canada rate older than this many days does not count as the
/// rate of a day; the monthly file is tried first.
pub const MAX_AGE_DAYS: i64 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Basis {
    /// The row is in the home currency: no conversion.
    Home,
    /// The Bank of Canada daily rate on or just before the row's day.
    BocDaily,
    /// The sourced rate of the row's month in `fx_monthly.toml`.
    Monthly,
    /// The last Bank of Canada rate, more than 10 days before the row.
    BocOld,
}

#[derive(Clone, Copy, Debug)]
pub struct Rate {
    /// Home currency per 1 unit.
    pub value: f64,
    pub basis: Basis,
    /// The day of the Bank of Canada observation, or the first day of the
    /// month for a monthly rate.
    pub as_of: NaiveDate,
}

/// What a monthly entry says about its source.
#[derive(Clone, Debug, Default)]
pub struct MonthlySource {
    pub source: String,
    pub confidence: String,
    pub basis: String,
}

/// The rates one report uses. Built by `load`, or by hand in a test.
#[derive(Clone, Debug, Default)]
pub struct Rates {
    /// Home currency code; CAD when empty.
    pub home: String,
    /// CAD per 1 unit, oldest first, by currency code.
    pub daily: BTreeMap<String, Vec<(NaiveDate, f64)>>,
    /// CAD per 1 unit by (year, month).
    pub monthly: BTreeMap<String, BTreeMap<(i32, u32), f64>>,
    pub monthly_source: BTreeMap<String, MonthlySource>,
    /// Currencies the Bank of Canada did not answer for (offline).
    pub offline: BTreeSet<String>,
}

impl Rates {
    fn home(&self) -> &str {
        if self.home.is_empty() {
            "CAD"
        } else {
            &self.home
        }
    }

    /// CAD per 1 unit of `cur` on `day`, with where it came from.
    fn cad_per(&self, cur: &str, day: NaiveDate) -> Option<Rate> {
        if cur == "CAD" {
            return Some(Rate {
                value: 1.0,
                basis: Basis::Home,
                as_of: day,
            });
        }
        let last = self
            .daily
            .get(cur)
            .and_then(|v| v.iter().take_while(|(d, _)| *d <= day).last().copied());
        if let Some((d, v)) = last.filter(|(d, _)| (day - *d).num_days() <= MAX_AGE_DAYS) {
            return Some(Rate {
                value: v,
                basis: Basis::BocDaily,
                as_of: d,
            });
        }
        let month = self
            .monthly
            .get(cur)
            .and_then(|m| m.get(&(day.year(), day.month())));
        if let Some(v) = month {
            return Some(Rate {
                value: *v,
                basis: Basis::Monthly,
                as_of: NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap_or(day),
            });
        }
        last.map(|(d, v)| Rate {
            value: v,
            basis: Basis::BocOld,
            as_of: d,
        })
    }

    /// Home currency per 1 unit of `cur` on `day`. None: no rate.
    pub fn to_home(&self, cur: &str, day: NaiveDate) -> Option<Rate> {
        let home = self.home();
        if cur == home {
            return Some(Rate {
                value: 1.0,
                basis: Basis::Home,
                as_of: day,
            });
        }
        let from = self.cad_per(cur, day)?;
        if home == "CAD" {
            return Some(from);
        }
        let to = self.cad_per(home, day)?;
        Some(Rate {
            value: from.value / to.value,
            // The weaker of the two sources names the pair.
            basis: from.basis.max(to.basis),
            as_of: from.as_of.min(to.as_of),
        })
    }

    /// `cents` of `cur` in home cents, rounded.
    pub fn convert(&self, cents: i64, cur: &str, day: NaiveDate) -> Option<(i64, Rate)> {
        let r = self.to_home(cur, day)?;
        Some(((cents as f64 * r.value).round() as i64, r))
    }

    /// What a basis means for `cur`, for the report.
    pub fn describe(&self, cur: &str, basis: Basis) -> String {
        match basis {
            Basis::Home => "home currency, no conversion".into(),
            Basis::BocDaily => format!(
                "Bank of Canada daily average FX{cur}CAD, the last rate on or before the row's day"
            ),
            Basis::BocOld => format!(
                "Bank of Canada FX{cur}CAD, last published rate more than {MAX_AGE_DAYS} days before the row (old)"
            ),
            Basis::Monthly => {
                let s = self.monthly_source.get(cur).cloned().unwrap_or_default();
                format!(
                    "knowledge/data/fx_monthly.toml, {} ({}; confidence {})",
                    s.basis, s.source, s.confidence
                )
            }
        }
    }
}

/// The monthly rates from `knowledge/data/fx_monthly.toml` (empty when the
/// file is missing or does not parse).
pub fn load_monthly() -> (
    BTreeMap<String, BTreeMap<(i32, u32), f64>>,
    BTreeMap<String, MonthlySource>,
) {
    let mut rates = BTreeMap::new();
    let mut sources = BTreeMap::new();
    let Ok(table) = crate::knowledge::load("fx_monthly") else {
        return (rates, sources);
    };
    let Some(toml::Value::Array(items)) = table.get("rates") else {
        return (rates, sources);
    };
    for item in items {
        let Some(t) = item.as_table() else { continue };
        let Some(id) = t.get("id").and_then(|v| v.as_str()) else {
            continue;
        };
        let text = |k: &str| {
            t.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string()
        };
        let mut by_month = BTreeMap::new();
        if let Some(m) = t.get("monthly").and_then(|v| v.as_table()) {
            for (k, v) in m {
                let value = v.as_float().or_else(|| v.as_integer().map(|i| i as f64));
                let ym = k
                    .split_once('-')
                    .and_then(|(y, m)| Some((y.parse::<i32>().ok()?, m.parse::<u32>().ok()?)));
                if let (Some(ym), Some(value)) = (ym, value.filter(|v| *v > 0.0)) {
                    by_month.insert(ym, value);
                }
            }
        }
        sources.insert(
            id.to_string(),
            MonthlySource {
                source: text("source"),
                confidence: text("confidence"),
                basis: text("basis"),
            },
        );
        rates.insert(id.to_string(), by_month);
    }
    (rates, sources)
}

/// Loads the rates for `currencies` (codes other than the home currency)
/// between `from` and `today`: one cached request per currency, plus the
/// monthly file. A request that fails (offline) leaves that currency to the
/// monthly file and is named in `offline`.
pub fn load(home: &str, currencies: &BTreeSet<String>, from: NaiveDate, today: NaiveDate) -> Rates {
    let (monthly, monthly_source) = load_monthly();
    let mut r = Rates {
        home: home.to_string(),
        monthly,
        monthly_source,
        ..Default::default()
    };
    // A week before the first day, so the first rows have a rate.
    let start = from - chrono::Duration::days(MAX_AGE_DAYS);
    let mut wanted: BTreeSet<&str> = currencies.iter().map(String::as_str).collect();
    wanted.insert("CAD");
    wanted.insert(home);
    let mut down = false;
    for cur in wanted.into_iter().filter(|c| *c != "CAD") {
        if down {
            r.offline.insert(cur.to_string());
            continue;
        }
        match crate::live_facts::fx_daily(cur, start, today, today) {
            Ok(Some(rows)) => {
                r.daily.insert(cur.to_string(), rows);
            }
            Ok(None) => {}
            Err(_) => {
                down = true;
                r.offline.insert(cur.to_string());
            }
        }
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn rates() -> Rates {
        let mut r = Rates::default();
        r.daily.insert(
            "USD".into(),
            vec![(day("2026-01-02"), 1.40), (day("2026-01-05"), 1.30)],
        );
        r.monthly
            .insert("GEL".into(), [((2026, 1), 0.5)].into_iter().collect());
        r
    }

    #[test]
    fn a_row_takes_the_rate_of_its_own_day() {
        let r = rates();
        let a = r.to_home("USD", day("2026-01-03")).unwrap();
        assert_eq!(
            (a.value, a.basis, a.as_of),
            (1.40, Basis::BocDaily, day("2026-01-02"))
        );
        let b = r.to_home("USD", day("2026-01-06")).unwrap();
        assert_eq!((b.value, b.as_of), (1.30, day("2026-01-05")));
    }

    #[test]
    fn a_currency_without_a_daily_series_takes_its_month() {
        let r = rates();
        let g = r.to_home("GEL", day("2026-01-20")).unwrap();
        assert_eq!((g.value, g.basis), (0.5, Basis::Monthly));
        assert!(r.to_home("GEL", day("2026-02-20")).is_none());
    }

    #[test]
    fn an_old_daily_rate_comes_last_and_is_flagged() {
        let r = rates();
        let old = r.to_home("USD", day("2026-03-01")).unwrap();
        assert_eq!((old.value, old.basis), (1.30, Basis::BocOld));
        // A month entry beats an old daily rate.
        let mut r = rates();
        r.monthly
            .insert("USD".into(), [((2026, 3), 1.25)].into_iter().collect());
        assert_eq!(
            r.to_home("USD", day("2026-03-01")).unwrap().basis,
            Basis::Monthly
        );
    }

    #[test]
    fn no_rate_for_an_unknown_currency_and_cad_is_one() {
        let r = rates();
        assert!(r.to_home("XYZ", day("2026-01-03")).is_none());
        assert_eq!(r.to_home("CAD", day("2026-01-03")).unwrap().value, 1.0);
        assert_eq!(r.convert(1000, "USD", day("2026-01-03")).unwrap().0, 1400);
    }

    #[test]
    fn a_home_currency_other_than_cad_divides_by_its_own_rate() {
        let mut r = rates();
        r.home = "USD".into();
        // 1 GEL = 0.5 CAD = 0.5 / 1.40 USD.
        let g = r.to_home("GEL", day("2026-01-02")).unwrap();
        assert!((g.value - 0.5 / 1.40).abs() < 1e-9);
        assert_eq!(r.to_home("USD", day("2026-01-02")).unwrap().value, 1.0);
    }
}
