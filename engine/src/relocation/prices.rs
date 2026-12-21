//! Fixed public queries. No scenario, home city selection or income reaches a provider.
use super::{CITIES, COUNTRIES, Price, download, statcan};
use crate::core::{http, paths::UserHome};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const FX: &str = "https://www.bankofcanada.ca/valet/observations/FXUSDCAD/json?recent=1";
const LIVING: &str = "https://livingcost.org/cost/";

#[derive(Serialize, Deserialize)]
pub(super) struct Prices {
    pub official: Vec<Price>,
    pub livingcost: Vec<Price>,
    pub numbeo: Vec<Price>,
}

fn living_url(id: &str, region: &str) -> String {
    let path = match region {
        "CA" | "GB" | "AU" => id.to_string(),
        _ => format!("canada/{}/{id}", region.to_lowercase()),
    };
    format!("{LIVING}{path}")
}

fn living_price(
    id: &str,
    url: String,
    date: &str,
    basket: f64,
    rent: f64,
    fx: &str,
    rate: f64,
) -> Price {
    Price {
        id: id.into(),
        rent: rent * rate,
        basket: basket * rate,
        date: date.into(),
        sources: vec![url, format!("Bank of Canada USD/CAD {rate} on {fx} · {FX}")],
    }
}

impl Default for Prices {
    fn default() -> Self {
        // Livingcost.org, 21 June 2026. One person without rent, central 40 m² one-bedroom (USD).
        let livingcost = CITIES
            .iter()
            .chain(COUNTRIES.iter())
            .zip([
                (984.609, 1468.53),
                (916.468, 1095.67),
                (874.036, 1259.2),
                (941.374, 1642.8),
                (806.24, 1395.64),
                (914.555, 1233.92),
                (820.069, 1175.58),
                (914.957, 1529.65),
                (989.916, 1697.4),
            ])
            .map(|(&(id, _, region), (basket, rent))| {
                living_price(
                    id,
                    living_url(id, region),
                    "2026-06-21",
                    basket,
                    rent,
                    "2026-12-18",
                    1.4426,
                )
            })
            .collect();
        Self {
            official: statcan::snapshot(),
            livingcost,
            numbeo: vec![],
        }
    }
}

fn positive(v: f64) -> Option<f64> {
    (v.is_finite() && v > 0. && v < 1_000_000.).then_some(v)
}

fn living_fields(html: &str) -> Option<(&str, f64, f64)> {
    let date = html.split_once("Updated: <time datetime=\"")?.1.get(..10)?;
    date.parse::<NaiveDate>().ok()?;
    let usd = |marker: &str| {
        let row = html.split_once(marker)?.1.split_once("</tr>")?.0;
        let amount = row.split_once("data-usd=\"")?.1.split_once('"')?.0;
        positive(amount.parse().ok()?)
    };
    Some((
        date,
        usd("without-rent one-person")?,
        usd("1 bedroom apartment in city Center")?,
    ))
}

