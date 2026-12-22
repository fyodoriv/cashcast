//! `bin/cashcast jobs`: compare a job in two cities. Yearly savings are pay,
//! less tax and payroll contributions, less living costs; retirement saving
//! counts as saved. Living costs come from `knowledge/data/city_costs.toml`,
//! pay and work permit facts from careerbrew (decision 0021), and the person's
//! own job from `[job]` in `profile.toml`. This module only does the
//! arithmetic and writes plain Markdown.

use crate::core::pyjson::Json;
use crate::strategy::py::{self, getf, gets, list as rows_of, obj};
use crate::strategy::tax::progressive;
use chrono::NaiveDate;
use std::sync::LazyLock;

const US_2026: &str = include_str!("../../knowledge/data/tax_us_2026.toml");
const CANADA_2026: &str = include_str!("../../knowledge/data/tax_ca_2026.toml");
/// The city every price and rent ratio compares with, and the default home.
const BASE_CITY: &str = "toronto";

fn parsed(text: &str) -> Json {
    text.parse()
        .map_or(Json::Obj(Vec::new()), |t| py::table(&t))
}

static US: LazyLock<Json> = LazyLock::new(|| parsed(US_2026));
static CANADA: LazyLock<Json> = LazyLock::new(|| parsed(CANADA_2026));

/// The inputs of `jobs compare`. Money is in CAD except `rent_away`, which is
/// in the other city's currency.
#[derive(Debug, Default, Clone)]
pub struct Options {
    pub role: Option<String>,
    pub level: Option<String>,
    pub home: Option<String>,
    pub rent: Option<f64>,
    pub spending: Option<f64>,
    pub rent_away: Option<f64>,
    pub fx: Option<f64>,
    pub joint: bool,
    /// One offer to compare instead of careerbrew's pay rows.
    pub offer: Option<Offer>,
}

/// `jobs compare --pay N --city C`: pay is a year, in that city's currency.
#[derive(Debug, Default, Clone)]
pub struct Offer {
    pub pay: f64,
    pub city: String,
    pub salary_only: bool,
}

/// One year of US federal, California, disability and payroll taxes, in USD.
#[derive(Debug, Clone, Copy)]
pub struct UsTax {
    pub federal: f64,
    pub california: f64,
    pub disability: f64,
    pub payroll: f64,
}

impl UsTax {
    pub fn total(&self) -> f64 {
        self.federal + self.california + self.disability + self.payroll
    }
}

fn retirement_401k(pay: f64) -> f64 {
    pay.min(getf(obj(&US, "retirement"), "limit_401k", 0.0))
}

/// US taxes on `pay` for one earner who saves the 401(k) limit.
pub fn us_tax(pay: f64, joint: bool) -> UsTax {
    let status = if joint { "joint" } else { "single" };
    let of = |table: &str, key: &str| getf(obj(&US, table), &format!("{key}_{status}"), 0.0);
    let wages = pay - retirement_401k(pay);

    let state = obj(&US, "california");
    let california = (progressive(
        (wages - of("california", "standard_deduction")).max(0.0),
        rows_of(state, status),
    ) - of("california", "personal_credit"))
    .max(0.0);
    // The extra tax on very high income has one threshold for every status.
    let extra = obj(&US, "california_bhst");
    let taxable = wages - of("california", "standard_deduction");
    let california = california
        + (taxable - getf(extra, "over", f64::INFINITY)).max(0.0) * getf(extra, "rate", 0.0);
    let disability = pay * getf(obj(&US, "california_sdi"), "rate", 0.0);

    let salt = obj(&US, "salt");
    let cap = (getf(salt, "cap", 0.0)
        - (wages - getf(salt, "phase_out_start", 0.0)).max(0.0)
            * getf(salt, "phase_out_rate", 0.0))
    .max(getf(salt, "floor", 0.0));
    // In the top bracket, itemized deductions shrink by 2/37 of the smaller of
    // themselves and the income above that bracket's line.
    let brackets = rows_of(obj(&US, "federal"), status);
    let top_line = brackets
        .iter()
        .filter_map(|b| py::num(b.get("up_to")))
        .fold(0.0, f64::max);
    let itemized = cap.min(california + disability);
    let itemized = itemized - 2.0 / 37.0 * itemized.min((wages - top_line).max(0.0));
    let deduction = of("federal", "standard_deduction").max(itemized);
    let regular = progressive((wages - deduction).max(0.0), brackets);

    // The alternative minimum tax allows neither deduction.
    let amt = obj(&US, "amt");
    let exemption = (of("amt", "exemption")
        - (wages - of("amt", "phase_out_start")).max(0.0) * getf(amt, "phase_out_rate", 0.0))
    .max(0.0);
    let base = (wages - exemption).max(0.0);
    let break_at = getf(amt, "rate_high_over", 0.0);
    let minimum = base.min(break_at) * getf(amt, "rate", 0.0)
        + (base - break_at).max(0.0) * getf(amt, "rate_high", 0.0);

    let fica = obj(&US, "payroll");
    let payroll = pay.min(getf(fica, "social_security_wage_base", 0.0))
        * getf(fica, "social_security_rate", 0.0)
        + pay * getf(fica, "medicare_rate", 0.0)
        + (pay - of("payroll", "medicare_extra_over")).max(0.0)
            * getf(fica, "medicare_extra_rate", 0.0);

    UsTax {
        federal: regular.max(minimum),
        california,
        disability,
        payroll,
    }
}

