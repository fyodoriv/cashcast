//! `bin/cashcast jobs`: tax totals, yearly savings, the report and the
//! careerbrew contract. Synthetic people and pay only; the facts below are a
//! small copy of the data, so a change to a public file does not move these
//! results. Nothing here runs the real careerbrew.

use cashcast_engine::careerbrew;
use cashcast_engine::core::pyjson::Json;
use cashcast_engine::jobs::{self, Offer, Options};
use cashcast_engine::strategy::py;
use chrono::NaiveDate;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const FACTS: &str = r#"
[meta]
review_by = 2027-06-30

[[cities]]
id = "toronto"
name = "Toronto"
region = "ON"
currency = "CAD"
prices_ratio = 1.0
rent_ratio = 1.0
health = 0

[[cities]]
id = "san-francisco"
name = "San Francisco"
region = "US-CA"
currency = "USD"
prices_ratio = 1.362
rent_ratio = 2.413
health = 3627

[[pay]]
id = "to-web-senior"
city = "toronto"
role = "web"
level = "senior"
mid = 200000
basis = "postings"
source = "https://example.com/toronto"
confidence = "estimate"

[[pay]]
id = "sf-web-senior"
city = "san-francisco"
role = "web"
level = "senior"
low = 220000
mid = 252500
high = 285000
base_mid = 222500
basis = "recruiter"
source = "https://example.com/sf"
confidence = "estimate"

[[hiring]]
id = "openings"
role = "web"
fact = "Synthetic hiring fact."
source = "https://example.com/hiring"
confidence = "estimate"

[[permits]]
id = "tn"
country = "US"
fact = "Synthetic permit fact."
source = "https://example.com/permit"
confidence = "verified"
"#;

fn facts() -> Json {
    py::table(&FACTS.parse().unwrap())
}

fn profile() -> Json {
    py::table(
        &"[rent]\nmonthly = 3000\n[goals]\nmonthly_spending = 9000\n"
            .parse()
            .unwrap(),
    )
}

fn day() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 12, 21).unwrap()
}

fn options() -> Options {
    Options {
        rent_away: Some(6040.0),
        ..Options::default()
    }
}

fn report(data: &Json, profile: &Json, opts: &Options) -> Result<String, String> {
    jobs::compare(data, profile, opts, 1.4394, day())
}

fn line<'a>(text: &'a str, start: &str) -> &'a str {
    text.lines()
        .find(|l| l.starts_with(start))
        .unwrap_or_else(|| panic!("no line {start:?} in:\n{text}"))
}

// Independent check, single filer, USD, from a script outside the engine that
// applies the 2026 tables by hand (wages = pay - 24500):
//   252500: federal 42984.85 + California 16814.86 + SDI 3282.50 + payroll 15572.75
//   322500: 63438.17 + 23324.86 + 4192.50 + 17217.75
//   350000: 72042.92 + 25882.36 + 4550.00 + 17864.00
//   510000: 124554.25 + 41904.00 + 6630.00 + 21624.00
// 1500000 has California's extra 1% over 1000000 (4696.00 of 165483.87) and
// the 2/37 cut of itemized deductions in the 37% bracket:
//  1500000: 495935.25 + 165483.87 + 19500.00 + 44889.00
#[test]
fn us_tax_totals_match_an_independent_calculation() {
    for (pay, total) in [
        (252_500.0, 78_654.95),
        (322_500.0, 108_173.28),
        (350_000.0, 120_339.28),
        (510_000.0, 194_712.25),
        (1_500_000.0, 725_808.12),
    ] {
        let got = jobs::us_tax(pay, false).total();
        assert!((got - total).abs() < 1.0, "{pay}: {got} != {total}");
    }
    let t = jobs::us_tax(252_500.0, false);
    assert!((t.disability - 3_282.50).abs() < 1.0);
    assert!((t.payroll - 15_572.75).abs() < 1.0);
}

