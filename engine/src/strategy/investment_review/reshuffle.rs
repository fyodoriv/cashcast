//! Each scenario uses only the selected positions in one account. No trade writer.
use super::*;
use chrono::{Datelike, NaiveDate};

fn spread(cents: i64, weights: &[f64]) -> Option<Vec<i64>> {
    if cents < 0
        || weights.is_empty()
        || weights.iter().any(|w| !w.is_finite() || *w <= 0.)
        || (weights.iter().sum::<f64>() - 1.).abs() > 1e-8
    {
        return None;
    }
    let mut cumulative = 0.;
    let mut used = 0;
    Some(
        weights
            .iter()
            .enumerate()
            .map(|(i, w)| {
                cumulative += w;
                let end = if i + 1 == weights.len() {
                    cents
                } else {
                    (cumulative * cents as f64).round() as i64
                };
                let share = end - used;
                used = end;
                share
            })
            .collect(),
    )
}

fn plan(group: &Json, positions: &[&Position], gap: Option<f64>, held: bool) -> String {
    let mut md = String::new();
    let total: Option<i64> = positions
        .iter()
        .map(|p| {
            p.value
                .filter(|v| v.is_finite() && *v >= 0.)
                .map(|v| (v * 100.).round() as i64)
        })
        .sum();
    let symbols = positions
        .iter()
        .map(|p| clean(&p.symbol))
        .collect::<Vec<_>>()
        .join(", ");
    let Some(total) = total else {
        return format!("\nCheck prices for {symbols} before sizing any change.\n");
    };
    let value = total as f64 / 100.;
    let basis = if held { "Model estimate " } else { "" };
    md += &format!(
        "\n#### {} · {basis}{}\n",
        clean(&gets(group, "label", "Review")),
        money(value)
    );
    md += &format!("\nThis group contains {symbols}.\n");
    md += &roadmap::paragraph(group, "why");
    if positions.iter().any(|p| p.shared) {
        md += "\nI would leave shared positions untouched until the records separate your units and costs. If ownership stays unclear, use new savings to rebalance instead.\n";
    }
    let targets = list(group, "targets");
    if !held && let Some(weight) = num(group.get("bond_weight")).filter(|w| (0.0..=1.0).contains(w))
    {
        let bonds = (value * weight * 100.).round() / 100.;
        md += &format!(
            "\nThe proposed mix would leave {} in equity funds and {} in bonds. Any bonds already held reduce the amount to switch. If the mix is unknown, keep the current allocation until the next statement.\n",
            money(value - bonds),
            money(bonds)
        );
    }
    if targets.is_empty() {
        return md;
    }
    let weights: Vec<_> = targets.iter().map(|t| getf(t, "weight", 0.)).collect();
    let Some(budgets) = spread(total, &weights) else {
        md += "\nCheck the proposed weights before trading.\n";
        return md;
    };
    let mut existing = BTreeMap::new();
    for p in positions {
        *existing.entry(p.symbol.as_str()).or_insert(0i64) +=
            (p.value.unwrap() * 100.).round() as i64;
    }
    let mut goal = BTreeMap::new();
    for (target, amount) in targets.iter().zip(budgets) {
        let name = gets(target, "symbol", "");
        if name.is_empty() || goal.insert(name, amount).is_some() {
            md += "\nCheck the destination names before trading.\n";
            return md;
        }
    }
    md += "\n|Holding or destination|Now|Proposed|Change|\n|---|---:|---:|---:|\n";
    let mut lines = Vec::new();
    for name in existing
        .keys()
        .copied()
        .chain(goal.keys().map(String::as_str))
        .collect::<BTreeSet<_>>()
    {
        let held = *existing.get(name).unwrap_or(&0);
        let after = *goal.get(name).unwrap_or(&0);
        lines.push((
            after - held,
            format!(
                "|{}|{}|{}|{}|\n",
                clean(name),
                money(held as f64 / 100.),
                money(after as f64 / 100.),
                delta(Some((after - held) as f64 / 100.))
            ),
        ));
    }
    lines.sort();
    for (_, line) in lines {
        md += &line;
    }
    if group.get("bridge").is_some_and(Json::truthy)
        && let Some(g) = gap.filter(|g| *g > 0.)
    {
        md += &format!(
            "\nIf you need cash outside the TFSA today, the current gap would use up to {} of these proceeds. That would leave {} in this group for family expenses before costs. Recheck the gap after pay and bills clear. If your cash recovers first, keep the whole amount inside the TFSA.\n",
            money(value.min(g)),
            money((value - g).max(0.))
        );
    }
    md
}