/// Canadian (income tax, payroll contributions) with a retirement deduction.
pub fn canada_tax(region: &str, pay: f64, retirement: f64) -> Option<(f64, f64)> {
    crate::relocation::tax::canada_deductions(region, pay, retirement)
}

fn rrsp(pay: f64) -> f64 {
    let limits = obj(&CANADA, "limits");
    (pay * getf(limits, "rrsp_rate", 0.0)).min(getf(limits, "rrsp_max", 0.0))
}

struct City {
    id: String,
    name: String,
    region: String,
    currency: String,
    prices: f64,
    rents: f64,
    health: f64,
    source: String,
    rent_source: String,
    health_source: String,
}

struct Pay {
    id: String,
    city: String,
    role: String,
    level: String,
    company: Option<String>,
    low: Option<f64>,
    mid: f64,
    high: Option<f64>,
    base_mid: Option<f64>,
    cash: Option<f64>,
    retirement: f64,
    current: bool,
    salary_only: bool,
    /// careerbrew marks a row from the person's own files.
    private: bool,
    currency: String,
    source: String,
    /// How sure careerbrew is of the row; empty for your job and an offer.
    confidence: String,
    notes: String,
    reports: Option<f64>,
}

impl Pay {
    fn read(r: &Json) -> Result<Pay, String> {
        let id = gets(r, "id", "");
        let num = |k: &str| py::num(r.get(k));
        let flag = |k: &str| r.get(k).is_some_and(Json::truthy);
        let text = |k: &str| match r.get(k) {
            Some(Json::Str(s)) => s.clone(),
            _ => String::new(),
        };
        let private = flag("private");
        // Errors are not behind the consent gate: they never name a private row.
        let named = if private { "of your own" } else { &id };
        Ok(Pay {
            mid: num("mid").ok_or_else(|| format!("pay row {named} needs `mid`"))?,
            city: text("city"),
            role: text("role"),
            level: text("level"),
            company: Some(text("company")).filter(|c| !c.is_empty()),
            low: num("low"),
            high: num("high"),
            base_mid: num("base_mid"),
            cash: None,
            retirement: 0.0,
            current: false,
            salary_only: flag("salary_only"),
            private,
            currency: text("currency"),
            source: text("source"),
            confidence: text("confidence"),
            notes: text("notes"),
            reports: num("reports"),
            id,
        })
    }

    /// The person's own job: `[job]`. Pay is `job.pay` when the take-home pay
    /// counts stock, else the salary in `income.employment`.
    fn own_job(profile: &Json) -> Result<Option<Pay>, String> {
        let Some(job) = profile.get("job").filter(|j| j.truthy()) else {
            return Ok(None);
        };
        let city = gets(job, "city", "");
        if city.is_empty() {
            return Err("[job] in profile.toml needs `city`, for example \"toronto\".".into());
        }
        let above_zero = |v: Option<&Json>| py::num(v).filter(|p| *p > 0.0);
        let total = above_zero(job.get("pay"));
        if total.is_none() && job.get("pay").is_some() {
            return Err(
                "`pay` in [job] must be a number above 0: your yearly pay before tax, with stock."
                    .into(),
            );
        }
        let pay = total
            .or_else(|| above_zero(obj(profile, "income").get("employment")))
            .ok_or("[job] is set, so set income.employment in profile.toml to your yearly pay before tax.")?;
        Ok(Some(Pay {
            id: "job".into(),
            city,
            role: gets(job, "role", ""),
            level: gets(job, "level", ""),
            company: None,
            low: None,
            mid: pay,
            high: None,
            base_mid: None,
            cash: py::num(job.get("cash_after_tax")),
            retirement: py::num(job.get("retirement")).unwrap_or(0.0),
            current: true,
            salary_only: false,
            private: false,
            currency: String::new(),
            source: String::new(),
            confidence: String::new(),
            notes: String::new(),
            reports: None,
        }))
    }

    fn offer(offer: &Offer, opts: &Options) -> Pay {
        Pay {
            id: "offer".into(),
            city: offer.city.clone(),
            role: opts.role.clone().unwrap_or_else(|| "offer".into()),
            level: opts.level.clone().unwrap_or_default(),
            company: None,
            low: None,
            mid: offer.pay,
            high: None,
            base_mid: None,
            cash: None,
            retirement: 0.0,
            current: false,
            salary_only: offer.salary_only,
            private: false,
            currency: String::new(),
            source: String::new(),
            confidence: String::new(),
            notes: String::new(),
            reports: None,
        }
    }

