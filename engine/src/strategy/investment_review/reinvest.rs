//! Each pass can reduce the amount under review. No pass can release a hold.
use super::{Json, Position, clean, dollars, getf, gets, list, money, num};
use chrono::{Datelike, Months, NaiveDate};

pub(super) fn costs_verified(policy: &Json, day: NaiveDate) -> bool {
    num(policy.get("incremental_sale_cost")).is_some_and(|v| v >= 0. && v.is_finite())
        && gets(policy, "cost_checked_on", "") == day.to_string()
        && policy
            .get("sale_advantage_verified")
            .is_some_and(Json::truthy)
}

pub(super) fn spare(
    cash: Option<f64>,
    low: Option<f64>,
    floor: Option<f64>,
    policy: &Json,
    day: NaiveDate,
) -> Option<f64> {
    let verified = gets(policy, "cash_checked_on", "")
        .parse::<NaiveDate>()
        .ok()?;
    if verified != day || !policy.get("family_funded").is_some_and(Json::truthy) {
        return None;
    }
    let protected = num(policy.get("protected_in_cash"))?;
    let committed = num(policy.get("committed_in_cash"))?;
    let confirmed = num(policy.get("free_cash"))?;
    if policy.get("staging_start").is_some() {
        dates(gets(policy, "staging_start", "").parse().ok()?)?;
        let pool = num(policy.get("staging_total"))?;
        let paid = num(policy.get("staging_paid"))?;
        if pool <= 0. || paid < 0. || paid > pool || committed + 0.00001 < pool - paid {
            return None;
        }
    }
    let reserve = floor?;
    if [protected, committed, confirmed, reserve]
        .iter()
        .any(|n| !n.is_finite() || *n < 0.)
    {
        return None;
    }
    Some(
        (cash?.min(low?) - reserve - protected - committed)
            .max(0.)
            .min(confirmed),
    )
}

fn dates(start: NaiveDate) -> Option<[NaiveDate; 3]> {
    Some([
        start,
        start.checked_add_months(Months::new(1))?,
        start.checked_add_months(Months::new(2))?,
    ])
}

fn dilution(total: f64, held: f64, share: f64) -> Option<(f64, f64)> {
    if !(share > 0. && share < 1. && held > share * total && held <= total) {
        return None;
    }
    Some((held / share - total, held - total * share))
}

fn delay(amount: f64, movement: f64, annual_yield: f64, extra_fees: f64) -> f64 {
    // One third misses both months, another misses the second month.
    amount * (movement / 2. - annual_yield / 12.) + extra_fees
}

pub(super) struct Review<'a> {
    pub policy: &'a Json,
    pub rows: &'a [Position],
    pub day: NaiveDate,
    pub cash: Option<f64>,
    pub low: Option<f64>,
    pub floor: Option<f64>,
    pub scenario: f64,
    pub blocked: bool,
}

