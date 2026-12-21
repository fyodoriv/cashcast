use super::{Price, download};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io::{Cursor, Read};

const RENT: &str = "https://www150.statcan.gc.ca/t1/tbl1/en/tv.action?pid=4610009201";
const BASKET: &str = "https://www150.statcan.gc.ca/t1/tbl1/en/tv.action?pid=1110006601";
const RENT_ZIP: &str = "https://www150.statcan.gc.ca/n1/tbl/csv/46100092-eng.zip";
const BASKET_ZIP: &str = "https://www150.statcan.gc.ca/n1/tbl/csv/11100066-eng.zip";

// The rent table uses census metropolitan areas. The MBM groups Victoria
// with British Columbia communities of 100,000 to 499,999 people.
const CITIES: [(&str, &str, &str); 6] = [
    ("toronto", "Toronto", "Toronto, Ontario"),
    ("montreal", "Montréal", "Montréal, Québec"),
    (
        "ottawa",
        "Ottawa - Gatineau (Ontario part)",
        "Ottawa-Gatineau, Ontario part, Ontario/Quebec",
    ),
    ("vancouver", "Vancouver", "Vancouver, British Columbia"),
    (
        "victoria",
        "Victoria",
        "British Columbia, population 100,000 to 499,999",
    ),
    ("calgary", "Calgary", "Calgary, Alberta"),
];

#[derive(Deserialize)]
struct RentRow {
    #[serde(rename = "REF_DATE")]
    period: String,
    #[serde(rename = "GEO")]
    geography: String,
    #[serde(rename = "Rental unit type")]
    unit: String,
    #[serde(rename = "Estimates")]
    estimate: String,
    #[serde(rename = "VALUE")]
    value: Option<f64>,
}

#[derive(Deserialize)]
struct BasketRow {
    #[serde(rename = "REF_DATE")]
    year: u16,
    #[serde(rename = "GEO")]
    geography: String,
    #[serde(rename = "Base year")]
    base: String,
    #[serde(rename = "Dollar concept")]
    dollar_concept: String,
    #[serde(rename = "Component")]
    component: String,
    #[serde(rename = "VALUE")]
    value: Option<f64>,
}

#[derive(Clone, Copy, Default)]
struct Basket {
    total: Option<f64>,
    shelter: Option<f64>,
}

impl Basket {
    fn non_shelter(self) -> Option<f64> {
        positive(self.total? - self.shelter?)
    }
}

fn positive(value: f64) -> Option<f64> {
    (value.is_finite() && value > 0.0).then_some(value)
}

fn quarter(period: &str) -> Option<(u16, u8)> {
    let (year, month) = period.split_once('-')?;
    let number = match month {
        "01" => 1,
        "04" => 2,
        "07" => 3,
        "10" => 4,
        _ => return None,
    };
    Some((year.parse().ok()?, number))
}

fn table(zip_bytes: Vec<u8>, file_name: &str) -> Result<Vec<u8>, String> {
    const LIMIT: u64 = 32 * 1024 * 1024;
    let mut archive = zip::ZipArchive::new(Cursor::new(zip_bytes))
        .map_err(|error| format!("Statistics Canada {file_name} ZIP: {error}"))?;
    let file = archive
        .by_name(file_name)
        .map_err(|error| format!("Statistics Canada {file_name} ZIP: {error}"))?;
    let mut csv = Vec::new();
    file.take(LIMIT + 1)
        .read_to_end(&mut csv)
        .map_err(|error| format!("Statistics Canada {file_name}: {error}"))?;
    if csv.len() as u64 > LIMIT {
        return Err(format!("Statistics Canada {file_name} is too large"));
    }
    Ok(csv)
}

fn rents(csv: &[u8]) -> Result<((u16, u8), Vec<f64>), String> {
    let mut periods = BTreeMap::new();
    for record in csv::Reader::from_reader(csv).deserialize::<RentRow>() {
        let row = record.map_err(|error| format!("Statistics Canada asking rent CSV: {error}"))?;
        if row.unit != "Apartment - 1 bedroom" || row.estimate != "Average asking rent" {
            continue;
        }
        let Some(name) = row
            .geography
            .strip_suffix(", Census metropolitan area (CMA)")
        else {
            continue;
        };
        let Some(city) = CITIES.iter().position(|city| city.1 == name) else {
            continue;
        };
        if let (Some(period), Some(value)) = (quarter(&row.period), row.value.and_then(positive)) {
            periods.entry(period).or_insert([None; CITIES.len()])[city] = Some(value);
        }
    }
    periods
        .into_iter()
        .rev()
        .find_map(|(period, values)| Some((period, values.into_iter().collect::<Option<_>>()?)))
        .ok_or_else(|| {
            "Statistics Canada has no common asking rent quarter for all six cities".into()
        })
}