    /// The (name, pay) points to compute. A row with real pay has one.
    fn points(&self) -> Vec<(&'static str, f64)> {
        if self.cash.is_some() {
            return vec![("mid", self.mid)];
        }
        [
            ("low", self.low),
            ("mid", Some(self.mid)),
            ("high", self.high),
        ]
        .into_iter()
        .filter_map(|(name, pay)| pay.map(|p| (name, p)))
        .collect()
    }

    fn job(&self) -> String {
        let name = format!("{} {}", self.role, self.level);
        let name = match name.trim() {
            "" => "your job",
            name => name,
        };
        match &self.company {
            Some(c) => format!("{name}, {c}"),
            None => name.to_string(),
        }
    }

    fn pairs_with(&self, other: &Pay) -> bool {
        self.role == other.role && self.level == other.level && self.company == other.company
    }
}

fn read_cities(data: &Json) -> Vec<City> {
    rows_of(data, "cities")
        .iter()
        .map(|c| City {
            id: gets(c, "id", ""),
            name: gets(c, "name", ""),
            region: gets(c, "region", ""),
            currency: gets(c, "currency", "CAD"),
            prices: getf(c, "prices_ratio", 1.0),
            rents: getf(c, "rent_ratio", 1.0),
            health: getf(c, "health", 0.0),
            source: gets(c, "source", ""),
            rent_source: gets(c, "rent_source", ""),
            health_source: gets(c, "health_source", ""),
        })
        .collect()
}

/// Fewer reports than this make a pay figure a small sample.
const SMALL_SAMPLE: f64 = 5.0;

/// One year in one city, in the city's currency.
#[derive(Clone, Copy)]
struct Year {
    pay: f64,
    tax: f64,
    retirement: f64,
    cash: f64,
    living: f64,
    saved: f64,
    fx: f64,
}

impl Year {
    fn saved_cad(&self) -> f64 {
        self.saved * self.fx
    }
}

struct Budget<'a> {
    cities: Vec<City>,
    home_city: String,
    rent: f64,
    spending: f64,
    opts: &'a Options,
    fx: f64,
}

impl Budget<'_> {
    fn city(&self, id: &str) -> Result<&City, String> {
        self.cities
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| format!("no [[cities]] row for `{id}`"))
    }

    /// CAD per unit of the city's currency.
    fn rate(&self, city: &City) -> Result<f64, String> {
        match city.currency.as_str() {
            "CAD" => Ok(1.0),
            "USD" => Ok(self.fx),
            other => Err(format!("no exchange rate for {other} ({})", city.name)),
        }
    }

    /// Yearly living costs in the city's currency.
    fn living(&self, city: &City) -> Result<f64, String> {
        let fx = self.rate(city)?;
        if city.id == self.home_city {
            return Ok(12.0 * self.spending / fx);
        }
        let home = self.city(&self.home_city)?;
        let rent = match self.opts.rent_away {
            Some(r) => r,
            None => self.rent * city.rents / home.rents / fx,
        };
        let other = (self.spending - self.rent) * city.prices / home.prices / fx;
        Ok(12.0 * (rent + other) + city.health)
    }

    /// Tax and own retirement saving, from the model of the city's region.
    fn model(&self, city: &City, pay: f64) -> Result<(f64, f64), String> {
        if city.region == "US-CA" {
            return Ok((us_tax(pay, self.opts.joint).total(), retirement_401k(pay)));
        }
        let saving = rrsp(pay);
        let (tax, contributions) = canada_tax(&city.region, pay, saving)
            .ok_or_else(|| format!("no tax model for region {}", city.region))?;
        Ok((tax + contributions, saving))
    }

    /// `real` is (cash after tax, own retirement saving) from a pay stub.
    fn year(&self, city_id: &str, pay: f64, real: Option<(f64, f64)>) -> Result<Year, String> {
        let city = self.city(city_id)?;
        let (tax, retirement, cash) = match real {
            Some((cash, retirement)) => (pay - cash - retirement, retirement, cash),
            None => {
                let (tax, retirement) = self.model(city, pay)?;
                (tax, retirement, pay - tax - retirement)
            }
        };
        let living = self.living(city)?;
        Ok(Year {
            pay,
            tax,
            retirement,
            cash,
            living,
            saved: cash + retirement - living,
            fx: self.rate(city)?,
        })
    }

    fn of(&self, row: &Pay, pay: f64) -> Result<Year, String> {
        self.year(&row.city, pay, row.cash.map(|c| (c, row.retirement)))
    }

    /// The pay in `city_id` whose savings equal `target` CAD a year.
    fn break_even(&self, city_id: &str, target: f64) -> Result<f64, String> {
        let (mut low, mut high) = (0.0_f64, 20_000_000.0_f64);
        for _ in 0..60 {
            let mid = (low + high) / 2.0;
            if self.year(city_id, mid, None)?.saved_cad() < target {
                low = mid;
            } else {
                high = mid;
            }
        }
        Ok(high)
    }
}