impl Review<'_> {
    pub fn render(&self) -> String {
        let Self {
            policy,
            rows,
            day,
            cash,
            low,
            floor,
            scenario,
            blocked,
        } = *self;
        let raw = spare(cash, low, floor, policy, day);
        let liquid = if blocked { 0. } else { raw.unwrap_or_default() };
        let mut md = format!(
            "\n## 1. Liquidity and upcoming expenses\n\nKeep enough cash accessible for bills, emergencies, family expenses and any near-term housing costs. Use new pay, refunds and cash distributions to fill those gaps first. Leave distributions from registered investments inside their accounts.\n\n|Cash available to invest|Amount|\n|---|---:|\n|Verified surplus after commitments|{}|\n|Amount that passes the cash checks|{}|\n",
            dollars(raw),
            money(liquid)
        );
        if raw.is_none() {
            md += "\nCashcast cannot confirm how much you can spare today. A dash means the amount is unknown. Exclude pending purchases, reinvested distributions and proceeds that have yet to settle.\n";
        }
        let own: Vec<_> = rows.iter().filter(|p| !p.excluded).collect();
        let priced = own.iter().filter_map(|p| p.value).sum::<f64>();
        let complete = !own.is_empty() && own.iter().all(|p| p.value.is_some()) && priced > 0.;
        let quarter = NaiveDate::from_ymd_opt(day.year(), day.month0() / 3 * 3 + 1, 1).unwrap();
        let next = quarter.checked_add_months(Months::new(3)).unwrap_or(day);
        let risk = if complete { liquid } else { 0. };
        md += &format!(
            "\n## 2. Portfolio risk and diversification\n\nKeep your diversified long-term investments. Direct future savings toward areas where you have less exposure. Selling everything at once could trigger taxes, trading costs and time out of the market.\n\nAfter checking cash and prices, Cashcast has identified {} for potential purchases. Review the mix again by {next}, or sooner if your pay, parental leave or home-buying plans change.\n",
            money(risk)
        );
        let mut alternatives = String::new();
        md += "\n### How much could you lose?\n\n|Exposure|Direct value|Priced share|Illustrative decline|Portfolio impact|\n|---|---:|---:|---:|---:|\n";
        for rule in list(policy, "stress") {
            let symbols = super::names(rule, "symbols");
            let held: f64 = own
                .iter()
                .filter(|p| symbols.contains(&p.symbol))
                .filter_map(|p| p.value)
                .sum();
            let share = getf(rule, "illustrative_share", 0.);
            if complete && let Some((add, rotate)) = dilution(priced, held, share) {
                alternatives += &format!(
                    "\nHow much would it take to reduce the share held in {} to {:.1}%? If prices stayed flat, you could invest {} of new savings elsewhere or move {} out of this holding into other investments. Moving the same holding between accounts would leave your exposure unchanged.\n\nThis example excludes taxes and fees. You have yet to choose a target percentage.\n",
                    clean(&gets(rule, "label", "Group")),
                    share * 100.,
                    money(add),
                    money(rotate)
                );
            }
            let shock = getf(rule, "fall", 0.);
            if !(0. < shock && shock <= 1.) || priced <= 0. {
                continue;
            }
            md += &format!(
                "|{}|{}|{:.1}%|{:.0}%|{}|\n",
                clean(&gets(rule, "label", "Group")),
                money(held),
                100. * held / priced,
                100. * shock,
                money(-held * shock)
            );
        }
        md += &alternatives;
        md += "\nEach row shows what you could lose if that group fell while everything else stayed flat. Read each row separately. Funds can hold some of the same investments, so adding the losses could count the same risk twice.\n";
        md += &format!(
            "\n{}\n",
            clean(&gets(
                policy,
                "allocation_rule",
                "Use new long-term money to address underweights before selling."
            ))
        );
        md += "\n### Four ways to change your investments\n\n|Choice|When it makes sense|What you give up|\n|---|---|---|\n|Keep your holdings|Wait while you verify prices and costs.|You avoid selling costs, but a few holdings still drive much of your risk.|\n|Invest new savings elsewhere|Use money left over after bills and savings goals.|It takes longer to change the mix. Currency conversion and trading fees may apply.|\n|Sell part of a holding|Consider this if new savings alone cannot bring risk within your limits by the next review.|Selling now reduces risk sooner. Selling gradually spreads out the timing. Compare taxes and fees for both.|\n|Rebuild the portfolio|Consider a full replacement only if smaller changes cannot meet your goals and the benefits justify the cost.|You could realize taxable gains, pay trading costs, miss market gains or lose plan benefits.|\n";
        if !list(policy, "sleeves").is_empty() {
            md += "\n### What to do in each account\n\n|Account group|Model value|What to do next|\n|---|---:|---|\n";
        }
        for sleeve in list(policy, "sleeves") {
            let names = super::names(sleeve, "accounts");
            let group: Vec<_> = own.iter().filter(|p| names.contains(&p.account)).collect();
            if group.is_empty() {
                continue;
            }
            let value: Option<f64> = group.iter().map(|p| p.value).sum();
            md += &format!(
                "|{}|{}|{}|\n",
                clean(&gets(sleeve, "label", "Account")),
                dollars(value),
                clean(&gets(sleeve, "action", "Review allocation"))
            );
        }
        let costs = num(policy.get("incremental_sale_cost")).filter(|n| *n >= 0.);
        let comparable = costs_verified(policy, day);
        let switch = if comparable && complete && !blocked {
            (scenario - risk).max(0.)
        } else {
            0.
        };
        md += &format!(
            "\n## 3. Tax and timing\n\nThe figures below assume you put all eligible cash toward the RRSP first. The second row covers only the amount you would still need after using that cash.\n\n|Possible funding source|Amount to consider today|\n|---|---:|\n|New savings|{}|\n|Proceeds from selling investments|{}|\n",
            money(risk),
            money(switch)
        );
        if scenario > 0. {
            md += &format!(
                "\nIf you can save {} from pay before the deadline, you can claim the same RRSP deduction without selling anything. If you fall short, compare selling just enough to cover the gap with carrying unused room forward.\n\nA raise could make the deduction more valuable later. If the tax rate on the full deduction rose by five percentage points, you could save another {}. Waiting also delays your tax savings. Check next year’s income, contribution room and payroll before you decide.\n",
                money(scenario),
                money(scenario * 0.05)
            );
            if comparable {
                md += &format!(
                    "\nSelling would cost about {} in taxes, fees and the difference between buying and selling prices. Deduct that amount only when comparing the sale option.\n",
                    dollars(costs)
                );
            } else {
                md += "\nWait to sell until you know the tax, trading fees and difference between the quoted price and what you can receive. Assume no immediate tax savings from a loss until you verify the purchase cost, ownership and any replacement purchases.\n";
            }
        }
        md += "\nIf you plan to buy your first home, check your FHSA eligibility and room. Keep money you will soon need for a down payment in stable, accessible savings. Preserve your TFSA for expenses that could come up sooner.\n";
        md += "\n### Should you invest all at once?\n\nOnce you have money you can leave invested for years, investing it all at once gives it more time to grow. If an early drop might make you sell, consider three equal purchases a month apart. Set the dates in advance so market swings do not dictate when you buy.\n";
        let example = if scenario > 0. { scenario } else { 1000. };
        md += &format!(
            "\nSuppose you have {} ready to invest. If prices rise 6% over two months, buying everything today puts you about {} ahead. If prices fall 6%, spreading the purchases over three dates puts you about {} ahead.\n\nThis example assumes prices move steadily, idle cash earns 3% a year after tax and the extra purchases cost nothing. Any extra fees reduce the advantage of buying gradually.\n",
            money(example),
            money(delay(example, 0.06, 0.03, 0.)),
            money(-delay(example, -0.06, 0.03, 0.))
        );
        if let Some([a, b, c]) = gets(policy, "staging_start", "")
            .parse()
            .ok()
            .and_then(dates)
        {
            md += &format!(
                "\nReview your purchases on {a}, {b} and {c}. Compare completed and pending orders with the original amount. If a check fails, pause and keep the original dates. Skip any automatic catch-up purchases.\n"
            );
        } else if policy.get("staging_start").is_some() {
            md += "\nThe purchase date is invalid. Pause until you can confirm the original schedule.\n";
        } else {
            md += "\nYou have no scheduled purchases. If you choose monthly purchases, set a start date and reserve the full amount so you cannot spend it twice.\n";
        }
        md
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pyjson::loads;
    #[test]
    fn reinvest_caps_at_the_lower_balance_and_expires() {
        let policy = loads(r#"{"family_funded":true,"cash_checked_on":"2026-11-12","protected_in_cash":75,"committed_in_cash":20,"free_cash":90}"#).unwrap();
        let day = "2026-11-12".parse().unwrap();
        let check = |low, day| spare(Some(400.), low, Some(100.), &policy, day);
        assert_eq!(check(Some(210.), day), Some(15.));
        assert_eq!(check(Some(500.), day), Some(90.));
        assert_eq!(check(Some(99.), day), Some(0.));
        assert_eq!(check(None, day), None);
        assert_eq!(check(Some(400.), day.succ_opt().unwrap()), None);
        assert!(!costs_verified(&policy, day));
    }
    #[test]
    fn reinvest_keeps_unspent_instalments_reserved() {
        let policy = loads(r#"{"family_funded":true,"cash_checked_on":"2026-11-12","protected_in_cash":0,"committed_in_cash":100,"free_cash":500,"staging_start":"2026-10-31","staging_total":300,"staging_paid":100}"#).unwrap();
        let day = "2026-11-12".parse().unwrap();
        assert_eq!(
            spare(Some(800.), Some(800.), Some(100.), &policy, day),
            None
        );
    }

    #[test]
    fn reinvest_compares_new_money_and_rotation() {
        assert_eq!(dilution(1000., 400., 0.25), Some((600., 150.)));
        assert_eq!(dilution(1000., 200., 0.25), None);
        assert_eq!(dilution(1000., 400., 0.), None);
    }

    #[test]
    fn reinvest_fixed_dates_and_cost_of_waiting() {
        let start = "2027-01-31".parse().unwrap();
        assert_eq!(
            dates(start).unwrap().map(|d| d.to_string()),
            ["2027-01-31", "2027-02-28", "2027-03-31"]
        );
        assert!((delay(1000., 0.06, 0.03, 2.) - 29.5).abs() < 1e-6);
        assert!((delay(1000., -0.06, 0.03, 0.) + 32.5).abs() < 1e-6);
    }
}
