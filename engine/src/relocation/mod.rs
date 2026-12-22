//! Local scenario inputs and price caches belong to one UserHome. Only sync uses the network.
mod prices;
mod statcan;
pub(crate) mod tax;

use crate::core::{
    http,
    paths::UserHome,
    pyjson::{self, Json},
};
use crate::strategy::{py, situation::Situation};
use chrono::NaiveDate;
use prices::Prices;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

type Place = (&'static str, &'static str, &'static str);
const CITIES: [Place; 6] = [
    ("toronto", "Toronto", "ON"),
    ("montreal", "Montréal", "QC"),
    ("ottawa", "Ottawa", "ON"),
    ("vancouver", "Vancouver", "BC"),
    ("victoria", "Victoria", "BC"),
    ("calgary", "Calgary", "AB"),
];
const COUNTRIES: [Place; 3] = [
    ("canada", "Canada", "CA"),
    ("united-kingdom", "United Kingdom", "GB"),
    ("australia", "Australia", "AU"),
];

#[derive(Serialize, Deserialize)]
struct Price {
    id: String,
    rent: f64,
    basket: f64,
    date: String,
    sources: Vec<String>,
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    http::send("GET", url, &[], None, 15)
        .ok()
        .filter(|r| r.status == 200)
        .map(|r| r.body)
        .ok_or_else(|| "Public price request failed".into())
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(deny_unknown_fields)]
struct CityEstimate {
    rent: Option<f64>,
    spending: Option<f64>,
    #[serde(default)]
    source: String,
    date: NaiveDate,
}

#[derive(Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Scenario {
    name: String,
    gross: Option<f64>,
    rent: Option<f64>,
    spending: Option<f64>,
    baseline: String,
    restriction: String,
    provider: String,
    mode: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    estimates: BTreeMap<String, CityEstimate>,
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    gb_tax: Option<f64>,
    gb_payroll: Option<f64>,
    au_tax: Option<f64>,
    au_payroll: Option<f64>,
}

fn cents(n: f64) -> f64 {
    (n * 100.).round() / 100.
}

// Annual tax calculations can have fractional cents. Settle to cents before
// dividing into months, then round half a cent up using integer arithmetic.
fn monthly(annual: f64) -> f64 {
    let annual_cents = (annual * 100.).round() as i64;
    ((annual_cents + 6) / 12) as f64 / 100.
}

impl Scenario {
    fn defaults(sit: &Situation) -> Self {
        let gross = py::num(py::obj(&sit.profile, "income").get("employment")).filter(|n| *n > 0.);
        let history = sit.category_spending();
        let historical_rent: f64 = history
            .iter()
            .filter(|(key, _)| {
                key.split(|c: char| !c.is_alphabetic())
                    .any(|w| w.eq_ignore_ascii_case("rent"))
            })
            .map(|(_, v)| v)
            .sum();
        let rent = py::num(py::obj(&sit.profile, "rent").get("monthly"))
            .or_else(|| (historical_rent > 0.).then_some(cents(historical_rent)));
        let total = sit.monthly_spending();
        let housing =
            if historical_rent > 0. && !sit.goal("monthly_spending").is_some_and(Json::truthy) {
                Some(historical_rent)
            } else {
                rent
            };
        let spending = housing
            .filter(|v| total > 0. && total >= *v)
            .map(|v| cents(total - v));
        Self {
            name: "Ontario remote".into(),
            gross,
            rent,
            spending,
            baseline: "toronto".into(),
            restriction: "any".into(),
            provider: "official".into(),
            mode: "cities".into(),
            estimates: BTreeMap::new(),
            updated: None,
            gb_tax: None,
            gb_payroll: None,
            au_tax: None,
            au_payroll: None,
        }
    }

    fn validate(&self) -> Result<(), String> {
        for (id, estimate) in &self.estimates {
            if !CITIES.iter().any(|city| city.0 == id)
                || (estimate.rent.is_none() && estimate.spending.is_none())
                || [estimate.rent, estimate.spending]
                    .into_iter()
                    .flatten()
                    .any(|n| !(0.0..=1e9).contains(&n))
                || estimate.source.chars().count() > 100
                || estimate.source.chars().any(char::is_control)
            {
                return Err(
                    "Check the destination, personal costs and source (up to 100 characters)."
                        .into(),
                );
            }
        }
        if !CITIES.iter().any(|c| c.0 == self.baseline)
            || !matches!(self.mode.as_str(), "cities" | "countries")
            || !matches!(self.provider.as_str(), "official" | "livingcost" | "numbeo")
            || !matches!(self.restriction.as_str(), "any" | "CA" | "ON")
            || self.name.len() > 160
            || self.name.chars().any(char::is_control)
            || [
                self.gross,
                self.rent,
                self.spending,
                self.gb_tax,
                self.gb_payroll,
                self.au_tax,
                self.au_payroll,
            ]
            .into_iter()
            .flatten()
            .any(|n| !(0.0..=1e9).contains(&n))
        {
            return Err("Check the place, name, provider and non-negative CAD amounts.".into());
        }
        Ok(())
    }

