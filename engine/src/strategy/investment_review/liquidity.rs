use super::*;
use crate::strategy::forecast::{ForecastData, f};
use chrono::NaiveDate;
use rust_decimal::{Decimal, prelude::FromPrimitive};

struct Month {
    date: NaiveDate,
    retained: Decimal,
    without_extra_income: Decimal,
}

fn cents(value: f64) -> Option<Decimal> {
    Decimal::from_f64(value).map(|n| n.round_dp(2))
}

fn month(date: NaiveDate) -> String {
    date.format("%B %Y").to_string()
}

fn timeline(md: &mut String, months: &[Month], balances: &[Decimal], target: Decimal) {
    let last = month(months.last().expect("at least one forecast month").date);
    let first_crossing = balances.iter().position(|&n| n >= target);
    if let Some(first) = first_crossing {
        md.push_str(&format!(
            "The first month-end at or above target is {}. ",
            month(months[first].date)
        ));
    } else {
        md.push_str(&format!("Cash stays below target through {last}. "));
    }

    let first_sustained = balances
        .iter()
        .rposition(|&n| n < target)
        .map_or(0, |i| i + 1);
    if let Some(sustained) = months.get(first_sustained) {
        md.push_str(&format!(
            "Cash stays at or above target from {} through {last}.\n",
            month(sustained.date)
        ));
    } else if first_crossing.is_some() {
        md.push_str(&format!("Cash falls below target again by {last}.\n"));
    } else {
        md.push('\n');
    }

    if first_crossing.is_none() {
        return;
    }
    let earlier = first_crossing
        .filter(|&first| first < first_sustained)
        .or_else(|| first_sustained.checked_sub(1));
    if let Some(earlier) = earlier {
        let lowest = balances[earlier..].iter().min().copied().unwrap_or(target);
        let top_up = target - lowest;
        if top_up > Decimal::ZERO {
            md.push_str(&format!(
                "To stay at the target from {} through {last}, retain {} more cash by that month-end than the forecast already includes.\n",
                month(months[earlier].date),
                money(f(top_up))
            ));
        }
    }
}