fn baskets(csv: &[u8]) -> Result<(u16, Vec<f64>), String> {
    let mut periods = BTreeMap::new();
    for record in csv::Reader::from_reader(csv).deserialize::<BasketRow>() {
        let row =
            record.map_err(|error| format!("Statistics Canada market basket CSV: {error}"))?;
        if row.dollar_concept != "Current dollars" {
            continue;
        }
        let Some(base) = row
            .base
            .strip_suffix(" base")
            .and_then(|base| base.parse::<u16>().ok())
        else {
            continue;
        };
        let Some(city) = CITIES.iter().position(|city| city.2 == row.geography) else {
            continue;
        };
        let basket = &mut periods
            .entry((base, row.year))
            .or_insert([Basket::default(); CITIES.len()])[city];
        match row.component.as_str() {
            "Total threshold" => basket.total = row.value.and_then(positive),
            "Shelter" => basket.shelter = row.value.and_then(positive),
            _ => {}
        }
    }
    periods
        .into_iter()
        .rev()
        .find_map(|((_, year), values)| {
            Some((
                year,
                values
                    .into_iter()
                    .map(Basket::non_shelter)
                    .collect::<Option<_>>()?,
            ))
        })
        .ok_or_else(|| {
            "Statistics Canada has no common market basket year for all six cities".into()
        })
}

fn prices(
    ((rent_year, rent_quarter), rents): ((u16, u8), Vec<f64>),
    (basket_year, baskets): (u16, Vec<f64>),
) -> Vec<Price> {
    let date = format!("{rent_year} Q{rent_quarter} rent, {basket_year} basket");
    CITIES
        .iter()
        .zip(rents.into_iter().zip(baskets))
        .map(|((id, _, _), (rent, basket))| Price {
            id: (*id).into(),
            rent,
            basket,
            date: date.clone(),
            sources: vec![RENT.into(), BASKET.into()],
        })
        .collect()
}

pub(super) fn refresh() -> Result<Vec<Price>, String> {
    let rent_csv = table(download(RENT_ZIP)?, "46100092.csv")?;
    let basket_csv = table(download(BASKET_ZIP)?, "11100066.csv")?;
    Ok(prices(rents(&rent_csv)?, baskets(&basket_csv)?))
}

pub(super) fn snapshot() -> Vec<Price> {
    // Tables 46-10-0092-01 and 11-10-0066-01, checked December 20, 2026.
    // The 2025 baskets subtract shelter from the 2023-base current-dollar total.
    prices(
        ((2026, 3), vec![2100., 1490., 1900., 2260., 2040., 1550.]),
        (2025, vec![36089., 36094., 35490., 36204., 35853., 37510.]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rents_select_the_latest_complete_one_bedroom_asking_rent_quarter() {
        let mut csv = String::from("REF_DATE,GEO,Rental unit type,Estimates,VALUE\n");
        for (index, (_, city, _)) in CITIES.iter().enumerate() {
            let amount = 1000 + index;
            csv.push_str(&format!(
                "2025-10,\"{city}, Census metropolitan area (CMA)\",Apartment - 1 bedroom,Average asking rent,{amount}\n"
            ));
        }
        csv.push_str(
            "2026-01,\"Toronto, Census metropolitan area (CMA)\",Apartment - 1 bedroom,Average asking rent,2000\n\
             2025-10,\"Toronto, Census metropolitan area (CMA)\",Apartment - 1 bedroom,Average paid rent,1\n\
             2025-10,\"Toronto, Census metropolitan area (CMA)\",Apartment - 2 bedrooms,Average asking rent,9999\n\
             2025-10,\"Ottawa - Gatineau (Quebec part), Census metropolitan area (CMA)\",Apartment - 1 bedroom,Average asking rent,1\n",
        );
        assert_eq!(
            rents(csv.as_bytes()).unwrap(),
            ((2025, 4), vec![1000., 1001., 1002., 1003., 1004., 1005.])
        );
    }

    #[test]
    fn baskets_subtract_shelter_for_the_latest_complete_base_and_year() {
        let mut csv = String::from("REF_DATE,GEO,Base year,Dollar concept,Component,VALUE\n");
        for (index, (_, _, region)) in CITIES.iter().enumerate() {
            let total = 40000 + index;
            csv.push_str(&format!(
                "2025,\"{region}\",2023 base,Current dollars,Total threshold,{total}\n\
                 2025,\"{region}\",2023 base,Current dollars,Shelter,10000\n\
                 2025,\"{region}\",2023 base,2025 constant dollars,Shelter,1\n\
                 2025,\"{region}\",2018 base,Current dollars,Shelter,2\n\
                 2026,\"{region}\",2023 base,Current dollars,Total threshold,50000\n"
            ));
        }
        assert_eq!(
            baskets(csv.as_bytes()).unwrap(),
            (2025, vec![30000., 30001., 30002., 30003., 30004., 30005.])
        );
        assert!(baskets(b"REF_DATE,GEO,Base year,Dollar concept,Component,VALUE\n").is_err());
    }
}
