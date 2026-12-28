//! A self-contained local report. No scripts, remote fonts or external assets.
use crate::core::paths::UserHome;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{fs, path::Path};

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Snapshot {
    pub values: BTreeMap<String, Option<f64>>,
    pub units: BTreeMap<String, f64>,
    pub contributions: f64,
    pub year: i32,
    pub realized: BTreeMap<i32, f64>,
}

pub(super) fn previous(user: &UserHome, day: NaiveDate) -> Option<(NaiveDate, Snapshot)> {
    let dir = user.data().join("investment-history");
    let when = fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter_map(|f| {
            let name = f.file_name();
            let d = name
                .to_str()?
                .strip_suffix(".json")?
                .parse::<NaiveDate>()
                .ok()?;
            (d < day).then_some(d)
        })
        .max()?;
    let data = fs::read(dir.join(format!("{when}.json"))).ok()?;
    Some((when, serde_json::from_slice(&data).ok()?))
}

pub(super) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub(super) fn html(md: &str) -> String {
    let mut page = String::from(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><title>Investment strategy · Cashcast</title>"#,
    );
    page.push_str(crate::web_reports::REPORT_THEME);
    page.push_str("<style>");
    page.push_str(include_str!("document.css"));
    page.push_str(
        r#"</style><body><header>CASHCAST &nbsp; / &nbsp; PRIVATE &nbsp; / &nbsp; CAD</header><main>"#,
    );
    let mut table = false;
    let mut folded = false;
    let mut priorities = false;
    for (index, line) in md.lines().enumerate() {
        if line == super::brief::HEADER {
            page.push_str(&super::brief::cards(md));
            priorities = true;
            continue;
        }
        if priorities && line.starts_with('|') {
            continue;
        }
        priorities = false;
        if line.starts_with('|') {
            if line.starts_with("|---") {
                continue;
            }
            let tag = if table { "td" } else { "th" };
            if !table {
                let class = if line.starts_with("|Choice|") {
                    "advice choices"
                } else if line.starts_with("|Account group|") {
                    "advice accounts"
                } else {
                    ""
                };
                page.push_str(&format!("<div tabindex=\"0\"><table class=\"{class}\">"));
                table = true;
            }
            page.push_str("<tr>");
            for c in line.trim_matches('|').split('|').map(str::trim) {
                let class = if c.starts_with("-$") {
                    "loss"
                } else if c.starts_with("+$") {
                    "gain"
                } else {
                    ""
                };
                page.push_str(&format!("<{tag} class=\"{class}\">{}</{tag}>", escape(c)));
            }
            page.push_str("</tr>");
            continue;
        }
        if table {
            page.push_str("</table></div>");
            table = false
        }
        if line.is_empty() {
            continue;
        }
        if let Some(title) = line.strip_prefix("## ") {
            if folded {
                page.push_str("</details>");
            }
            folded = matches!(
                title,
                "Accounts"
                    | "Realized results · non-registered"
                    | "Investment income"
                    | "When your cash reaches the reserve target"
                    | "How you could fund the contribution"
                    | "Where your risk is concentrated"
                    | "1. Liquidity and upcoming expenses"
                    | "2. Portfolio risk and diversification"
                    | "3. Tax and timing"
            ) || title.starts_with("RRSP decision ·");
            if folded {
                page.push_str(&format!("<details><summary>{}</summary>", escape(title)));
                continue;
            }
        }
        let (tag, s) = if let Some(s) = line.strip_prefix("# ") {
            ("h1", s)
        } else if let Some(s) = line.strip_prefix("## ") {
            ("h2", s)
        } else if let Some(s) = line.strip_prefix("#### ") {
            ("h4", s)
        } else if let Some(s) = line.strip_prefix("### ") {
            ("h3", s)
        } else if let Some(s) = line.strip_prefix("**").and_then(|s| s.strip_suffix("**")) {
            ("strong", s)
        } else {
            ("p", line)
        };
        if tag == "h1" {
            let mut links = String::new();
            for (i, heading) in md.lines().enumerate() {
                let label = match heading {
                    "## Your action plan" => "Next steps",
                    "## Your investment goals" => "Goals",
                    "## How much cash to keep available" => "Reserve",
                    "## How I would rearrange your holdings" => "Account changes",
                    "## Source checks" => "Records",
                    _ if heading.starts_with("## Should you contribute") => "RRSP",
                    _ => continue,
                };
                links.push_str(&format!(r##"<a href="#section-{i}">{label}</a> "##));
            }
            page.push_str(&format!("<h1>{}</h1>", escape(s)));
            if !links.is_empty() {
                page.push_str(&format!(r#"<nav aria-label="Plan sections">{links}</nav>"#));
            }
        } else if tag == "h2" {
            page.push_str(&format!(r#"<h2 id="section-{index}">{}</h2>"#, escape(s)));
        } else {
            page.push_str(&format!("<{tag}>{}</{tag}>", escape(s)));
        }
    }
    if table {
        page.push_str("</table></div>")
    }
    if folded {
        page.push_str("</details>");
    }
    page.push_str("</main></body></html>");
    page
}

pub(super) fn save(path: &Path, body: &str) -> Result<(), String> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    crate::write_private(&tmp, body)?;
    fs::rename(tmp, path).map_err(|e| e.to_string())
}

pub(super) fn publish(
    user: &UserHome,
    day: NaiveDate,
    md: &str,
    snapshot: Option<&Snapshot>,
    preview: bool,
) -> Result<String, String> {
    let out = user.out();
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    let stem = if preview {
        "investment-strategy-preview"
    } else {
        "investment-strategy"
    };
    if !preview && let Some(s) = snapshot {
        let dir = user.data().join("investment-history");
        fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        save(
            &dir.join(format!("{day}.json")),
            &serde_json::to_string(s).map_err(|e| e.to_string())?,
        )?;
    }
    save(&out.join(format!("{stem}.md")), md)?;
    if crate::web_reports::guided_ui() {
        return Ok(format!("{stem}.md"));
    }
    save(&out.join(format!("{stem}.html")), &html(md))?;
    Ok(format!("{stem}.html"))
}

#[test]
fn evidence_folds_without_hiding_actions_or_warnings() {
    let page = html(
        "## Your action plan\n\nDo this first.\n\n## Accounts\n\n|Fund|Value|\n|---|---|\n|A&B|Unknown|\n\n## Before you act\n\nVerify ownership.",
    );
    assert!(page.contains("<details><summary>Accounts</summary>"));
    assert!(page.contains("</table></div></details><h2 id="));
    assert_eq!(page.matches("A&amp;B").count(), 1);
    assert_eq!(
        page.matches("<details>").count(),
        page.matches("</details>").count()
    );
}

#[test]
fn links_reach_visible_sections_only() {
    let page =
        html("# Example\n\n## Your action plan\n\n## Accounts\n\n## Source checks\n\nVerify.");
    assert_eq!(page.matches("href=").count(), 2);
    for target in page.split("href=\"#").skip(1) {
        let id = target.split('"').next().unwrap();
        assert_eq!(page.matches(&format!("id=\"{id}\"")).count(), 1);
    }
    assert!(page.contains("</details><h2 id=\"section-6\">Source checks</h2>"));
}

#[test]
fn actions_are_visible_on_small_screens_before_evidence() {
    let page = html(
        "# Investment strategy\n\n|When|Proposed action|Why|Plan B|\n|---|---|---|---|\n|Today|Hold & wait|Payment due|If cleared, save.|\n\n## Accounts\n\nEvidence",
    );
    assert!(page.contains("class=\"priorities\""));
    assert!(page.find("Hold &amp; wait").unwrap() < page.find("<details>").unwrap());
    assert!(page.contains("If cleared, save."));
}