pub(super) fn render(
    fc: Option<&ForecastData>,
    cash: Option<f64>,
    floor: Option<f64>,
    apart: f64,
) -> (String, Option<f64>) {
    let mut md = String::from("\n## When your cash reaches the reserve target\n\n");
    let Some((forecast, opening_row)) = fc.and_then(|fc| fc.rows.first().map(|row| (fc, row)))
    else {
        md.push_str("Refresh the forecast to estimate when cash will cover the reserve.\n");
        return (md, None);
    };
    let opening = opening_row.month_start;
    // `cash` leaves out savings the owner keeps apart, but the forecast opening counts them:
    // compare like with like.
    let held_apart = cents(apart).unwrap_or(Decimal::ZERO);
    let mut retained = opening;
    let mut without_extra_income = opening;
    let mut months = Vec::with_capacity(forecast.rows.len());
    let mut cautious = Vec::new();
    let mut withheld = Decimal::ZERO;
    for (row, (positive, uncertain)) in forecast.rows.iter().zip(&forecast.optional_inflows) {
        retained += row.net_cash_flow;
        without_extra_income += row.net_cash_flow - *positive;
        withheld += *uncertain;
        cautious.push(retained - withheld);
        months.push(Month {
            date: row.month,
            retained,
            without_extra_income,
        });
    }
    let balances: Vec<_> = months.iter().map(|row| row.retained).collect();
    let low = cautious.iter().min().copied().map(f);

    md.push_str(&format!(
        "The forecast starts with {} in {}. This comparison keeps all forecast cash available and excludes planned new investments. The forecast uses {} as its investing floor. The strategy holds a full month of bills beyond the emergency fund. The forecast can earmark money for investing sooner. Leave that money in cash while rebuilding the reserve.\n",
        money(f(opening)),
        month(opening_row.month),
        money(f(opening_row.floor)),
    ));
    let target = floor.and_then(cents);
    if let Some(target) = target {
        md.push_str(&format!("\n### Forecast accounts only\n\nThe reserve target including one month of bills is {}. ", money(f(target))));
        timeline(&mut md, &months, &balances, target);
    } else {
        md.push_str("\nSet a reserve target to estimate when this cash will cover it.\n");
    }

    if let Some(difference) = cash
        .and_then(cents)
        .map(|total| total - (opening - held_apart))
    {
        if difference > Decimal::ZERO {
            md.push_str(&format!(
                "\n### If you verify additional cash\n\nThe separately reported cash total exceeds forecast opening cash by {}. Use this comparison only if that difference is accessible cash outside the forecast, measured on the same date and counted once. The main comparison uses forecast accounts only. ",
                money(f(difference))
            ));
            if let Some(target) = target {
                let including_extra: Vec<_> = balances.iter().map(|&n| n + difference).collect();
                timeline(&mut md, &months, &including_extra, target);
            } else {
                md.push('\n');
            }
        } else if difference < Decimal::ZERO {
            md.push_str(&format!(
                "\nThe separately reported cash total is {} lower than forecast opening cash. Reconcile the accounts and balance dates before using the forecast for a deposit decision.\n",
                money(f(-difference))
            ));
        }
    }

    if withheld > Decimal::ZERO
        && let Some(target) = target
    {
        md += &format!(
            "\n### Without the uncertain receipts\n\nThis scenario excludes {} of expected income over the full forecast. It uses forecast accounts only and sets the low point for the investment decision. ",
            money(f(withheld))
        );
        timeline(&mut md, &months, &cautious, target);
    }
    md.push_str("\n### If other income does not arrive\n\nThis stress check keeps forecast pay, expenses and taxes and removes all positive extra income while keeping scheduled costs. ");
    if let Some(target) = target {
        let without_extra_income: Vec<_> =
            months.iter().map(|row| row.without_extra_income).collect();
        timeline(&mut md, &months, &without_extra_income, target);
    } else {
        md.push('\n');
    }

    let outside = cash
        .and_then(cents)
        .map(|c| c - (opening - held_apart))
        .filter(|d| *d > Decimal::ZERO);
    md.push_str("\n|Month-end|Cash retained|Without extra income|With verified outside cash|\n|---|---:|---:|---:|\n");
    for row in months.iter().take(6) {
        md.push_str(&format!(
            "|{}|{}|{}|{}|\n",
            month(row.date),
            money(f(row.retained)),
            money(f(row.without_extra_income)),
            dollars(outside.map(|d| f(row.retained + d)))
        ));
    }
    if let Some((_, monthly, quarterly)) = forecast.accuracy {
        md.push_str(&format!(
            "\nHistorical net cash flow error (WAPE) was {:.1}% for individual months and {:.1}% for three-month sums. Use these dates as estimates.\n",
            monthly * 100.0,
            quarterly * 100.0,
        ));
    }
    md.push_str("\nI would use the lower cash estimate until the dates agree. A mid-month balance can already include pay shown in the forecast. If only current balances are available, count just the remaining deposits and bills and protect the lowest balance between paydays.\n");
    (md, low)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forecast::model::Row;

    fn fixture() -> ForecastData {
        let date = |m| NaiveDate::from_ymd_opt(2031, m, 1).unwrap();
        let rows = [(1, 260, 100, 160), (2, -120, 0, 0), (3, 400, 250, 280)]
            .into_iter()
            .map(|(m, net, extra, invested)| Row {
                month: date(m),
                paycheques: 2,
                cheques_whole: 2,
                net_salary: Decimal::from(600),
                extra_income: Decimal::from(extra),
                income: Decimal::from(600 + extra),
                spending: vec![],
                untracked: Decimal::ZERO,
                expenses: Decimal::from(600 + extra - net),
                taxes: Decimal::ZERO,
                net_cash_flow: Decimal::from(net),
                month_start: Decimal::from(if m == 1 { 1_000 } else { 1_100 }),
                before_investing: Decimal::from(1_100 + invested),
                floor: Decimal::from(1_100),
                to_invest: Decimal::from(invested),
                month_end: Decimal::from(1_100),
            })
            .collect();
        ForecastData {
            first_month: Some(date(1)),
            low: 1_100.0,
            to_invest: 440.0,
            keep: 0.0,
            investment_floor: 0.0,
            today: None,
            invest_unknown: None,
            next_month_spending: 440.0,
            optional_inflows: vec![
                (100.into(), 0.into()),
                (0.into(), 0.into()),
                (250.into(), 0.into()),
            ],
            rows,
            ranges: vec![],
            accuracy: Some((0.7, 0.6, 0.3)),
            origin_misses: vec![],
            learning: None,
            opening_cash: Decimal::ZERO,
            part_month: None,
            spending: None,
        }
    }

    #[test]
    fn reserve_timeline_uses_retained_cash_and_exposes_the_transient_dip() {
        let (md, low) = render(Some(&fixture()), Some(1_050.0), Some(1_200.0), 0.0);
        assert_eq!(low, Some(1_140.0));
        assert!(md.contains("first month-end at or above target is January 2031"));
        assert!(md.contains("from March 2031 through March 2031"));
        assert!(md.contains("retain $60.00 more cash"));
        assert!(md.contains("accessible cash outside the forecast"));
        assert!(md.contains("other income does not arrive"));
        assert!(md.contains("Cash stays below target through March 2031"));
        assert!(md.contains("|February 2031|$1,140.00|$1,040.00|"));
        assert!(md.contains("60.0% for individual months"));
    }

    #[test]
    fn selected_inflows_delay_the_target_without_removing_scheduled_costs() {
        let mut fc = fixture();
        fc.optional_inflows[0] = (120.into(), 60.into());
        let (md, low) = render(Some(&fc), None, Some(1200.), 0.0);
        assert_eq!(low, Some(1080.));
        assert!(
            md.contains("excludes $60.00") && md.contains("|January 2031|$1,260.00|$1,140.00|")
        );
    }

    #[test]
    fn only_forecast_accounts_set_the_low_for_the_investment_gate() {
        let (md, low) = render(Some(&fixture()), Some(1_100.0), Some(1_200.0), 0.0);
        assert_eq!(low, Some(1_140.0));
        assert!(md.contains("from January 2031 through March 2031"));
        assert_eq!(render(None, Some(1_100.0), Some(1_200.0), 0.0).1, None);
    }

    #[test]
    fn savings_kept_apart_do_not_make_the_cash_total_look_short() {
        // The forecast opens with 1,000 that includes 500 kept apart; the investable cash is 500.
        let (md, _) = render(Some(&fixture()), Some(500.0), Some(1_200.0), 500.0);
        assert!(!md.contains("lower than forecast opening cash"), "{md}");
        let (md, _) = render(Some(&fixture()), Some(500.0), Some(1_200.0), 0.0);
        assert!(md.contains("lower than forecast opening cash"), "{md}");
    }
}
