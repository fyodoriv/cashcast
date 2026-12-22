//! Annual tax and employee contributions for a salary-only relocation comparison.

use crate::strategy::py::{getf, list, obj, table};
use crate::strategy::tax::{payroll, progressive};

const CANADA_2026: &str = include_str!("../../../knowledge/data/tax_ca_2026.toml");

// Bank of Canada 2025 annual averages, in CAD per unit of foreign currency.
const CAD_PER_GBP: f64 = 1.8420;
const CAD_PER_AUD: f64 = 0.9009;
const EXCHANGE_RATES: &str =
    "https://www.bankofcanada.ca/rates/exchange/annual-average-exchange-rates/";
const CA_TAX_RATES: &str = "https://www.canada.ca/en/revenue-agency/services/tax/individuals/tax-rates-brackets/current-year.html";
const CA_PAYROLL: &str = "https://www.canada.ca/en/revenue-agency/services/forms-publications/payroll/payroll-deductions-t4127-payroll-deductions-formulas/t4127-jan-122nd-edition-effective-january-1-2026/t4127-jan-payroll-deductions-formulas-computer-programs.html";
const CA_EMPLOYMENT: &str = "https://www.canada.ca/en/revenue-agency/services/tax/businesses/topics/payroll/set-up-new-employee/determine-province-employment.html";

/// Estimated annual income tax and employee contributions, both in CAD.
pub(super) fn deductions(region: &str, gross: f64) -> Option<(f64, f64)> {
    if !gross.is_finite() || gross < 0.0 {
        return None;
    }
    match region {
        "ON" | "QC" | "BC" | "AB" => canada(region, gross, 0.0),
        "GB" => Some(england(gross)),
        "AU" => Some(australia(gross)),
        _ => None,
    }
    .filter(|(tax, contributions)| tax.is_finite() && contributions.is_finite())
}

/// `deductions` for a Canadian region with a retirement deduction, which lowers
/// income tax but not payroll contributions (`jobs`).
pub(crate) fn canada_deductions(region: &str, gross: f64, retirement: f64) -> Option<(f64, f64)> {
    canada(region, gross, retirement)
}

fn canada(region: &str, gross: f64, retirement: f64) -> Option<(f64, f64)> {
    let data = table(&CANADA_2026.parse().ok()?);
    let federal = obj(&data, "federal");
    let federal_brackets = list(federal, "brackets");
    let province = obj(obj(&data, "provinces"), region);
    let provincial_brackets = list(province, "brackets");
    let payroll_data = obj(&data, "payroll");

    // Province of employment stays Ontario. Québec residents settle QPIP and
    // their EI adjustment at filing, so the annual take-home includes both.
    let (cpp, cpp2, ontario_ei) = payroll(gross, "ON", &data)?;
    let (ei, qpip) = if region == "QC" && gross >= 2_000.0 {
        let ei = gross.min(getf(payroll_data, "ei_max_insurable", 0.0))
            * getf(payroll_data, "ei_rate_qc", 0.0);
        let qpip_data = obj(payroll_data, "qpip");
        let qpip = gross.min(getf(qpip_data, "qpip_max_insurable", 0.0))
            * getf(qpip_data, "qpip_rate", 0.0);
        (ei, qpip)
    } else {
        (ontario_ei, 0.0)
    };

    let base_cpp = cpp * (0.0495 / 0.0595);
    let taxable = gross - retirement - (cpp - base_cpp) - cpp2;
    let federal_basic_max = getf(federal, "basic_personal_amount", 0.0);
    let federal_basic_min = getf(federal, "basic_personal_amount_min", 0.0);
    let phase_out_start = getf(federal_brackets.get(2)?, "up_to", 0.0);
    let phase_out_end = getf(federal_brackets.get(3)?, "up_to", 0.0);
    let phase_out =
        ((taxable - phase_out_start) / (phase_out_end - phase_out_start)).clamp(0.0, 1.0);
    let federal_basic = federal_basic_max - (federal_basic_max - federal_basic_min) * phase_out;
    let federal_credit = federal_basic + gross.min(1_501.0) + base_cpp + ei + qpip;
    let federal_rate = getf(federal_brackets.first()?, "rate", 0.0);
    let federal_tax = (progressive(taxable, federal_brackets) - federal_rate * federal_credit)
        .max(0.0)
        * (1.0 - getf(province, "federal_abatement", 0.0));

    let provincial_basic = getf(province, "basic_personal_amount", 0.0);
    let provincial_rate = getf(provincial_brackets.first()?, "rate", 0.0);
    let provincial_tax = if region == "QC" {
        let workers_deduction = (gross * 0.06).min(1_450.0);
        progressive(taxable - workers_deduction, provincial_brackets)
            - provincial_rate * provincial_basic
    } else {
        progressive(taxable, provincial_brackets)
            - provincial_rate * (provincial_basic + base_cpp + ei)
    }
    .max(0.0);

    let provincial_tax = match region {
        "ON" => {
            let surtax: f64 = list(province, "surtax")
                .iter()
                .map(|band| {
                    (provincial_tax - getf(band, "over", 0.0)).max(0.0) * getf(band, "rate", 0.0)
                })
                .sum();
            let basic_reduction = (600.0 - provincial_tax).max(0.0);
            let workers_credit =
                ((gross * 0.0505).min(875.0) - (taxable - 32_500.0).max(0.0) * 0.05).max(0.0);
            (provincial_tax + surtax - basic_reduction - workers_credit).max(0.0)
                + ontario_health_premium(taxable)
        }
        "BC" => {
            let reduction = (690.0 - (taxable - 25_570.0).max(0.0) * 0.0356).max(0.0);
            (provincial_tax - reduction).max(0.0)
        }
        _ => provincial_tax,
    };
    Some((federal_tax + provincial_tax, cpp + cpp2 + ei + qpip))
}