fn living() -> Result<Vec<Price>, String> {
    let bad = "Livingcost or exchange rate unavailable";
    let v: Value = serde_json::from_slice(&download(FX)?).map_err(|_| bad)?;
    let obs = &v["observations"][0];
    let fx = obs["d"].as_str().ok_or(bad)?;
    fx.parse::<NaiveDate>().map_err(|_| bad)?;
    let rate = obs["FXUSDCAD"]["v"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .filter(|v| (0.5..3.).contains(v))
        .ok_or(bad)?;
    CITIES
        .iter()
        .chain(COUNTRIES.iter())
        .map(|&(id, _, region)| {
            let url = living_url(id, region);
            let body = download(&url)?;
            let (date, basket, rent) =
                living_fields(std::str::from_utf8(&body).map_err(|_| bad)?).ok_or(bad)?;
            Ok(living_price(id, url, date, basket, rent, fx, rate))
        })
        .collect()
}

fn numbeo_price(v: &Value, id: &str, place: &str) -> Option<Price> {
    let name = v["name"].as_str()?.to_lowercase().replace('é', "e");
    let expected = place.to_lowercase().replace('é', "e");
    let matches = if CITIES.iter().any(|city| city.0 == id) {
        name.split_once(',').is_some_and(|(city, rest)| {
            city.trim() == expected
                && rest.rsplit(',').next().unwrap_or_default().trim() == "canada"
        })
    } else {
        name == expected
    };
    if v["currency"] != "CAD" || !matches {
        return None;
    }
    let year = i32::try_from(v["yearLastUpdate"].as_i64()?).ok()?;
    let month = u32::try_from(v["monthLastUpdate"].as_u64()?).ok()?;
    let date = NaiveDate::from_ymd_opt(year, month, 1)?
        .format("%Y-%m")
        .to_string();
    let item = |n: i64| {
        let row = v["prices"].as_array()?.iter().find(|p| p["item_id"] == n)?;
        positive(row["average_price"].as_f64()?)
    };
    // A fixed four-week basket plus monthly broadband. Only ratios enter the budget.
    let basket = 4. * (item(8)? + item(9)? + item(11)? + item(115)?) + item(33)?;
    Some(Price {
        id: id.into(),
        rent: item(26)?,
        basket,
        date,
        sources: vec!["https://www.numbeo.com/api/cost-of-living-api".into()],
    })
}

fn numbeo(key: String) -> Result<Vec<Price>, String> {
    let headers = [("X-Api-Key".into(), key)];
    CITIES
        .iter()
        .chain(COUNTRIES.iter())
        .map(|&(id, place, region)| {
            let query = if matches!(region, "CA" | "GB" | "AU") {
                format!("country_prices?country={region}")
            } else {
                format!(
                    "city_prices?query={}%2C%20{}%2C%20Canada&use_estimated=false",
                    http::quote(id),
                    region
                )
            };
            let url = format!("https://www.numbeo.com/api/{query}&currency=CAD");
            let response =
                http::send("GET", &url, &headers, None, 12).map_err(|_| "Numbeo unavailable")?;
            if response.status != 200 {
                return Err(format!("Numbeo HTTP {}", response.status));
            }
            serde_json::from_slice(&response.body)
                .ok()
                .and_then(|v| numbeo_price(&v, id, place))
                .ok_or_else(|| format!("Numbeo returned incomplete CAD prices for {place}"))
        })
        .collect()
}

impl Prices {
    pub fn sync(&mut self, user: &UserHome) -> Vec<String> {
        let mut notes = vec![];
        let mut update =
            |name: &str, dest: &mut Vec<Price>, result: Result<Vec<Price>, String>| match result {
                Ok(prices) => {
                    notes.push(format!("{name} refreshed for {} places.", prices.len()));
                    *dest = prices;
                }
                Err(e) => notes.push(format!("{name} unchanged. {e}.")),
            };
        update("Statistics Canada", &mut self.official, statcan::refresh());
        update("Livingcost", &mut self.livingcost, living());
        let result = http::secret(user, "NUMBEO_API_KEY")
            .map_err(|_| "Set NUMBEO_API_KEY in the owner's environment to enable sync".to_string())
            .and_then(numbeo);
        update("Numbeo", &mut self.numbeo, result);
        notes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    #[ignore = "Contacts public price feeds. Run explicitly to verify live coverage."]
    fn live_public_feeds() {
        let ca = statcan::refresh().unwrap();
        let world = living().unwrap();
        assert_eq!((ca.len(), world.len()), (6, 9));
        for p in ca.iter().chain(&world) {
            assert!(p.basket > 0. && p.rent > 0.);
            println!("{} {} · CAD {:.2}", p.id, p.date, p.rent);
        }
    }

    #[test]
    fn numbeo_sync_uses_fixed_queries_and_rejects_incomplete_sources() {
        let mut sample = json!({"currency":"CAD","yearLastUpdate":2026,"monthLastUpdate":6,
            "prices":[{"item_id":26,"average_price":1200},{"item_id":8,"average_price":1},
            {"item_id":9,"average_price":2},{"item_id":11,"average_price":3},
            {"item_id":115,"average_price":4},{"item_id":33,"average_price":50}]});
        sample["name"] = json!("Toronto, Canada");
        assert!(numbeo_price(&sample, "calgary", "Calgary").is_none());
        let mut namesake = sample.clone();
        namesake["name"] = json!("Vancouver, WA, United States");
        assert!(numbeo_price(&namesake, "vancouver", "Vancouver").is_none());
        let mut partial = sample.clone();
        partial["prices"][0]["average_price"] = Value::Null;
        assert!(numbeo_price(&partial, "toronto", "Toronto").is_none());
        http::set_transport(Some(Box::new(move |method, url, headers, body| {
            assert_eq!(method, "GET");
            assert!(body.is_none() && url.ends_with("&currency=CAD"));
            assert!(!url.contains("CANARY"));
            assert_eq!(headers, &[("X-Api-Key".to_string(), "CANARY".to_string())]);
            let place = CITIES
                .iter()
                .chain(COUNTRIES.iter())
                .find(|(id, _, r)| {
                    url.contains(&format!("query={id}%2C"))
                        || url.contains(&format!("country={r}&"))
                })
                .unwrap();
            let mut v = sample.clone();
            v["name"] = if CITIES.contains(place) {
                json!(format!("{}, Canada", place.1))
            } else {
                json!(place.1)
            };
            Ok(http::Response {
                status: 200,
                body: v.to_string().into_bytes(),
            })
        })));
        let prices = numbeo("CANARY".into()).unwrap();
        http::set_transport(None);
        assert_eq!(prices.len(), 9);
        assert!(
            prices
                .iter()
                .all(|p| p.basket == 90. && p.rent == 1200. && p.date == "2026-06")
        );
        assert!(!serde_json::to_string(&prices).unwrap().contains("CANARY"));
    }

    #[test]
    fn failed_sync_preserves_the_last_provider_snapshot() {
        let mut prices = Prices::default();
        prices.numbeo = statcan::snapshot();
        let before = serde_json::to_string(&prices).unwrap();
        http::set_transport(Some(Box::new(|_, _, _, _| Err(http::api_error("CANARY")))));
        let user = UserHome::new(
            "synthetic",
            std::env::temp_dir().join("absent-cashcast-test-home"),
        );
        let notes = prices.sync(&user);
        http::set_transport(None);
        assert!(
            notes
                .iter()
                .all(|n| n.contains("unchanged") && !n.contains("CANARY"))
        );
        assert_eq!(serde_json::to_string(&prices).unwrap(), before);
    }
}