// Joint, 322500: the same script gives 88883.97.
#[test]
fn joint_filing_pays_less_tax() {
    let joint = jobs::us_tax(322_500.0, true).total();
    assert!((joint - 88_883.97).abs() < 1.0, "{joint}");
    assert!(joint < jobs::us_tax(322_500.0, false).total());
}

#[test]
fn retirement_saving_lowers_canada_income_tax_but_not_contributions() {
    let (tax, payroll) = jobs::canada_tax("ON", 100_000.0, 0.0).unwrap();
    let (saved_tax, saved_payroll) = jobs::canada_tax("ON", 100_000.0, 18_000.0).unwrap();
    assert_eq!(payroll, saved_payroll);
    let saving = tax - saved_tax;
    assert!(saving > 3_600.0 && saving < 8_100.0, "{saving}");
}

// Toronto 9000 a month = 108000 a year. San Francisco, USD: rent 12 x 6040 =
// 72480, other spending 12 x 6000 x 1.362 / 1.4394 = 68128, health 3627.
#[test]
fn living_costs_scale_rent_and_prices_and_add_health() {
    let text = report(&facts(), &profile(), &options()).unwrap();
    assert!(
        line(&text, "| web senior, Toronto").contains("CA$108k"),
        "{text}"
    );
    let sf = line(&text, "| web senior, San Francisco, mid");
    assert!(sf.contains("US$144k (CA$208k)"), "{sf}");
}

#[test]
fn the_report_answers_first_and_ends_with_the_sources() {
    let text = report(&facts(), &profile(), &options()).unwrap();
    let first = text
        .lines()
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap();
    assert!(first.starts_with("**web senior:**"), "{first}");
    for part in [
        "Break-even pay",
        "Salary only",
        "Assumptions",
        "https://example.com/sf",
        "https://example.com/toronto",
    ] {
        assert!(text.contains(part), "missing {part}:\n{text}");
    }
    assert!(!text.contains("stale"));
}