fn ontario_health_premium(taxable: f64) -> f64 {
    const BANDS: [(f64, f64, f64); 5] = [
        (20_000.0, 300.0, 0.06),
        (36_000.0, 150.0, 0.06),
        (48_000.0, 150.0, 0.25),
        (72_000.0, 150.0, 0.25),
        (200_000.0, 150.0, 0.25),
    ];
    BANDS
        .iter()
        .map(|(floor, cap, rate)| ((taxable - floor).max(0.0) * rate).min(*cap))
        .sum()
}

fn england(gross_cad: f64) -> (f64, f64) {
    let gross = gross_cad / CAD_PER_GBP;
    let allowance = (12_570.0 - (gross - 100_000.0).max(0.0) * 0.5).max(0.0);
    let taxable = (gross - allowance).max(0.0);
    let tax = taxable.min(37_700.0) * 0.20
        + (taxable.min(125_140.0) - 37_700.0).max(0.0) * 0.40
        + (taxable - 125_140.0).max(0.0) * 0.45;
    let insurance =
        (gross.min(50_270.0) - 12_570.0).max(0.0) * 0.08 + (gross - 50_270.0).max(0.0) * 0.02;
    (tax * CAD_PER_GBP, insurance * CAD_PER_GBP)
}

fn australia(gross_cad: f64) -> (f64, f64) {
    // Compute the equivalent AUD salary and convert the taxes back to CAD.
    let gross = gross_cad / CAD_PER_AUD;
    let tax = (gross.min(45_000.0) - 18_200.0).max(0.0) * 0.15
        + (gross.min(135_000.0) - 45_000.0).max(0.0) * 0.30
        + (gross.min(190_000.0) - 135_000.0).max(0.0) * 0.37
        + (gross - 190_000.0).max(0.0) * 0.45;
    let offset = (700.0
        - (gross.min(45_000.0) - 37_500.0).max(0.0) * 0.05
        - (gross - 45_000.0).max(0.0) * 0.015)
        .max(0.0);
    let medicare = ((gross - 28_011.0).max(0.0) * 0.10).min(gross * 0.02);
    (((tax - offset).max(0.0) + medicare) * CAD_PER_AUD, 0.0)
}

pub(super) fn sources(region: &str) -> Vec<&'static str> {
    match region {
        "ON" => vec![
            CA_TAX_RATES,
            CA_PAYROLL,
            CA_EMPLOYMENT,
            "https://www.ontario.ca/page/low-income-workers-tax-credit",
        ],
        "QC" => vec![
            CA_TAX_RATES,
            CA_PAYROLL,
            CA_EMPLOYMENT,
            "https://www.revenuquebec.ca/en/citizens/income-tax-return/completing-your-income-tax-return/income-tax-rates/",
            "https://cdn-contenu.quebec.ca/cdn-contenu/adm/min/finances/publications-adm/parametres/AUTFR_RegimeImpot2026.pdf",
            "https://cdn-contenu.quebec.ca/cdn-contenu/adm/min/finances/publications-adm/Bulletins/EN/BULEN_2025-8.pdf",
            "https://www.canada.ca/en/revenue-agency/services/forms-publications/forms/5005-s10.html",
        ],
        "BC" => vec![
            CA_TAX_RATES,
            CA_PAYROLL,
            CA_EMPLOYMENT,
            "https://www.bcbudget.gov.bc.ca/2026/pdf/2026_Budget_and_Fiscal_Plan.pdf#page=91",
        ],
        "AB" => vec![CA_TAX_RATES, CA_PAYROLL, CA_EMPLOYMENT],
        "GB" => vec![
            "https://www.gov.uk/government/publications/rates-and-allowances-income-tax/income-tax-rates-and-allowances-current-and-past",
            "https://www.gov.uk/guidance/rates-and-thresholds-for-employers-2026-to-2027",
            EXCHANGE_RATES,
        ],
        "AU" => vec![
            "https://www.ato.gov.au/tax-rates-and-codes/tax-rates-australian-residents",
            "https://www.ato.gov.au/individuals-and-families/income-deductions-offsets-and-records/tax-offsets/low-income-tax-offset",
            "https://www.ato.gov.au/law/view/pdf/ldt/li2026-018.pdf#page=13",
            "https://www.ato.gov.au/businesses-and-organisations/super-for-employers/work-out-if-you-have-to-pay-super",
            EXCHANGE_RATES,
        ],
        _ => Vec::new(),
    }
}

