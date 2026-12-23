//! The review date is local. A file's timestamp cannot date its contents.
use super::*;
use crate::tasks::monthly::Monthly;
use chrono::NaiveDate;

pub(super) const HOLD: &str = "Refresh before investing. Keep extra purchases, sales and transfers on hold until every account and quote is current.";

/// The exact `orders` value in an `account_checks` entry that says pending
/// orders do not apply to that account (a group pension has none).
const ORDERS_NA: &str = "not-applicable";

const DAYS: i64 = 5;

fn recent(date: NaiveDate, day: NaiveDate) -> bool {
    (0..=DAYS).contains(&(day - date).num_days())
}
fn within(raw: &str, day: NaiveDate, days: i64) -> bool {
    raw.parse::<NaiveDate>()
        .is_ok_and(|d| (0..=days).contains(&(day - d).num_days()))
}
pub(super) fn valid(raw: &str, day: NaiveDate) -> bool {
    within(raw, day, DAYS)
}
pub(super) fn quote(
    price: f64,
    currency: String,
    stamp: Option<NaiveDate>,
    day: NaiveDate,
) -> Option<(f64, String)> {
    (recent(stamp?, day) && !currency.is_empty() && price.is_finite() && price > 0.)
        .then_some((price, currency))
}

/// The accounts the account evidence table lists: the mapped investment
/// accounts, the accounts of the positions and the accounts named in
/// `account_checks`, less the ones the owner left out. The Weekly status reads
/// the same list, so both count the same accounts.
pub(super) fn evidence_accounts<'a>(
    row_accounts: impl Iterator<Item = &'a String>,
    policy: &Json,
    m: &crate::config::MoneyWiz,
) -> BTreeSet<String> {
    let checks = list(policy, "account_checks");
    // Someone else's money and excluded accounts are no part of the check.
    let excluded = names(policy, "exclude_accounts");
    let left_out = |a: &str| {
        crate::strategy::situation::is_left_out(m.not_tracked.keys(), a)
            || crate::strategy::situation::is_left_out(&excluded, a)
    };
    m.investments
        .keys()
        .cloned()
        .chain(row_accounts.cloned())
        .chain(checks.iter().map(|c| gets(c, "account", "")))
        .filter(|a| !left_out(a))
        .collect()
}

