//! The plan dates belong to the profile. A weekly refresh never moves them forward.
use super::*;
use chrono::{Months, NaiveDate};

pub(super) fn paragraph(policy: &Json, key: &str) -> String {
    policy
        .get(key)
        .map(|v| format!("\n{}\n", clean(&v.py_str())))
        .unwrap_or_default()
}

pub(super) fn goals(policy: &Json) -> String {
    let Ok(start) = gets(policy, "roadmap_start", "").parse::<NaiveDate>() else {
        return String::new();
    };
    let mut md = String::from("\n## Your investment goals\n");
    for (years, key, title) in [
        (1, "year_one", "Maintain the reserve and fund family costs"),
        (3, "year_three", "Prepare for parental leave"),
        (5, "year_five", "Decide whether to buy a home"),
    ] {
        let Some(date) = start.checked_add_months(Months::new(12 * years)) else {
            continue;
        };
        let unit = if years == 1 { "year" } else { "years" };
        md += &format!(
            "\n### {years} {unit} · {title} by {}\n",
            date.format("%B %Y")
        );
        md += &paragraph(policy, key);
        if years == 3 {
            md += "\nUse the earlier of the leave date and this milestone. Keep money needed within three years in accessible savings or deposits that mature before you need it. Use the TFSA for this only within verified room.\n";
        }
        if years == 5 {
            md += "\nI would use verified FHSA room first for home savings after family needs are covered because qualifying withdrawals are tax-free. If eligibility or room is uncertain, keep the next deposit accessible outside the FHSA. Leave the RRSP out of the purchase budget unless Home Buyers’ Plan eligibility and repayments are clear.\n";
        }
    }
    md
}

pub(super) fn tax_comparison(
    data: &Json,
    province: &str,
    base: f64,
    future: f64,
    amount: f64,
    partial: Option<f64>,
) -> String {
    let projected = base - future;
    let saving = |n| tax::rrsp_refund(projected, n, province, data);
    let mut md = format!(
        "\n### How much tax could you save?\n\nIf you deduct another {}, your estimated income tax falls by {}. That assumes you claim the expected payroll contributions too, leaving {} in taxable income before the extra deduction. Using only contributions already posted gives a tax reduction of {}.\n",
        money(amount),
        money(saving(amount)),
        money(projected),
        money(tax::rrsp_refund(base, amount, province, data))
    );
    if let Some(edge) = list(obj(data, "federal"), "brackets")
        .iter()
        .filter_map(|b| num(b.get("up_to")))
        .filter(|e| *e < projected && *e > projected - amount)
        .max_by(f64::total_cmp)
    {
        let high = projected - edge;
        md += &format!(
            "\nThe first {} brings your taxable income down to the {} federal threshold and saves about {} in combined income tax. The remaining {} saves another {} because it falls in a lower bracket.\n",
            money(high),
            money(edge),
            money(saving(high)),
            money(amount - high),
            money(saving(amount) - saving(high))
        );
    }
    if let Some(small) = partial.filter(|n| *n > 0. && *n < amount) {
        md += &format!(
            "\nIf you contributed only the {} shown in the sale example, the estimated reduction would be {} before any selling costs. This is an alternative to the full contribution.\n",
            money(small),
            money(saving(small))
        );
    }
    md += "\nThese are estimates of this year’s tax reduction. Your refund depends on tax already withheld. The model uses your stated income and other deductions, simplifies credits and excludes tax on sales and changes to benefits. Ordinary RRSP withdrawals are taxable, so the long-term benefit depends on your future tax rate and how you use the refund.\n";
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_milestones_do_not_set_the_savings_pace() {
        let p = pyjson::loads(r#"{"roadmap_start":"2026-06-01"}"#).unwrap();
        let md = goals(&p);
        assert!(!md.contains("monthly deposits"));
        for year in [2027, 2029, 2031] {
            assert!(md.contains(&format!("June {year}")));
        }
    }
    #[test]
    fn payroll_changes_tax_slices_and_partial_sale() {
        let data =
            pyjson::loads(r#"{"federal":{"brackets":[{"up_to":100,"rate":0.1},{"rate":0.2}]}}"#)
                .unwrap();
        let md = tax_comparison(&data, "XX", 130., 20., 30., Some(5.));
        for n in [
            "falls by $4.00",
            "reduction of $6.00",
            "first $10.00",
            "another $2.00",
            "would be $1.00",
        ] {
            assert!(md.contains(n), "{md}");
        }
    }
}

#[test]
fn calendar_rolls_forward_without_reissuing_old_steps() {
    let p = pyjson::loads(
        r#"{"calendar":[
        {"by":"2031-12-20","title":"Keep a buffer","action":"Keep cash accessible.","why":"The bill arrives before payday.","plan_b":"If the bill clears early, release the surplus."},
        {"by":"2032-01-12","title":"Review","action":"Check the record."}
    ]}"#,
    )
    .unwrap();
    let render = |day: &str| calendar(&p, day.parse().unwrap());
    let first = render("2031-12-20");
    assert_eq!(first.matches("Keep cash accessible.").count(), 1);
    assert!(first.contains("The bill arrives before payday."));
    assert!(first.contains("Plan B — If the bill clears early, release the surplus."));
    assert!(first.contains("December 2031") && first.contains("January 12, 2032"));
    let next = render("2032-01-01");
    assert!(!next.contains("release the surplus") && !next.contains("before payday"));
    assert!(next.contains("Keep a buffer") && next.contains("Check the record."));
    assert!(render("2032-01-13").contains("Set new dates"));
}

pub(super) fn calendar(policy: &Json, day: NaiveDate) -> String {
    let steps = list(policy, "calendar");
    if steps.is_empty() {
        return String::new();
    }
    let mut md = String::from("\n## Your action plan\n");
    md += &paragraph(policy, "calendar_rule");
    let mut pending = Vec::new();
    let mut earlier = Vec::new();
    for step in steps {
        let title = clean(&gets(step, "title", ""));
        let action = clean(&gets(step, "action", ""));
        let Ok(by) = gets(step, "by", "").parse::<NaiveDate>() else {
            md += "\nCheck the date of a missing plan step.\n";
            continue;
        };
        if step.get("done").is_some_and(Json::truthy) {
            continue;
        }
        if by < day {
            earlier.push(title);
        } else {
            pending.push((by, title, action, step));
        }
    }
    if !earlier.is_empty() {
        md += &format!(
            "\nConfirm what happened before carrying anything forward. These review dates have passed — {}.\n",
            earlier.join(", ")
        );
    }
    if pending.is_empty() {
        md += "\nSet new dates after checking the results of the last plan.\n";
    }
    pending.sort_by_key(|s| s.0);
    let mut heading = String::new();
    for (by, title, action, step) in pending {
        let label = if by.format("%Y-%m").to_string() == day.format("%Y-%m").to_string() {
            format!("This month · {}", day.format("%B %Y"))
        } else {
            format!("The plan for {}", by.format("%Y"))
        };
        if heading != label {
            md += &format!("\n### {label}\n");
            heading = label;
        }
        md += &format!("\n#### By {} · {title}\n", by.format("%B %-d, %Y"));
        for sentence in action.split(" / ") {
            md += &format!("\n{sentence}\n");
        }
        for (key, label) in [("why", "Why"), ("plan_b", "Plan B")] {
            let text = clean(&gets(step, key, ""));
            if !text.trim().is_empty() {
                md += &format!("\n{label} — {text}\n");
            }
        }
    }
    md
}