#[test]
fn a_range_that_crosses_zero_names_no_winner() {
    let data = py::table(
        &FACTS
            .replace("low = 220000", "low = 180000")
            .replace("high = 285000", "high = 420000")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    let head = line(&text, "**web senior:**");
    assert!(head.contains("either way"), "{head}");
    assert!(!head.contains("saves"), "{head}");
    let even = line(&text, "- web senior, San Francisco:");
    assert!(even.contains("US$"), "{even}");
}

#[test]
fn a_range_on_one_side_names_the_city_that_saves_more() {
    let data = py::table(
        &FACTS
            .replace("low = 220000", "low = 150000")
            .replace("mid = 252500", "mid = 170000")
            .replace("high = 285000", "high = 190000")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    let head = line(&text, "**web senior:**");
    assert!(head.contains("Toronto saves"), "{head}");
}

#[test]
fn missing_rent_or_spending_says_how_to_fix_it() {
    let none = Json::Obj(Vec::new());
    let err = report(&facts(), &none, &options()).unwrap_err();
    assert!(
        err.contains("--rent") && err.contains("rent.monthly"),
        "{err}"
    );
    let only_rent = py::table(&"[rent]\nmonthly = 3000\n".parse().unwrap());
    let err = report(&facts(), &only_rent, &options()).unwrap_err();
    assert!(
        err.contains("--spending") && err.contains("goals.monthly_spending"),
        "{err}"
    );
}

#[test]
fn an_unknown_role_lists_the_roles_on_file() {
    let opts = Options {
        role: Some("astronaut".into()),
        ..options()
    };
    let err = report(&facts(), &profile(), &opts).unwrap_err();
    assert!(err.contains("astronaut") && err.contains("web"), "{err}");
}

#[test]
fn without_a_home_row_it_says_how_to_add_your_job() {
    let data = py::table(
        &FACTS
            .replace("city = \"toronto\"", "city = \"san-francisco\"")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    assert!(
        text.contains("no matching job at home")
            && text.contains("add a [job] table to profile.toml"),
        "{text}"
    );
}

#[test]
fn an_old_us_tax_table_is_called_stale() {
    let late = NaiveDate::from_ymd_opt(2027, 3, 1).unwrap();
    let text = jobs::compare(&facts(), &profile(), &options(), 1.4394, late).unwrap();
    assert!(text.contains("stale"), "{text}");
}

#[test]
fn old_facts_are_called_stale() {
    let late = NaiveDate::from_ymd_opt(2027, 7, 1).unwrap();
    let text = jobs::compare(&facts(), &profile(), &options(), 1.4394, late).unwrap();
    assert!(text.contains("stale"), "{text}");
}

/// Toronto has a range too, and each company has a row in each city.
fn wide() -> Json {
    let extra = r#"
[[pay]]
id = "to-web-staff"
city = "toronto"
role = "web"
level = "staff"
low = 150000
mid = 200000
high = 300000
basis = "postings"
source = "https://example.com/toronto-staff"
confidence = "estimate"

[[pay]]
id = "sf-web-staff"
city = "san-francisco"
role = "web"
level = "staff"
low = 260000
mid = 300000
high = 340000
basis = "recruiter"
source = "https://example.com/sf-staff"
confidence = "estimate"
"#;
    let companies: String = [
        ("acme", "false", 200_000, 400_000),
        ("globex", "false", 200_000, 410_000),
        ("initech", "true", 300_000, 200_000),
    ]
    .iter()
    .flat_map(|(company, salary_only, home, away)| {
        [("toronto", home), ("san-francisco", away)].map(|(city, mid)| {
            format!(
                "[[pay]]\nid = \"{city}-{company}\"\ncity = \"{city}\"\nrole = \"data\"\nlevel = \"senior\"\n\
                 company = \"{company}\"\nsalary_only = {salary_only}\nmid = {mid}\n\
                 source = \"https://example.com/{company}\"\nconfidence = \"estimate\"\n"
            )
        })
    })
    .collect();
    py::table(&format!("{FACTS}{extra}{companies}").parse().unwrap())
}

fn web_staff() -> Options {
    Options {
        role: Some("web".into()),
        level: Some("staff".into()),
        ..options()
    }
}

/// The CAD figure in a row's last column, for example "(CA$12k)" or "CA$12k".
fn saved_column(line: &str) -> &str {
    line.split('|').rev().nth(2).unwrap().trim()
}

fn thousands(cell: &str) -> i64 {
    let cad = cell.rsplit("CA$").next().unwrap();
    let number: i64 = cad.split('k').next().unwrap().parse().unwrap();
    if cell.contains("-CA$") {
        -number
    } else {
        number
    }
}

#[test]
fn a_market_home_row_compares_low_with_low_and_high_with_high() {
    let text = report(&wide(), &profile(), &web_staff()).unwrap();
    let head = line(&text, "**web staff:**");
    let mut diffs = Vec::new();
    for point in ["low", "mid", "high"] {
        let home = line(&text, &format!("| web staff, Toronto, {point}"));
        let away = line(&text, &format!("| web staff, San Francisco, {point}"));
        let diff = away.split('|').rev().nth(1).unwrap();
        let by_hand = thousands(saved_column(away)) - thousands(saved_column(home));
        assert!(
            (thousands(diff) - by_hand).abs() <= 1,
            "{point}: {diff} vs {by_hand}"
        );
        diffs.push(thousands(diff));
    }
    let widest = diffs.iter().map(|d| d.abs()).max().unwrap();
    assert!(head.contains(&format!("CA${widest}k")), "{head} {diffs:?}");
}

/// A profile with the person's own job: pay 200000, take-home 130000.
fn employed() -> Json {
    py::table(
        &"[income]\nemployment = 200000\n[job]\ncity = \"toronto\"\nrole = \"web\"\nlevel = \"senior\"\n\
          cash_after_tax = 130000\nretirement = 20000\n[rent]\nmonthly = 3000\n[goals]\nmonthly_spending = 9000\n"
            .parse()
            .unwrap(),
    )
}

// saved = 130000 + 20000 - 108000; tax is implied: 200000 - 130000 - 20000.
#[test]
fn your_job_from_the_profile_replaces_the_tax_model() {
    let text = report(&facts(), &employed(), &options()).unwrap();
    let mine = line(&text, "| web senior, Toronto (your pay)");
    assert!(mine.contains("CA$42k") && mine.contains("CA$50k"), "{mine}");
    assert!(
        line(&text, "**web senior:**").contains("your job"),
        "{text}"
    );
}

// Take-home pay that counts stock needs total pay, not the salary:
// tax = 250000 - 130000 - 20000.
#[test]
fn your_job_can_give_total_pay_with_stock() {
    let profile = py::table(
        &"[income]\nemployment = 200000\n[job]\ncity = \"toronto\"\nrole = \"web\"\nlevel = \"senior\"\n\
          pay = 250000\ncash_after_tax = 130000\nretirement = 20000\n[rent]\nmonthly = 3000\n\
          [goals]\nmonthly_spending = 9000\n"
            .parse()
            .unwrap(),
    );
    let text = report(&facts(), &profile, &options()).unwrap();
    let mine = line(&text, "| web senior, Toronto (your pay)");
    assert!(
        mine.contains("| CA$250k | CA$100k |") && mine.contains("CA$42k"),
        "{mine}"
    );
}

#[test]
fn a_job_pay_that_is_not_above_zero_is_an_error() {
    for bad in ["\"250k\"", "0", "-5"] {
        let profile = py::table(
            &format!(
                "[income]\nemployment = 200000\n[job]\ncity = \"toronto\"\npay = {bad}\n\
                 [rent]\nmonthly = 3000\n[goals]\nmonthly_spending = 9000\n"
            )
            .parse()
            .unwrap(),
        );
        let err = report(&facts(), &profile, &options()).unwrap_err();
        assert!(err.contains("`pay` in [job]"), "{bad}: {err}");
    }
}

#[test]
fn a_job_without_pay_in_the_profile_says_which_key_to_set() {
    let profile = py::table(
        &"[job]\ncity = \"toronto\"\n[rent]\nmonthly = 3000\n[goals]\nmonthly_spending = 9000\n"
            .parse()
            .unwrap(),
    );
    let err = report(&facts(), &profile, &options()).unwrap_err();
    assert!(err.contains("income.employment"), "{err}");
}

#[test]
fn home_market_ignores_the_persons_own_job() {
    let market = Options {
        home: Some("market".into()),
        ..options()
    };
    let text = report(&facts(), &employed(), &market).unwrap();
    assert!(
        !text.contains("your job") && text.contains("**web senior:**"),
        "{text}"
    );
    assert!(
        line(&text, "| web senior, Toronto").contains("CA$200k"),
        "{text}"
    );
}

fn offer(pay: f64, city: &str) -> Options {
    Options {
        offer: Some(Offer {
            pay,
            city: city.into(),
            salary_only: false,
        }),
        ..options()
    }
}

#[test]
fn a_salary_figure_is_never_compared_with_total_pay() {
    let text = report(&facts(), &employed(), &options()).unwrap();
    let salary = text.split("## Salary only").nth(1).expect("no section");
    let salary = salary.split("##").next().unwrap();
    assert!(salary.contains("cannot be compared"), "{salary}");
    assert!(
        !salary.contains("more than") && !salary.contains("less than"),
        "{salary}"
    );
}

#[test]
fn one_offer_is_compared_with_your_job() {
    let text = report(&facts(), &employed(), &offer(252_500.0, "san-francisco")).unwrap();
    assert!(line(&text, "**offer:**").contains("your job"), "{text}");
    assert!(text.contains("## Break-even pay"), "{text}");
    assert!(
        !text.contains("https://example.com/sf") && !text.contains("Synthetic permit fact."),
        "careerbrew's rows are not used:\n{text}"
    );
    let permits = text
        .split("## Can you work there?")
        .nth(1)
        .expect("no section");
    assert!(
        permits.contains("Work permits were not checked; `careerbrew jobs market` has the facts."),
        "{text}"
    );
}

#[test]
fn one_offer_without_a_job_shows_the_city_alone() {
    for city in ["san-francisco", "toronto"] {
        let text = report(&facts(), &profile(), &offer(300_000.0, city)).unwrap();
        let head = line(&text, "**offer:**");
        assert!(head.contains("saves about"), "{head}");
        assert!(!text.contains("## Break-even pay"), "{text}");
    }
    let err = report(&facts(), &profile(), &offer(200_000.0, "paris")).unwrap_err();
    assert!(err.contains("paris") && err.contains("toronto"), "{err}");
}

/// A row of the person's own from careerbrew, in the home city and away.
fn with_private() -> Json {
    let rows: String = [("toronto", "mine-to"), ("san-francisco", "mine-sf")]
        .iter()
        .map(|(city, id)| {
            format!(
                "[[pay]]\nid = \"{id}\"\ncity = \"{city}\"\nrole = \"web\"\nlevel = \"senior\"\n\
                 company = \"acme\"\nprivate = true\nmid = 210000\nsource = \"s\"\nconfidence = \"verified\"\n"
            )
        })
        .collect();
    py::table(&format!("{FACTS}{rows}").parse().unwrap())
}

#[test]
fn a_private_permit_note_or_currency_never_shows_its_text() {
    let note = "[[permits]]\nid = \"mine-l1\"\ncountry = \"US\"\nprivate = true\n\
                fact = \"acme will move me\"\nsource = \"acme mail\"\nconfidence = \"verified\"\n";
    let data = py::table(&format!("{FACTS}{note}").parse().unwrap());
    let text = report(&data, &profile(), &options()).unwrap();
    assert!(text.contains("a permit note of your own"), "{text}");
    assert!(
        text.contains("A note with a public fact's id replaces it"),
        "{text}"
    );
    assert!(!text.contains("acme"), "{text}");

    let row = "[[pay]]\nid = \"mine-sf\"\ncity = \"san-francisco\"\nrole = \"web\"\nlevel = \"senior\"\n\
               private = true\nmid = 210000\ncurrency = \"CAD (acme)\"\n";
    let data = py::table(&format!("{FACTS}{row}").parse().unwrap());
    let err = report(&data, &profile(), &options()).unwrap_err();
    assert!(err.contains("of your own is in another currency"), "{err}");
    assert!(!err.contains("acme"), "{err}");
}

#[test]
fn a_private_row_is_marked_and_never_the_other_side() {
    let text = report(&with_private(), &profile(), &options()).unwrap();
    assert!(
        text.contains("\n| web senior, San Francisco, mid (your row yours-2) |"),
        "{text}"
    );
    assert!(!text.contains("acme") && !text.contains("mine-"), "{text}");
    let home = Options {
        home: Some("mine-to".into()),
        ..options()
    };
    let text = report(&with_private(), &profile(), &home).unwrap();
    assert!(!text.contains("acme") && !text.contains("mine-"), "{text}");
    assert!(!text.contains("## Same company"), "{text}");
    let err = report(
        &with_private(),
        &profile(),
        &Options {
            role: Some("astronaut".into()),
            ..options()
        },
    )
    .unwrap_err();
    assert!(!err.contains("mine-") && !err.contains("acme"), "{err}");
}

#[test]
fn a_row_in_another_currency_than_its_city_is_an_error() {
    let data = py::table(
        &FACTS
            .replace(
                "id = \"sf-web-senior\"",
                "id = \"sf-web-senior\"\ncurrency = \"CAD\"",
            )
            .parse()
            .unwrap(),
    );
    let err = report(&data, &profile(), &options()).unwrap_err();
    assert!(err.contains("CAD") && err.contains("USD"), "{err}");
}

#[test]
fn sources_cover_rent_health_and_the_tax_tables() {
    let data = py::table(
        &FACTS
            .replace(
                "health = 3627",
                "health = 3627\nrent_source = \"https://example.com/rent\"\nhealth_source = \"https://example.com/health\"",
            )
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    for source in [
        "- https://example.com/rent",
        "- https://example.com/health",
        "- https://www.irs.gov/taxtopics/tc751",
        "- https://www.canada.ca/en/revenue-agency/services/tax/individuals/tax-rates-brackets/current-year.html",
    ] {
        assert!(text.contains(source), "missing {source}:\n{text}");
    }
}

#[test]
fn the_report_says_whether_you_may_work_there() {
    let text = report(&facts(), &profile(), &options()).unwrap();
    let after = text
        .split("## Can you work there?")
        .nth(1)
        .expect("no section");
    assert!(after.contains("Synthetic permit fact."), "{after}");
    assert!(after.contains("not legal advice"), "{after}");
}

#[test]
fn company_rows_pair_by_company_and_never_join_the_market() {
    let opts = Options {
        role: Some("data".into()),
        ..options()
    };
    let text = report(&wide(), &profile(), &opts).unwrap();
    let total = line(&text, "- data senior. Same company in both cities:");
    assert!(
        total.contains("San Francisco saves more at 2 of 2"),
        "{total}"
    );
    let salary = line(
        &text,
        "- data senior, salary only. Same company in both cities:",
    );
    assert!(
        salary.contains("at 0 of 1") && salary.contains("less"),
        "{salary}"
    );
    assert!(!text.contains("**data senior"), "{text}");
}

#[test]
fn a_row_with_no_partner_at_home_is_listed_with_its_savings() {
    let data = py::table(
        &format!("{FACTS}[[pay]]\nid = \"sf-ml\"\ncity = \"san-francisco\"\nrole = \"ml\"\nlevel = \"senior\"\nsalary_only = true\nmid = 250000\nsource = \"s\"\nconfidence = \"estimate\"\n")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    let head = line(&text, "**ml senior (salary only):**");
    assert!(
        head.contains("no matching job at home") && head.contains("CA$"),
        "{head}"
    );
    let row = line(&text, "| ml senior, San Francisco, mid (salary only)");
    assert!(row.contains("no matching job at home"), "{row}");
}

/// The repository: the manifest is in its `engine/` folder.
fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

#[test]
fn a_company_row_only_at_home_is_shown_or_counted() {
    let data = py::table(
        &format!("{FACTS}[[pay]]\nid = \"to-solo\"\ncity = \"toronto\"\nrole = \"web\"\nlevel = \"senior\"\ncompany = \"solo\"\nmid = 210000\nsource = \"s\"\nconfidence = \"estimate\"\n")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &employed(), &options()).unwrap();
    assert!(text.contains("| web senior, solo, Toronto"), "{text}");
    let text = report(&data, &profile(), &options()).unwrap();
    assert!(text.contains("1 pay row(s) in Toronto left out"), "{text}");
}

#[test]
fn each_used_pay_row_says_how_sure_it_is() {
    let data = py::table(
        &FACTS
            .replace(
                "basis = \"recruiter\"",
                "basis = \"recruiter\"\nreports = 2\nnotes = \"Synthetic note.\"",
            )
            .replace("basis = \"postings\"", "basis = \"postings\"\nreports = 12")
            .parse()
            .unwrap(),
    );
    let text = report(&data, &profile(), &options()).unwrap();
    let sure = text
        .split("## How sure is the pay")
        .nth(1)
        .expect("no section");
    let sure = sure.split("\n## ").next().unwrap();
    let few = line(sure, "- web senior, San Francisco");
    for part in ["estimate", "2 report(s)", "small sample", "Synthetic note."] {
        assert!(few.contains(part), "missing {part}: {few}");
    }
    let many = line(sure, "- web senior, Toronto");
    assert!(
        many.contains("12 report(s)") && !many.contains("small sample"),
        "{many}"
    );
}

/// careerbrew's reply, synthetic, in `tests/fixtures/`.
fn reply_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/careerbrew-jobs-market.json")
}

/// A scratch user folder with a profile and a stub in place of careerbrew.
struct Stub(PathBuf);

impl Stub {
    fn new(name: &str, script: &str) -> Stub {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("cashcast-jobs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("profile.toml"),
            "province = \"ON\"\n[rent]\nmonthly = 3000\n[goals]\nmonthly_spending = 9000\n",
        )
        .unwrap();
        let program = dir.join("careerbrew");
        std::fs::write(&program, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        Stub(dir)
    }

    fn program(&self) -> PathBuf {
        self.0.join("careerbrew")
    }

    /// `jobs compare` as an agent with no consent: (exit, stdout, stderr).
    fn compare(&self, program: &Path, extra: &[&str]) -> (i32, String, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cashcast-engine"))
            .args(["cli", "jobs", "compare", "--fx", "1.4394"])
            .args(extra)
            .env("CASHCAST_ROOT", repo())
            .env_remove("CASHCAST_USER")
            .env("CASHCAST_HOME", &self.0)
            // Never this computer's HOME: a MoneyWiz database would be found there.
            .env("HOME", &self.0)
            .env("CASHCAST_PRIVATE", &self.0)
            .env("CASHCAST_CAREERBREW", program)
            .env("CASHCAST_AGENT", "1")
            .env("CASHCAST_AUTO_UPDATE", "0")
            .env("CASHCAST_POSTHOG_KEY", "")
            .env("CASHCAST_LIVE", "off")
            .output()
            .unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    }

    fn reports(&self) -> String {
        fn read(dir: &Path, all: &mut String) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    read(&path, all);
                } else {
                    all.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
                }
            }
        }
        let mut all = String::new();
        read(&self.0.join("out"), &mut all);
        all
    }
}

impl Drop for Stub {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn careerbrew_rows_reach_the_report_and_private_ones_without_their_free_text() {
    // Private rows come only when asked for, so the arguments are exact.
    let stub = Stub::new(
        "good",
        &format!(
            "[ \"$CAREERBREW_READER $*\" = \"cashcast jobs market --json --show\" ] || exit 64\ncat '{}'",
            reply_file().display()
        ),
    );
    let (code, out, err) = stub.compare(&stub.program(), &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("Report saved for the owner only"), "{out}");
    assert!(
        !out.contains("CANARY") && !err.contains("CANARY"),
        "{out}{err}"
    );
    let saved = stub.reports();
    assert!(
        !saved.contains("CANARY") && saved.contains("(your row)"),
        "{saved}"
    );
}

#[test]
fn a_reply_with_another_schema_names_both_versions() {
    let stub = Stub::new(
        "schema",
        "echo '{\"schema\":\"careerbrew.jobs-market/2\",\"pay\":[],\"permits\":[]}'",
    );
    let (code, _, err) = stub.compare(&stub.program(), &[]);
    assert_eq!(code, 2, "{err}");
    assert!(
        err.contains("careerbrew.jobs-market/2") && err.contains("careerbrew.jobs-market/1"),
        "{err}"
    );
}

#[test]
fn a_missing_or_failing_careerbrew_says_what_to_do() {
    let stub = Stub::new("broken", "echo CANARY-stderr >&2\nexit 2");
    let text = Stub::new("text", "echo not json");
    const INSTALL: &str = "github.com/fyodoriv/careerbrew";
    const SEE_WHY: &str = "Run `careerbrew jobs market` yourself to see why";
    for (program, why, says, never) in [
        (
            stub.0.join("nothing-here"),
            "was not found",
            INSTALL,
            SEE_WHY,
        ),
        (stub.program(), "exit 2", SEE_WHY, INSTALL),
        (text.program(), "did not print JSON", SEE_WHY, INSTALL),
    ] {
        let (code, out, err) = stub.compare(&program, &[]);
        assert_eq!(code, 2, "{why}: {err}");
        for part in [why, says, "--pay N --city C"] {
            assert!(err.contains(part), "missing {part}: {err}");
        }
        assert!(!err.contains(never), "{err}");
        assert!(!err.contains("CANARY") && out.is_empty(), "{out}{err}");
    }
    let (code, out, err) = stub.compare(
        &stub.program(),
        &["--pay", "250000", "--city", "san-francisco"],
    );
    assert_eq!(code, 0, "one offer needs no careerbrew: {err}");
    assert!(out.contains("Report saved"), "{out}");
}

#[test]
fn a_slow_careerbrew_is_stopped() {
    let stub = Stub::new("slow", "sleep 30");
    let start = std::time::Instant::now();
    let err = careerbrew::market(Some(stub.program()), Duration::from_millis(500)).unwrap_err();
    assert!(err.contains("did not answer"), "{err}");
    assert!(start.elapsed() < Duration::from_secs(10));
}

const JOB_TABLES: [&str; 4] = ["pay", "postings", "hiring", "permits"];

/// The job tables a data file holds at its top level.
fn job_tables(path: &Path, text: &str) -> Vec<&'static str> {
    let keys: Vec<String> = match path.extension().and_then(|e| e.to_str()) {
        Some("toml") => toml::from_str::<toml::Table>(text)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .keys()
            .cloned()
            .collect(),
        Some("json") => serde_json::from_str::<serde_json::Value>(text)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .as_object()
            .map(|o| o.keys().cloned().collect())
            .unwrap_or_default(),
        // No YAML parser here: a top-level key starts its line, or a flow map.
        Some("yaml" | "yml") => text
            .lines()
            .flat_map(|l| match l.strip_prefix('{') {
                Some(flow) => flow.split(',').collect(),
                None if l.starts_with([' ', '\t', '#', '-']) => Vec::new(),
                None => vec![l],
            })
            .filter_map(|l| l.split_once(':'))
            .map(|(k, _)| k.trim().trim_matches(['"', '\'']).to_string())
            .collect(),
        _ => Vec::new(),
    };
    JOB_TABLES
        .into_iter()
        .filter(|t| keys.iter().any(|k| k == t))
        .collect()
}

#[test]
fn a_job_table_is_found_in_any_form() {
    for (name, text) in [
        ("a.toml", "[[pay]]\nid = \"x\"\n"),
        ("a.toml", "pay = [{ id = \"x\" }]\n"),
        ("a.toml", "[pay.mine]\nmid = 1\n"),
        ("a.json", "{\"pay\": []}"),
        ("a.yaml", "pay:\n  - id: x\n"),
        ("a.yml", "{\"pay\": []}"),
    ] {
        assert_eq!(job_tables(Path::new(name), text), ["pay"], "{text}");
    }
    assert!(job_tables(Path::new("a.toml"), "[payroll]\npay = 1\n").is_empty());
}

// careerbrew owns job facts (decision 0021): no copy may return to cashcast.
#[test]
fn public_data_holds_no_job_facts() {
    fn walk(dir: &Path, checked: &mut usize) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, checked);
                continue;
            }
            let data = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ["toml", "json", "yaml", "yml"].contains(&e));
            if data {
                let text = std::fs::read_to_string(&path).unwrap();
                let found = job_tables(&path, &text);
                assert!(
                    found.is_empty(),
                    "{}: {found:?} belongs in careerbrew",
                    path.display()
                );
                *checked += 1;
            }
        }
    }
    let mut checked = 0;
    walk(&repo().join("knowledge"), &mut checked);
    assert!(checked > 5, "only {checked} data files");
}