pub(super) fn screen(
    rows: &mut Vec<Position>,
    policy: &Json,
    m: &crate::config::MoneyWiz,
    monthly: &Monthly,
    day: NaiveDate,
) -> (String, bool) {
    // A `fetch.monthly` account keeps its last value until it is stale.
    let days = |account: &str| {
        if monthly.account(account, m) {
            crate::tasks::monthly::STALE_DAYS
        } else {
            DAYS
        }
    };
    let mut report = String::from(
        "\n### Account evidence\n\n|Account|Holdings|Balance|Pending orders|Status|\n|---|---|---|---|---|\n",
    );
    let checks = list(policy, "account_checks");
    let accounts = evidence_accounts(rows.iter().map(|r| &r.account), policy, m);
    let mut missing = accounts.is_empty();
    for account in accounts {
        let mut found = checks.iter().filter(|c| gets(c, "account", "") == account);
        let entry = found.next();
        let mut dates = ["holdings_as_of", "balance_as_of", "orders_as_of"]
            .map(|key| entry.map_or_else(|| "—".to_owned(), |c| clean(&gets(c, key, "—"))));
        // Pending orders may be marked "not-applicable" for one account, only
        // by this exact value set by the owner: never inferred. Holdings and
        // balance dates stay required.
        let orders = entry.map_or_else(String::new, |c| gets(c, "orders", ""));
        let orders_ok = match orders.as_str() {
            "" => within(&dates[2], day, days(&account)),
            ORDERS_NA => {
                dates[2] = "not applicable".to_owned();
                true
            }
            _ => false,
        };
        let open = entry.and_then(|c| num(c.get("open_orders")));
        if let Some(words) = open.and_then(|n| crate::kraken_orders::said(n as u64)) {
            dates[2] = format!("{} ({words})", dates[2]);
        }
        let ok = !account.is_empty()
            && found.next().is_none()
            && within(&dates[0], day, days(&account))
            && within(&dates[1], day, days(&account))
            && orders_ok;
        // A monthly value names its date: it was not checked this week.
        let oldest = dates
            .iter()
            .filter(|d| d.parse::<NaiveDate>().is_ok() && !valid(d, day))
            .min();
        let shown = oldest.map(|d| format!("Monthly, from {d}"));
        let status = if ok {
            shown.as_deref().unwrap_or("Verified")
        } else if !matches!(orders.as_str(), "" | ORDERS_NA) {
            "Fix orders: the only accepted value is \"not-applicable\""
        } else {
            "Refresh account"
        };
        report += &format!(
            "|{}|{}|{}|{}|{}|\n",
            clean(&account),
            dates[0],
            dates[1],
            dates[2],
            status
        );
        if !ok {
            missing = true;
            rows.retain(|r| r.account != account);
        }
    }
    for p in rows.iter_mut() {
        if let Some(date) = p
            .source
            .strip_prefix("Profile ")
            .and_then(|s| s.split_whitespace().next())
            && !within(date, day, days(&p.account))
        {
            p.value = None;
            p.source += " · refresh price";
        }
        if p.value.is_none() {
            missing = true;
        }
    }
    report += "\nUse dated broker positions, cash and orders from the last five calendar days. Missing or older accounts are excluded from values and gains. Market quotes and FX must have a qualifying market timestamp. Keep historical transactions for cost and performance only.\n";
    (report, missing)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn investment_review_age_boundary() {
        let day = "2026-11-17".parse().unwrap();
        for (date, ok) in [
            ("2026-11-17", true),
            ("2026-11-12", true),
            ("2026-11-11", false),
            ("2026-11-18", false),
            ("undated", false),
            ("", false),
        ] {
            assert_eq!(valid(date, day), ok);
            assert_eq!(
                quote(1., "CAD".into(), date.parse().ok(), day).is_some(),
                ok
            );
        }
    }
    #[test]
    fn investment_review_separate_accounts_and_prices() {
        let day = "2026-11-17".parse().unwrap();
        let policy=pyjson::loads(r#"{"account_checks":[{"account":"One","holdings_as_of":"2026-11-12","balance_as_of":"2026-11-17","orders_as_of":"2026-11-16"},{"account":"Two","holdings_as_of":"2026-11-11","balance_as_of":"2026-11-17","orders_as_of":"2026-11-17"}]}"#).unwrap();
        let position = |a: &str, s: &str| Position {
            account: a.into(),
            symbol: "ABC".into(),
            bucket: "test".into(),
            units: 1.,
            cost: Some(1.),
            value: Some(2.),
            source: s.into(),
            shared: false,
            excluded: false,
        };
        let mut rows = vec![
            position("One", "Profile 2026-11-12"),
            position("One", "Profile 2026-11-11"),
            position("Two", "Profile 2026-11-17"),
            position("Three", "Profile 2026-11-17"),
        ];
        assert!(
            screen(
                &mut rows,
                &policy,
                &Default::default(),
                &Default::default(),
                day
            )
            .1
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].value, Some(2.));
        assert_eq!(rows[1].change(), None);
        rows.truncate(1);
        let policy=pyjson::loads(r#"{"account_checks":[{"account":"One","holdings_as_of":"2026-11-12","balance_as_of":"2026-11-17","orders_as_of":"2026-11-16"}]}"#).unwrap();
        assert!(
            !screen(
                &mut rows,
                &policy,
                &Default::default(),
                &Default::default(),
                day
            )
            .1
        );
    }
    fn money(not_tracked: &[&str], investments: &[&str]) -> crate::config::MoneyWiz {
        let mut m = crate::config::MoneyWiz::default();
        for n in not_tracked {
            m.not_tracked.insert((*n).into(), "someone else's".into());
        }
        for n in investments {
            m.investments.insert((*n).into(), "x".into());
        }
        m
    }
    fn check(policy: &str, m: &crate::config::MoneyWiz) -> (String, bool) {
        let policy = pyjson::loads(policy).unwrap();
        let none = Monthly::default();
        screen(
            &mut Vec::new(),
            &policy,
            m,
            &none,
            "2026-11-17".parse().unwrap(),
        )
    }
    const FRESH: &str = r#""holdings_as_of":"2026-11-16","balance_as_of":"2026-11-17""#;
    #[test]
    fn investment_review_leaves_out_not_tracked_and_excluded_accounts() {
        let m = money(
            &["CANARY-HELD"],
            &["CANARY-HELD", "CANARY-OUT", "CANARY-OWN"],
        );
        let policy = format!(
            r#"{{"exclude_accounts":["CANARY-OUT"],"account_checks":[{{"account":"CANARY-OWN",{FRESH},"orders_as_of":"2026-11-17"}}]}}"#
        );
        let (report, missing) = check(&policy, &m);
        assert!(!missing, "{report}");
        assert!(report.contains("CANARY-OWN") && !report.contains("CANARY-HELD"));
        assert!(!report.contains("CANARY-OUT"));
    }
    #[test]
    fn investment_review_accepts_a_monthly_account_until_it_is_stale() {
        // No investments mapping, so the account name decides.
        let m = money(&[], &[]);
        let monthly = Monthly {
            ids: vec!["sunlife".into()],
            formats: vec![],
        };
        let run = |day: &str| {
            let policy = pyjson::loads(&format!(
                r#"{{"account_checks":[{{"account":"CANARY Sun Life","holdings_as_of":"{day}","balance_as_of":"{day}","orders":"not-applicable"}},{{"account":"CANARY Other","holdings_as_of":"2026-11-10","balance_as_of":"2026-11-10","orders_as_of":"2026-11-10"}}]}}"#
            ))
            .unwrap();
            let mut rows = vec![Position {
                account: "CANARY Sun Life".into(),
                symbol: "ABC".into(),
                bucket: "test".into(),
                units: 1.,
                cost: Some(1.),
                value: Some(2.),
                source: format!("Profile {day}"),
                shared: false,
                excluded: false,
            }];
            let today = "2026-11-17".parse().unwrap();
            let (report, _) = screen(&mut rows, &policy, &m, &monthly, today);
            (report, rows)
        };
        let (report, rows) = run("2026-10-13");
        assert!(report.contains("|Monthly, from 2026-10-13|"), "{report}");
        assert!(report.contains("|CANARY Other|2026-11-10|2026-11-10|2026-11-10|Refresh account|"));
        assert_eq!(rows[0].value, Some(2.));
        let (report, rows) = run("2026-10-12");
        assert!(!report.contains("Monthly, from"), "{report}");
        assert!(rows.is_empty());
    }
    #[test]
    fn investment_review_orders_not_applicable_is_explicit_only() {
        let m = money(&[], &["CANARY-PEN"]);
        let with = |extra: &str| {
            format!(r#"{{"account_checks":[{{"account":"CANARY-PEN",{FRESH}{extra}}}]}}"#)
        };
        let (report, missing) = check(&with(r#","orders":"not-applicable""#), &m);
        assert!(
            !missing && report.contains("|not applicable|Verified|"),
            "{report}"
        );
        // No setting: the account still fails.
        assert!(check(&with(""), &m).1);
        // An unknown value fails, with a clear message.
        let (report, missing) = check(&with(r#","orders":"n/a""#), &m);
        assert!(missing && report.contains("Fix orders"), "{report}");
        // Holdings and balance dates stay required.
        let stale = r#"{"account_checks":[{"account":"CANARY-PEN","holdings_as_of":"2026-10-01","balance_as_of":"2026-11-17","orders":"not-applicable"}]}"#;
        assert!(check(stale, &m).1);
    }
}