pub(super) fn assumptions(region: &str) -> &'static str {
    match region {
        "ON" | "BC" | "AB" => concat!(
            "Canada 2026. Tax follows residence on December 31. CPP and EI ",
            "follow Ontario employment. This is annual take-home after filing, averaged over ",
            "12 months. Assumes a single employee with salary only and no dependants. Excludes ",
            "personal deductions and refundable benefits. No currency conversion.",
        ),
        "QC" => concat!(
            "Canada 2026. Québec tax and federal abatement follow residence on December 31. ",
            "Ontario payroll withholds CPP and EI. Annual take-home includes Québec parental ",
            "insurance and the EI adjustment at filing. Assumes a single employee with salary ",
            "only and no dependants. Excludes personal deductions and refundable benefits. ",
            "No currency conversion.",
        ),
        "GB" => concat!(
            "England 2026–27. Assumes a single full-year tax resident on local payroll, ",
            "standard tax rules and annualized Category A National Insurance. Excludes pension ",
            "deductions, student loans, Canadian tax, treaties and move-year rules. Salary and ",
            "deductions use the Bank of Canada 2025 average of CAD 1.8420 per GBP.",
        ),
        "AU" => concat!(
            "Australia 2026–27. Assumes a single full-year tax resident on local payroll, ",
            "with the standard Medicare levy in income tax. Cash salary excludes employer ",
            "superannuation. Excludes the Medicare levy surcharge, student loans, Canadian tax, ",
            "treaties and move-year rules. Salary and deductions use the Bank of Canada 2025 ",
            "average of CAD 0.9009 per AUD.",
        ),
        _ => "No supported tax model for this location.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_deductions(region: &str, gross: f64, income_tax: f64, contributions: f64) {
        let (tax, payroll) = deductions(region, gross).unwrap();
        assert_eq!(
            (tax * 100.0).round(),
            (income_tax * 100.0).round(),
            "{region}"
        );
        assert_eq!(
            (payroll * 100.0).round(),
            (contributions * 100.0).round(),
            "{region}"
        );
    }

    #[test]
    fn canadian_tax_varies_by_residence_with_the_same_ontario_employment() {
        assert_deductions("ON", 100_000.0, 20_024.35, 5_769.52);
        assert_deductions("BC", 100_000.0, 18_857.12, 5_769.52);
        assert_deductions("AB", 100_000.0, 19_771.98, 5_769.52);
        assert_deductions("QC", 100_000.0, 24_222.99, 5_972.15);
    }

    #[test]
    fn canadian_premiums_respect_earnings_limits_and_health_thresholds() {
        assert_deductions("ON", 250_000.0, 87_684.89, 5_769.52);
        let (_, payroll) = deductions("QC", 250_000.0).unwrap();
        assert_eq!((payroll * 100.0).round(), 598_505.0);
        assert_eq!(ontario_health_premium(20_000.0), 0.0);
        assert_eq!(ontario_health_premium(48_500.0), 575.0);
        assert_eq!(ontario_health_premium(210_000.0), 900.0);
    }

    #[test]
    fn england_converts_salary_before_applying_tax_and_insurance() {
        assert_deductions("GB", 60_000.0 * CAD_PER_GBP, 21_057.74, 5_913.93);
        assert_deductions("GB", 12_570.0 * CAD_PER_GBP, 0.0, 0.0);
        let (tax, _) = deductions("GB", 110_000.0 * CAD_PER_GBP).unwrap();
        assert!((tax / CAD_PER_GBP - 33_432.0).abs() < 0.01);
    }

    #[test]
    fn australia_includes_the_income_offset_and_medicare_levy() {
        assert_deductions("AU", 60_000.0 * CAD_PER_AUD, 8_666.66, 0.0);
        assert_deductions("AU", 18_200.0 * CAD_PER_AUD, 0.0, 0.0);
        assert_deductions("AU", 30_000.0 * CAD_PER_AUD, 1_143.15, 0.0);
    }

    #[test]
    fn supported_regions_have_sources_and_invalid_inputs_have_no_estimate() {
        for region in ["ON", "QC", "BC", "AB", "GB", "AU"] {
            assert!(
                sources(region)
                    .iter()
                    .any(|url| url.starts_with("https://"))
            );
            assert!(assumptions(region).contains("2026"));
            assert!(!assumptions(region).contains("  "));
            assert_eq!(deductions(region, 0.0), Some((0.0, 0.0)));
            assert_eq!(deductions(region, f64::NAN), None);
            assert_eq!(deductions(region, -1.0), None);
        }
        assert_eq!(deductions("ZZ", 100_000.0), None);
        assert!(sources("ZZ").is_empty());
    }
}