    fn rows(&self, prices: &Prices, today: NaiveDate) -> Vec<Value> {
        let base = *CITIES
            .iter()
            .find(|c| c.0 == self.baseline)
            .expect("validated city");
        let countries = self.mode == "countries";
        let places = if countries {
            &COUNTRIES[..]
        } else {
            &CITIES[..]
        };
        let (label, feed) = match self.provider.as_str() {
            "numbeo" => (
                "Numbeo · self-reported, grocery and broadband basket",
                &prices.numbeo,
            ),
            "official" if !countries => (
                "Statistics Canada · asking rent and non-shelter market basket",
                &prices.official,
            ),
            _ => (
                "Livingcost · crowdsourced, one person and central 40 m² apartment",
                &prices.livingcost,
            ),
        };
        let home = feed.iter().find(|p| p.id == base.0);
        let mut baseline = None;
        let mut rows = Vec::new();
        for &(id, place, region) in
            std::iter::once(&base).chain(places.iter().filter(|p| p.0 != base.0))
        {
            let current = id == base.0;
            let allowed = match self.restriction.as_str() {
                "ON" => region == "ON",
                "CA" => !matches!(region, "GB" | "AU"),
                _ => true,
            };
            let residence = if region == "CA" { base.2 } else { region };
            let mut notes = vec![tax::assumptions(residence).to_owned()];
            let mut sources: Vec<String> = tax::sources(residence)
                .into_iter()
                .map(str::to_owned)
                .collect();
            sources.push(format!(
                "Cashcast scenario inputs · {}",
                self.updated.clone().unwrap_or_else(|| today.to_string())
            ));
            if region == "CA" {
                notes.push(format!("National costs with {} residence tax.", base.2));
            }
            let (tax_override, payroll_override) = match region {
                "GB" => (self.gb_tax, self.gb_payroll),
                "AU" => (self.au_tax, self.au_payroll),
                _ => (None, None),
            };
            if tax_override.is_some() {
                notes.push("Income tax from your annual override.".into())
            }
            if payroll_override.is_some() {
                notes.push("Payroll from your annual override.".into())
            }
            let deductions = self.gross.and_then(|g| tax::deductions(residence, g));
            let tax = tax_override.or(deductions.map(|d| d.0)).map(monthly);
            let payroll = payroll_override.or(deductions.map(|d| d.1)).map(monthly);
            let net = self
                .gross
                .zip(tax)
                .zip(payroll)
                .map(|((g, t), p)| cents(monthly(g) - t - p));
            let estimate = self.estimates.get(id).filter(|_| !current && !countries);
            if let Some(e) = estimate {
                let fields = match (e.rent, e.spending) {
                    (Some(_), Some(_)) => "rent and other costs",
                    (Some(_), None) => "rent",
                    _ => "other costs",
                };
                let source = e.source.trim();
                let suffix = if source.is_empty() {
                    String::new()
                } else {
                    format!(" · {source}")
                };
                notes.push(format!(
                    "Personal estimate for {fields} · {}{suffix}",
                    e.date
                ));
            }
            let price = feed.iter().find(|p| p.id == id);
            if let Some(p) = price {
                sources.push(format!("{label} · {}", p.date));
                sources.extend(p.sources.clone());
                notes.push(format!(
                    "Market one-bedroom CAD {:.2}. Non-rent cost factor {:.3}× vs {}.",
                    p.rent,
                    home.map_or(1., |h| p.basket / h.basket),
                    base.1
                ));
                if id == "victoria" && self.provider == "official" && !countries {
                    notes.push("Victoria uses the B.C. population group of 100,000–499,999 for non-rent costs.".into());
                }
                for (other, series) in [
                    ("Statistics Canada", &prices.official),
                    ("Livingcost", &prices.livingcost),
                    ("Numbeo", &prices.numbeo),
                ] {
                    if let Some(alt) = series.iter().find(|a| a.id == id)
                        && !std::ptr::eq(alt, p)
                        && (alt.rent - p.rent).abs() >= 0.01
                    {
                        notes.push(format!("Different rent estimate from {other} · CAD {:.2} ({}). Samples and locations differ. No averaging.",alt.rent,alt.date));
                    }
                }
            } else if estimate.is_some() {
                notes.push("Provider prices unavailable. Personal estimates still apply.".into())
            } else {
                notes.push("Prices unavailable. Sync this provider or choose another.".into())
            }
            let rent = if current {
                self.rent
            } else {
                estimate
                    .and_then(|e| e.rent)
                    .or_else(|| price.map(|p| p.rent))
                    .map(cents)
            };
            let spending = if current {
                self.spending
            } else {
                estimate
                    .and_then(|e| e.spending)
                    .or_else(|| {
                        self.spending
                            .zip(price)
                            .zip(home)
                            .map(|((v, p), h)| v * p.basket / h.basket)
                    })
                    .map(cents)
            };
            let total = rent.zip(spending).map(|(r, s)| cents(r + s));
            let savings = net.zip(total).map(|(n, t)| cents(n - t));
            if current {
                baseline = savings;
            }
            let delta = savings.zip(baseline).map(|(s, b)| cents(s - b));
            rows.push(json!({
                "id":id,"place":place,"region":region,"allowed":allowed,
                "tax":tax,"payroll":payroll,"net":net,"rent":rent,"spending":spending,
                "total":total,"savings":savings,"delta":delta,"sources":sources,"notes":notes
            }));
        }
        rows
    }
}