pub(super) fn render(policy: &Json, rows: &[Position], gap: Option<f64>, day: NaiveDate) -> String {
    let groups = list(policy, "restructure");
    if groups.is_empty() {
        return String::new();
    }
    let mut md = String::from(
        "\n## How I would rearrange your holdings\n\nThese are proposed changes within each account. A minus means sell or switch out. A plus means buy or set aside cash. Each table uses only its own holdings and assumes no new money. Confirm quantities, prices, account restrictions, currency conversion and fees first. Reduce purchases to the net proceeds.\n",
    );
    md += &roadmap::paragraph(policy, "order");
    md += &roadmap::paragraph(policy, "tfsa_calendar");
    if let Some(year) = num(policy.get("cutoff_year"))
        && year == day.year() as f64
    {
        md += &roadmap::paragraph(policy, "cutoff_note");
    }
    let mut matched = vec![Vec::new(); groups.len()];
    let mut unknown = Vec::new();
    let rules = groups
        .iter()
        .map(|g| (gets(g, "account", ""), names(g, "symbols")))
        .collect::<Vec<_>>();
    for p in rows.iter().filter(|p| !p.excluded) {
        let ids = rules
            .iter()
            .enumerate()
            .filter(|(_, (acct, syms))| *acct == p.account && syms.contains(&p.symbol))
            .map(|(i, _)| i)
            .collect::<Vec<_>>();
        if let [i] = ids.as_slice() {
            matched[*i].push(p)
        } else {
            unknown.push(clean(&p.key()));
        }
    }
    if !unknown.is_empty() {
        md += &format!(
            "\nKeep these positions unchanged until every holding has exactly one assignment. Check {}.\n",
            unknown.join(", ")
        );
    }
    let mut last = String::new();
    for (group, positions) in groups.iter().zip(matched) {
        if positions.is_empty() {
            continue;
        }
        let name = gets(group, "account", "");
        if last != name {
            md += &format!("\n### {}\n", clean(&name));
            last = name;
        }
        md += &plan(
            group,
            &positions,
            gap,
            !list(policy, "weekly_hold").is_empty(),
        );
    }
    md += &roadmap::paragraph(policy, "aftercare");
    md
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserves_cash_and_does_not_rebuy_existing_targets() {
        assert_eq!(spread(101, &[0.5, 0.5]), Some(vec![51, 50]));
        assert!(spread(100, &[0.8, 0.3]).is_none());
        let p=pyjson::loads(r#"{"restructure":[{"account":"Example","symbols":["AA","BB"],"targets":[{"symbol":"BB","weight":0.8},{"symbol":"CC","weight":0.2}]}]}"#).unwrap();
        let row = |symbol: &str, value| Position {
            account: "Example".into(),
            symbol: symbol.into(),
            bucket: String::new(),
            units: 1.,
            cost: None,
            source: String::new(),
            excluded: false,
            shared: false,
            value,
        };
        let day = "2026-11-01".parse().unwrap();
        let md = render(
            &p,
            &[
                row("AA", Some(75.)),
                row("BB", Some(25.)),
                row("NEW", Some(1.)),
            ],
            None,
            day,
        );
        assert!(md.contains("|BB|$25.00|$80.00|+$55.00|") && md.contains("Example / NEW"));
        let md = render(&p, &[row("AA", None)], None, day);
        assert!(md.contains("Check prices") && !md.contains("Proposed|"));
    }
}