fn symbol(currency: &str) -> &'static str {
    match currency {
        "USD" => "US$",
        _ => "CA$",
    }
}

fn thousands(currency: &str, amount: f64) -> String {
    let k = (amount / 1000.0).round();
    let sign = if k < 0.0 { "-" } else { "" };
    format!("{sign}{}{}k", symbol(currency), k.abs())
}

/// A city-currency amount, with CAD in brackets when the currency differs.
fn money(city: &City, fx: f64, amount: f64) -> String {
    let local = thousands(&city.currency, amount);
    if city.currency == "CAD" {
        local
    } else {
        format!("{local} ({})", thousands("CAD", amount * fx))
    }
}

fn unique<'a>(items: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut out: Vec<&str> = items.filter(|s| !s.is_empty()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// `wanted` must be on a row. The list in the error leaves private rows out.
fn known(
    what: &str,
    wanted: Option<&str>,
    pay: &[Pay],
    of: fn(&Pay) -> &str,
) -> Result<(), String> {
    match wanted {
        Some(w) if !pay.iter().any(|r| of(r) == w) => Err(format!(
            "no pay rows for {what} `{w}`. On file: {}.",
            unique(pay.iter().filter(|r| !r.private).map(of)).join(", ")
        )),
        _ => Ok(()),
    }
}

/// The earliest passed review date: of the city costs or of careerbrew's reply.
fn stale(data: &Json, today: NaiveDate) -> Option<String> {
    let by = [
        obj(data, "meta").get("review_by"),
        data.get("review_by"),
        obj(&US, "meta").get("review_by"),
    ]
    .into_iter()
    .flatten()
    .filter_map(|d| NaiveDate::parse_from_str(&d.py_str(), "%Y-%m-%d").ok())
    .min()?;
    (by < today).then(|| {
        format!("**These facts are stale:** their review date, {by}, has passed. Check them again before you rely on them.")
    })
}

/// The city costs with careerbrew's pay rows, permits and review date.
pub fn with_market(costs: Json, reply: &Json) -> Json {
    let mut table = match costs {
        Json::Obj(items) => items,
        _ => Vec::new(),
    };
    for key in ["pay", "permits", "review_by"] {
        if let Some(value) = reply.get(key) {
            table.push((key.to_string(), value.clone()));
        }
    }
    Json::Obj(table)
}