fn read<T: serde::de::DeserializeOwned + Default>(path: &Path) -> Result<T, String> {
    match fs::read(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(T::default()),
        Ok(data) => serde_json::from_slice(&data)
            .map_err(|_| "Cannot decode saved relocation data. Original file preserved.".into()),
        Err(_) => Err("Cannot read saved relocation data.".into()),
    }
}

fn write(path: &Path, data: &impl Serialize) -> Result<(), String> {
    let fail = "Cannot save relocation data.";
    let tmp = path.with_extension("tmp");
    crate::write_private(&tmp, &serde_json::to_string(data).map_err(|_| fail)?)
        .map_err(|_| fail)?;
    fs::rename(tmp, path).map_err(|_| fail.into())
}

/// How long a save or sync waits for another one to finish.
const LOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

#[derive(Deserialize)]
struct Request {
    action: String,
    scenario: Scenario,
}

pub(crate) fn handle(
    user: &UserHome,
    today: NaiveDate,
    body: Option<&[u8]>,
) -> Result<Json, String> {
    let (action, mut scenario) = if let Some(bytes) = body {
        let req: Request =
            serde_json::from_slice(bytes).map_err(|_| "Invalid relocation request.")?;
        (req.action, req.scenario)
    } else {
        let sit = Situation::load(&user.home, &user.name, today)
            .map_err(|_| "Cannot load Cashcast profile.")?;
        ("compare".into(), Scenario::defaults(&sit))
    };
    scenario.validate()?;
    let dir = user.data();
    let saved_path = dir.join("relocation-scenarios.json");
    let prices_path = dir.join("relocation-prices.json");
    // Serialize read-modify-write across concurrent requests, including other local servers.
    let _lock = if matches!(action.as_str(), "save" | "sync") {
        fs::create_dir_all(&dir).map_err(|_| "Cannot open local data folder.")?;
        let file = fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("relocation.lock"))
            .map_err(|_| "Cannot open relocation lock.")?;
        // Wait a moment: a child process that starts in another thread holds a
        // copy of this lock between fork and exec.
        let give_up = std::time::Instant::now() + LOCK_WAIT;
        while file.try_lock().is_err() {
            if std::time::Instant::now() >= give_up {
                return Err("A relocation update is running. Try again shortly.".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Some(file)
    } else {
        None
    };
    let mut saved: Vec<Scenario> = read(&saved_path)?;
    let mut prices: Prices = read(&prices_path)?;
    let mut notes = vec![];
    match action.as_str() {
        "save" => {
            scenario.name = scenario.name.trim().into();
            if scenario.name.is_empty() {
                return Err("Enter a name to save this scenario.".into());
            }
            scenario.updated = Some(today.to_string());
            saved.retain(|s| s.name != scenario.name);
            saved.insert(0, scenario.clone());
            write(&saved_path, &saved)?;
            notes.push("Saved on this computer. Reopening keeps personal estimates and updates other prices.".into());
        }
        "sync" => {
            notes = prices.sync(user);
            write(&prices_path, &prices)?;
        }
        "compare" => {}
        _ => return Err("Unknown relocation action.".into()),
    }
    if body.is_none() {
        notes.push(format!("Defaults read {today} from profile income and rent, then monthly spending goal or up to 12 complete months of history less rent. Check the amounts and starting city."));
    }
    if scenario.provider == "numbeo" && prices.numbeo.is_empty() {
        notes.push(
            "No Numbeo prices yet. Sync with a Numbeo API key or choose another source.".into(),
        );
    }
    let rows = scenario.rows(&prices, today);
    let cities: Vec<_> = CITIES
        .iter()
        .map(|(id, place, region)| json!({"id":id,"place":place,"region":region}))
        .collect();
    let result = json!({"scenario":scenario,"saved":saved,"cities":cities,"rows":rows,"notes":notes,"asOf":today.to_string()});
    pyjson::loads(&result.to_string()).ok_or_else(|| "Cannot encode comparison.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day() -> NaiveDate {
        "2026-12-20".parse().unwrap()
    }
    fn scenario() -> Scenario {
        serde_json::from_value(json!({"name":"CANARY","gross":100000,"rent":2000,"spending":1000,"baseline":"toronto","restriction":"ON","mode":"cities","provider":"official"})).unwrap()
    }
    #[test]
    fn monthly_savings_follow_the_selected_baseline_and_restriction() {
        let prices = Prices::default();
        let mut input = scenario();
        let rows = input.rows(&prices, day());
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0]["net"], 6183.84);
        assert_eq!(rows[0]["savings"], 3183.84);
        assert_eq!(rows[0]["delta"], 0.);
        assert_eq!(rows[1]["allowed"], false);
        assert_eq!(rows[2]["allowed"], true);
        assert_eq!(rows[2]["spending"], 983.40);
        assert_eq!(rows[2]["delta"], 116.60);
        assert!(
            rows.iter()
                .all(|r| !r["sources"].as_array().unwrap().is_empty() && r["savings"].is_number())
        );
        input.baseline = "calgary".into();
        input.provider = "numbeo".into();
        let rows = input.rows(&prices, day());
        assert_eq!(rows[0]["id"], "calgary");
        assert!(rows[1]["savings"].is_null());
        assert!(
            !rows[1]["notes"]
                .to_string()
                .contains("Personal estimates still apply")
        );
    }
    #[test]
    fn personal_estimates_only_replace_entered_destination_costs() {
        let mut prices = Prices::default();
        let mut input = scenario();
        let original = input.rows(&prices, day());
        input.estimates = serde_json::from_value(json!({
            "ottawa":{"rent":0,"date":"2026-12-03","source":"CANARY"},
            "calgary":{"spending":805.23,"date":"2026-12-03"}
        }))
        .unwrap();
        input.validate().unwrap();
        let rows = input.rows(&prices, day());
        assert_eq!(rows[2]["spending"], 983.40);
        assert_eq!(rows[2]["savings"], 5200.44);
        assert_eq!(rows[5]["total"], 2355.23);
        assert_eq!(rows[1], original[1]);
        assert!(rows[2]["notes"].to_string().contains("2026-12-03 · CANARY"));
        prices
            .official
            .iter_mut()
            .find(|p| p.id == "ottawa")
            .unwrap()
            .rent = 3200.;
        assert_eq!(input.rows(&prices, day())[2]["rent"], 0.);
        input.estimates.remove("ottawa");
        assert_eq!(input.rows(&prices, day())[2]["rent"], 3200.);
        input.provider = "numbeo".into();
        assert!(input.rows(&prices, day())[5]["total"].is_null());
        input.estimates.get_mut("calgary").unwrap().rent = Some(1000.);
        assert_eq!(input.rows(&prices, day())[5]["total"], 1805.23);
        input.baseline = "calgary".into();
        assert_eq!(input.rows(&prices, day())[0]["total"], 3000.);
        input.mode = "countries".into();
        let countries = input.rows(&prices, day());
        input.estimates.clear();
        assert_eq!(countries, input.rows(&prices, day()));
    }

    #[test]
    fn personal_estimates_reject_invalid_entries() {
        for estimate in [
            json!({"never":{"rent":50}}),
            json!({"ottawa":{"spending":-1}}),
            json!({"ottawa":{"rent":null}}),
            json!({"ottawa":{"rent":5,"source":"a".repeat(101)}}),
            json!({"ottawa":{"rent":5,"date":"2026-02-30"}}),
        ] {
            let mut value = serde_json::to_value(scenario()).unwrap();
            value["estimates"] = estimate;
            for entry in value["estimates"].as_object_mut().unwrap().values_mut() {
                if entry["date"].is_null() {
                    entry["date"] = json!("2026-01-01");
                }
            }
            assert!(!serde_json::from_value::<Scenario>(value).is_ok_and(|s| s.validate().is_ok()));
        }
    }

    #[test]
    fn sample_report_matches_all_monthly_savings_to_the_cent() {
        let mut input = scenario();
        let prices = Prices::default();
        // Independently calculated from the December 2026 snapshot and annual tax fixtures.
        for (mode, expected) in [
            (
                "cities",
                vec![3183.84, 3326.93, 3300.44, 3017.92, 3247.65, 3615.50],
            ),
            ("countries", vec![3183.84, 3655.06, 3317.96, 2924.31]),
        ] {
            input.mode = mode.into();
            let actual: Vec<_> = input
                .rows(&prices, day())
                .iter()
                .map(|row| row["savings"].as_f64().unwrap())
                .collect();
            assert_eq!(actual, expected);
        }
    }

    #[test]
    fn countries_use_the_same_gross_and_allow_dated_overrides() {
        let mut input = scenario();
        input.mode = "countries".into();
        input.gb_tax = Some(12000.);
        input.gb_payroll = Some(1200.);
        input.restriction = "CA".into();
        let rows = input.rows(&Prices::default(), day());
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1]["allowed"], true);
        assert_eq!(rows[2]["allowed"], false);
        assert_eq!(rows[2]["net"], 7233.33);
        assert!(rows.iter().all(|r| r["delta"].is_number()));
    }
    #[test]
    fn local_edits_survive_reload_without_double_counting_rent() {
        let dir = std::env::temp_dir().join(format!(
            "cashcast-relocation-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        let user = UserHome::new("synthetic", dir.clone());
        fs::create_dir(user.data()).unwrap();
        fs::write(
            user.profile(),
            "[income]\nemployment=100000\n[rent]\nmonthly=2000\n",
        )
        .unwrap();
        fs::write(user.data().join("summary.json"),r#"{"months":["2026-11"],"spending_cents":{"Housing > Rent":[190000],"Food":[100000]}}"#).unwrap();
        let query = |body: Option<&[u8]>| -> Value {
            let value = handle(&user, day(), body).unwrap();
            serde_json::from_str(&pyjson::dumps(&value, None, false)).unwrap()
        };
        let defaults = query(None);
        assert_eq!(defaults["scenario"]["spending"], 1000.);
        assert_eq!(defaults["rows"][0]["total"], 3000.);
        let mut input = scenario();
        input.estimates = serde_json::from_value(
            json!({"calgary":{"rent":1200,"date":"2026-12-01","source":"CANARY"}}),
        )
        .unwrap();
        for rent in [2000., 2100.] {
            input.rent = Some(rent);
            query(Some(
                json!({"action":"save","scenario":input})
                    .to_string()
                    .as_bytes(),
            ));
        }
        let loaded = query(None);
        assert_eq!(loaded["saved"].as_array().unwrap().len(), 1);
        assert_eq!(loaded["saved"][0]["estimates"], json!(input.estimates));
        assert!(loaded["scenario"]["estimates"].is_null());
        assert_eq!(loaded["saved"][0]["rent"], 2100.);
        assert_eq!(loaded["saved"][0]["updated"], "2026-12-20");
        input.baseline = "unknown".into();
        assert!(input.validate().is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn a_save_waits_for_a_short_lock_and_gives_up_on_a_long_one() {
        let dir = std::env::temp_dir().join(format!("cashcast-reloc-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let user = UserHome::new("synthetic", dir.clone());
        fs::create_dir_all(user.data()).unwrap();
        let held = fs::File::create(user.data().join("relocation.lock")).unwrap();
        held.lock().unwrap();
        let body = json!({"action":"save","scenario":scenario()}).to_string();
        // Held the whole time: the save says so.
        let err = handle(&user, day(), Some(body.as_bytes())).unwrap_err();
        assert!(err.contains("update is running"), "{err}");
        // Held for a moment, as by a child process between fork and exec.
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(100));
            drop(held);
        });
        let saved = handle(&user, day(), Some(body.as_bytes()));
        release.join().unwrap();
        assert!(saved.is_ok(), "{:?}", saved.err());
        fs::remove_dir_all(dir).unwrap();
    }
}