/// A row's computed points, by name.
type Points = Vec<(&'static str, Year)>;

/// The same point of the home row, else its middle. A row with real pay has
/// only a middle, so every point compares with it.
fn same(points: &[(&'static str, Year)], name: &str) -> Year {
    let at = |want: &str| points.iter().find(|(n, _)| *n == want).map(|(_, y)| *y);
    at(name).or_else(|| at("mid")).unwrap_or(points[0].1)
}

/// One compared row: the row, its computed points, and its home row if any.
struct Compared<'a> {
    row: &'a Pay,
    years: Points,
    home: Option<(&'a Pay, Points)>,
}

impl Compared<'_> {
    fn salary_only(&self) -> bool {
        self.row.salary_only || self.home.as_ref().is_some_and(|(h, _)| h.salary_only)
    }
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(f64::total_cmp);
    let n = values.len();
    (values[(n - 1) / 2] + values[n / 2]) / 2.0
}

/// "CA$12k more" or "CA$8k less".
fn more_or_less(cad: f64) -> String {
    let word = if cad < 0.0 { "less" } else { "more" };
    format!("{} {word}", thousands("CAD", cad.abs()))
}

fn answer(
    c: &Compared,
    home: &Pay,
    home_years: &[(&'static str, Year)],
    name: &str,
    home_name: &str,
) -> String {
    let diffs: Vec<f64> = c
        .years
        .iter()
        .map(|(point, y)| y.saved_cad() - same(home_years, point).saved_cad())
        .collect();
    let low = diffs.iter().copied().fold(f64::INFINITY, f64::min);
    let high = diffs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let mark = if c.row.salary_only || home.salary_only {
        " (salary only)"
    } else {
        ""
    };
    let head = format!("**{}{mark}:**", c.row.job());
    let (k_low, k_high) = (thousands("CAD", low.abs()), thousands("CAD", high.abs()));
    let span = |a: &str, b: &str| {
        if a == b {
            format!("about {a}")
        } else {
            format!("{a} to {b}")
        }
    };
    if low < 0.0 && high > 0.0 {
        format!(
            "{head} {name} or {home_name} can go either way: from {k_low} less to {k_high} more a year in {name}."
        )
    } else if low >= 0.0 {
        format!(
            "{head} {name} saves {} more a year than {home_name}.",
            span(&k_low, &k_high)
        )
    } else {
        format!(
            "{head} {home_name} saves {} more a year than {name}.",
            span(&k_high, &k_low)
        )
    }
}

/// The Markdown report of `jobs compare`. `Err` is a fix for the person.
pub fn compare(
    data: &Json,
    profile: &Json,
    opts: &Options,
    default_fx: f64,
    today: NaiveDate,
) -> Result<String, String> {
    let rent = opts
        .rent
        .or_else(|| py::num(obj(profile, "rent").get("monthly")))
        .ok_or("how much is your rent? Pass --rent AMOUNT (CAD a month) or set rent.monthly in profile.toml.")?;
    let spending = opts
        .spending
        .or_else(|| py::num(obj(profile, "goals").get("monthly_spending")))
        .ok_or("how much do you spend? Pass --spending AMOUNT (CAD a month, rent included) or set goals.monthly_spending in profile.toml.")?;
    if rent < 0.0 || spending < rent {
        return Err(
            "--spending is all monthly spending, rent included: it cannot be below --rent.".into(),
        );
    }
    let fx = opts.fx.unwrap_or(default_fx);
    if !(fx > 0.0 && fx.is_finite()) {
        return Err("--fx is CAD per USD and must be above 0.".into());
    }
    // `--home market` leaves the person's own job out altogether.
    let market = opts.home.as_deref() == Some("market");
    let cities = read_cities(data);
    let city_ids = cities
        .iter()
        .map(|c| c.id.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    let on_file = |id: &str| cities.iter().any(|c| c.id == id);
    let mut pay = match &opts.offer {
        Some(offer) if !on_file(&offer.city) => {
            return Err(format!(
                "no living costs for city `{}`. On file: {city_ids}.",
                offer.city
            ));
        }
        Some(offer) => vec![Pay::offer(offer, opts)],
        None => rows_of(data, "pay")
            .iter()
            .map(Pay::read)
            .collect::<Result<Vec<_>, _>>()?,
    };
    // A private row's free text can name an employer, and no output may hold
    // that. The report numbers those rows in careerbrew's order instead.
    let mut home_id = opts.home.clone();
    for (n, row) in pay.iter_mut().filter(|r| r.private).enumerate() {
        let id = format!("yours-{}", n + 1);
        if home_id.as_deref() == Some(row.id.as_str()) {
            home_id = Some(id.clone());
        }
        row.id = id;
        row.company = None;
        row.notes = String::new();
        row.source = "your own row in careerbrew".into();
    }
    let count = pay.len();
    pay.retain(|r| on_file(&r.city));
    let left_out = count - pay.len();
    for row in &pay {
        let city = cities.iter().find(|c| c.id == row.city);
        if let Some(city) = city.filter(|c| !row.currency.is_empty() && c.currency != row.currency)
        {
            let (named, theirs) = match row.private {
                true => ("of your own", "another currency"),
                false => (row.id.as_str(), row.currency.as_str()),
            };
            return Err(format!(
                "pay row {named} is in {theirs}, but {} uses {}.",
                city.name, city.currency
            ));
        }
    }
    known("role", opts.role.as_deref(), &pay, |r| &r.role)?;
    known("level", opts.level.as_deref(), &pay, |r| &r.level)?;
    let own = match market {
        true => None,
        false => Pay::own_job(profile)?,
    };
    if let Some(job) = own.as_ref().filter(|j| !on_file(&j.city)) {
        return Err(format!(
            "[job] city `{}` has no living costs. On file: {city_ids}.",
            job.city
        ));
    }

    let chosen = match &home_id {
        Some(_) if market => None,
        Some(id) => Some(pay.iter().find(|r| r.id == *id).ok_or_else(|| {
            format!("no pay row has the id `{id}`. See `careerbrew jobs market`.")
        })?),
        None => own.as_ref(),
    };
    let budget = Budget {
        cities,
        home_city: chosen.map_or(BASE_CITY.to_string(), |r| r.city.clone()),
        rent,
        spending,
        opts,
        fx,
    };
    let wanted = |r: &&Pay| {
        opts.role.as_ref().is_none_or(|w| *w == r.role)
            && opts.level.as_ref().is_none_or(|w| *w == r.level)
    };
    let at_home = |r: &&Pay| r.city == budget.home_city;
    // A private row is never the other side of a comparison.
    let company_home = |r: &Pay| {
        pay.iter().filter(at_home).find(|h| {
            h.id != r.id && !r.private && !h.private && h.company.is_some() && h.pairs_with(r)
        })
    };

    // Company rows with a partner at home get their own section.
    let mut pairs: Vec<(&Pay, Year, &Pay, Year)> = Vec::new();
    for row in pay.iter().filter(wanted).filter(|r| !at_home(r)) {
        if let Some(home) = company_home(row) {
            pairs.push((
                home,
                budget.of(home, home.mid)?,
                row,
                budget.of(row, row.mid)?,
            ));
        }
    }

    let mut compared = Vec::new();
    for row in pay.iter().filter(wanted) {
        let paired = pairs
            .iter()
            .any(|(home, _, away, _)| home.id == row.id || away.id == row.id);
        if chosen.is_some_and(|h| h.id == row.id) || paired {
            continue;
        }
        // With no job of the person's own, home-city rows are only the other side.
        if opts.offer.is_none() && chosen.is_none() && at_home(&row) {
            continue;
        }
        let home = chosen.or_else(|| {
            pay.iter()
                .filter(at_home)
                .find(|h| !h.private && h.id != row.id && h.pairs_with(row))
        });
        let computed = |r: &Pay| -> Result<Points, String> {
            r.points()
                .into_iter()
                .map(|(name, amount)| Ok((name, budget.of(r, amount)?)))
                .collect()
        };
        let years = computed(row)?;
        let home = match home {
            Some(h) => Some((h, computed(h)?)),
            None => None,
        };
        compared.push(Compared { row, years, home });
    }

    let city_name = |id: &str| budget.city(id).map(|c| c.name.clone());
    let home_name = |h: &Pay| -> Result<String, String> {
        Ok(if h.current {
            "your job".to_string()
        } else {
            city_name(&h.city)?
        })
    };
    let row_name = |r: &Pay| -> Result<String, String> {
        let twins = compared
            .iter()
            .filter(|c| c.row.city == r.city && c.row.pairs_with(r))
            .count();
        let city = city_name(&r.city)?;
        Ok(if twins > 1 || chosen.is_some_and(|h| h.city == r.city) {
            format!("{city} ({})", r.id)
        } else {
            city
        })
    };

    let mut out = vec![
        "# Jobs: what you would save in a year".to_string(),
        String::new(),
    ];
    if let Some(note) = stale(data, today) {
        out.extend([note, String::new()]);
    }
    for c in &compared {
        match &c.home {
            Some((home, years)) => {
                out.push(answer(c, home, years, &row_name(c.row)?, &home_name(home)?))
            }
            None => {
                let mid = c
                    .years
                    .iter()
                    .find(|(n, _)| *n == "mid")
                    .map_or(0.0, |(_, y)| y.saved_cad());
                let verb = if mid < 0.0 {
                    "falls short by about"
                } else {
                    "saves about"
                };
                out.push(format!(
                    "**{}{}:** {} {verb} {} a year; no matching job at home.",
                    c.row.job(),
                    if c.row.salary_only {
                        " (salary only)"
                    } else {
                        ""
                    },
                    row_name(c.row)?,
                    thousands("CAD", mid.abs())
                ));
            }
        }
        out.push(String::new());
    }
    if compared.iter().any(|c| c.home.is_none()) {
        out.extend([
            "To compare with your own job, add a [job] table to profile.toml.".to_string(),
            String::new(),
        ]);
    }

    let used: Vec<&Pay> = compared
        .iter()
        .flat_map(|c| [Some(c.row), c.home.as_ref().map(|(h, _)| *h)])
        .flatten()
        .chain(pairs.iter().flat_map(|(h, _, r, _)| [*h, *r]))
        .collect();

    if !compared.is_empty() {
        out.extend([
            "| Job | Pay | Tax | Retirement | Cash after tax | Living costs | Saved | Compared with home |".to_string(),
            "|---|---|---|---|---|---|---|---|".to_string(),
        ]);
    }
    let line =
        |row: &Pay, point: Option<&str>, y: Year, home: Option<Year>| -> Result<String, String> {
            let city = budget.city(&row.city)?;
            let mut label = format!("{}, {}", row.job(), city.name);
            if let Some(p) = point {
                label += &format!(", {p}");
            }
            if row.cash.is_some() {
                label += " (your pay)";
            }
            if row.private {
                label += &format!(" (your row {})", row.id);
            }
            if row.salary_only {
                label += " (salary only)";
            }
            let m = |amount: f64| money(city, y.fx, amount);
            let diff = match home {
                Some(h) => m((y.saved_cad() - h.saved_cad()) / y.fx),
                None => "no matching job at home".to_string(),
            };
            Ok(format!(
                "| {label} | {} | {} | {} | {} | {} | {} | {diff} |",
                m(y.pay),
                m(y.tax),
                m(y.retirement),
                m(y.cash),
                m(y.living),
                m(y.saved)
            ))
        };
    let mut shown: Vec<&str> = Vec::new();
    for c in &compared {
        if let Some((home, years)) = &c.home
            && !shown.contains(&home.id.as_str())
        {
            shown.push(&home.id);
            for (name, year) in years {
                let point = (years.len() > 1).then_some(*name);
                out.push(line(home, point, *year, Some(*year))?);
            }
        }
        for (name, year) in &c.years {
            let home = c.home.as_ref().map(|(_, years)| same(years, name));
            out.push(line(c.row, Some(name), *year, home)?);
        }
    }

    if !pairs.is_empty() {
        out.extend([
            String::new(),
            "## Same company in both cities".to_string(),
            String::new(),
            "| Job | Home pay | Home saved | Away city | Away pay | Away saved | Away less home |"
                .to_string(),
            "|---|---|---|---|---|---|---|".to_string(),
        ]);
        for (home, hy, row, y) in &pairs {
            let (from, to) = (budget.city(&home.city)?, budget.city(&row.city)?);
            out.push(format!(
                "| {}{} | {} | {} | {} | {} | {} | {} |",
                row.job(),
                if home.salary_only || row.salary_only {
                    " (salary only)"
                } else {
                    ""
                },
                money(from, hy.fx, hy.pay),
                money(from, hy.fx, hy.saved),
                to.name,
                money(to, y.fx, y.pay),
                money(to, y.fx, y.saved),
                thousands("CAD", y.saved_cad() - hy.saved_cad())
            ));
        }
        out.push(String::new());
        // Salary-only and total-pay pairs never share a line.
        fn group<'a>(home: &Pay, row: &'a Pay) -> (&'a str, &'a str, &'a str, bool) {
            let salary_only = home.salary_only || row.salary_only;
            (&row.role, &row.level, &row.city, salary_only)
        }
        let mut groups = Vec::new();
        for (home, _, row, _) in &pairs {
            if !groups.contains(&group(home, row)) {
                groups.push(group(home, row));
            }
        }
        for key in groups {
            let mut diffs: Vec<f64> = pairs
                .iter()
                .filter(|(home, _, row, _)| group(home, row) == key)
                .map(|(_, hy, _, y)| y.saved_cad() - hy.saved_cad())
                .collect();
            let wins = diffs.iter().filter(|d| **d > 0.0).count();
            let n = diffs.len();
            let (role, level, city, salary_only) = key;
            out.push(format!(
                "- {role} {level}{}. Same company in both cities: {} saves more at {wins} of {n}; the middle difference is {}.",
                if salary_only { ", salary only" } else { "" },
                city_name(city)?,
                more_or_less(median(&mut diffs))
            ));
        }
    }

    let mut even = Vec::new();
    let mut salary = Vec::new();
    for c in &compared {
        let Some((home, years)) = &c.home else {
            continue;
        };
        let year = same(years, "mid");
        let city = budget.city(&c.row.city)?;
        let fx = budget.rate(city)?;
        let at = budget.break_even(&c.row.city, year.saved_cad())?;
        even.push(format!(
            "- {}, {}: {} saves as much as {} ({}).",
            c.row.job(),
            row_name(c.row)?,
            money(city, fx, at),
            home_name(home)?,
            money(budget.city(&home.city)?, year.fx, year.pay)
        ));
        if let Some(base) = c.row.base_mid.filter(|_| !c.salary_only()) {
            let y = budget.year(&c.row.city, base, None)?;
            let than = match home.base_mid {
                Some(b) => {
                    let home_base = budget.year(&home.city, b, None)?;
                    format!(
                        ", {} than {}.",
                        more_or_less(y.saved_cad() - home_base.saved_cad()),
                        home_name(home)?
                    )
                }
                None => format!(
                    ". There is no salary figure for {}, so the two cannot be compared.",
                    home_name(home)?
                ),
            };
            salary.push(format!(
                "- {}, {}: at {} salary you save {}{than}",
                c.row.job(),
                row_name(c.row)?,
                money(city, fx, base),
                money(city, fx, y.saved),
            ));
        }
    }
    if !even.is_empty() {
        out.extend([
            String::new(),
            "## Break-even pay".to_string(),
            String::new(),
        ]);
        out.extend(even);
    }
    if !salary.is_empty() {
        out.extend([
            String::new(),
            "## Salary only (no bonus or stock)".to_string(),
            String::new(),
        ]);
        out.extend(salary);
    }

    let mut sure: Vec<String> = Vec::new();
    let mut listed: Vec<&str> = Vec::new();
    for row in used.iter().filter(|r| !r.confidence.is_empty()) {
        if listed.contains(&row.id.as_str()) {
            continue;
        }
        listed.push(&row.id);
        let count = match row.reports {
            Some(n) if n < SMALL_SAMPLE => format!("{n:.0} report(s), a small sample"),
            Some(n) => format!("{n:.0} report(s)"),
            None => "number of reports not given".to_string(),
        };
        sure.push(format!(
            "- {}, {}{} (`{}`): {}, {count}. {}",
            row.job(),
            budget.city(&row.city)?.name,
            if row.private { " (your row)" } else { "" },
            row.id,
            row.confidence,
            row.notes
        ));
    }
    if !sure.is_empty() {
        out.extend([
            String::new(),
            "## How sure is the pay".to_string(),
            String::new(),
        ]);
        out.extend(sure.iter().map(|line| line.trim_end().to_string()));
    }

    let filing = if opts.joint {
        "joint, one earner"
    } else {
        "single"
    };
    let rent_away = match opts.rent_away {
        Some(r) => format!("Rent away from home: {r:.0} a month in that city's currency."),
        None => "Rent away from home is your rent scaled by the city's rent ratio.".to_string(),
    };
    out.extend([
        String::new(),
        "## Assumptions".to_string(),
        String::new(),
        format!("- Your budget: rent CA${rent:.0} and all spending CA${spending:.0} a month, in {}.", city_name(&budget.home_city)?),
        format!("- {rent_away} Other spending follows the city's price ratio, plus its health cost."),
        format!("- {fx:.4} CAD per USD."),
        format!("- Tax year 2026, filing {filing}, no dependants. Retirement saving is the 401(k) limit in the US, the RRSP limit in Canada, and counts as saved."),
        "- Canada pays what the Relocation view computes. The US model is federal and California tax, the alternative minimum tax, disability insurance and payroll.".to_string(),
        "- Not counted: moving costs, stock you lose on leaving, tax on leaving Canada, children.".to_string(),
    ]);
    if used.iter().any(|r| r.cash.is_some()) {
        out.push(
            "- Your job uses your take-home pay from [job]; the tax model is skipped for it."
                .to_string(),
        );
    }
    let unmatched = pay
        .iter()
        .filter(wanted)
        .filter(at_home)
        .filter(|r| !used.iter().any(|u| u.id == r.id))
        .count();
    if unmatched > 0 {
        out.push(format!(
            "- {unmatched} pay row(s) in {} left out: nothing to compare them with.",
            city_name(&budget.home_city)?
        ));
    }
    if left_out > 0 {
        out.push(format!(
            "- {left_out} pay row(s) left out: no living costs for their city."
        ));
    }
    if used.iter().any(|r| r.salary_only) {
        out.push("- \"Salary only\" rows leave out bonus and stock.".to_string());
    }

    let shown_cities: Vec<&City> = used
        .iter()
        .filter_map(|r| budget.cities.iter().find(|c| c.id == r.city))
        .collect();
    let us_shown = shown_cities.iter().any(|c| c.region == "US-CA");
    let canada_model = used
        .iter()
        .any(|r| r.cash.is_none() && budget.city(&r.city).is_ok_and(|c| c.region != "US-CA"));
    let tax_sources = [(us_shown, &US), (canada_model, &CANADA)]
        .into_iter()
        .filter(|(wanted, _)| *wanted)
        .flat_map(|(_, table)| rows_of(obj(table, "meta"), "sources"))
        .map(Json::py_str)
        .collect::<Vec<_>>();
    let mut sources: Vec<&str> = Vec::new();
    for source in used
        .iter()
        .map(|r| r.source.as_str())
        .chain(
            shown_cities
                .iter()
                .flat_map(|c| [&c.source, &c.rent_source, &c.health_source].map(String::as_str)),
        )
        .chain(tax_sources.iter().map(String::as_str))
    {
        if !source.is_empty() && !sources.contains(&source) {
            sources.push(source);
        }
    }

    let away = used
        .iter()
        .filter(|r| r.city != budget.home_city)
        .filter_map(|r| budget.cities.iter().find(|c| c.id == r.city));
    let countries = unique(away.map(|c| {
        if c.region.starts_with("US") {
            "US"
        } else {
            "CA"
        }
    }));
    let permits: Vec<String> = rows_of(data, "permits")
        .iter()
        .filter(|p| opts.offer.is_none() && countries.contains(&gets(p, "country", "").as_str()))
        .map(fact_line)
        .collect();
    if !permits.is_empty() {
        out.extend([
            String::new(),
            "## Can you work there?".to_string(),
            String::new(),
        ]);
        out.extend(permits);
        out.extend([String::new(), "This is not legal advice.".to_string()]);
    } else if opts.offer.is_some() && countries.contains(&"US") {
        // An offer is compared without careerbrew, so it has no permit facts.
        out.extend([
            String::new(),
            "## Can you work there?".to_string(),
            String::new(),
            "Work permits were not checked; `careerbrew jobs market` has the facts.".to_string(),
        ]);
    }

    out.extend([String::new(), "## Sources".to_string(), String::new()]);
    out.extend(sources.iter().map(|s| format!("- {s}")));
    Ok(out.join("\n"))
}

/// One permit fact with its confidence and source. A private one is free text
/// that can name an employer, so the report only says that it exists.
fn fact_line(r: &Json) -> String {
    if r.get("private").is_some_and(Json::truthy) {
        return "- You have a permit note of your own in careerbrew's `jobs/market.yaml`. \
                A note with a public fact's id replaces it."
            .into();
    }
    format!(
        "- {} ({}: {})",
        gets(r, "fact", ""),
        gets(r, "confidence", ""),
        gets(r, "source", "")
    )
}
