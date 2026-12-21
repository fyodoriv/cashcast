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
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><title>Investment strategy · Cashcast</title>
<style>
*{box-sizing:border-box}body{margin:auto;max-width:1080px;padding:32px 5%;color:#153c39;background:#f4f6f2;font:16px/1.55 system-ui,sans-serif}header{font-weight:700;letter-spacing:.14em;font-size:12px;color:#15695c}h1{font:normal clamp(32px,5vw,54px)/1.1 Georgia,serif;margin:.35em 0 .6em}h2{margin:1.6em 0 .4em;font-size:22px;border-top:1px solid #bccfc9;padding-top:18px}p{margin:.6em 0;max-width:70ch}strong{display:block;padding:18px 22px;border-radius:12px;background:#12483e;color:white;font-size:19px}div{overflow:auto;background:white;border-radius:10px;margin:14px 0}table{border-collapse:collapse;width:100%;font-variant-numeric:tabular-nums;font-size:14px}td,th{padding:10px 12px;text-align:right;white-space:nowrap;border-bottom:1px solid #e0e8e4}td:first-child,th:first-child{text-align:left}th{background:#dcece5}tr:hover{background:#f0faf5}td.loss{color:#9e3b28}td.gain{color:#116c48}div:focus{outline:3px solid #218471}@media print{body{background:white;padding:0}div{overflow:visible}td,th{white-space:normal;font-size:10px;padding:4px}h2{break-after:avoid}tr{break-inside:avoid}strong{color:black}}
h3{margin:1.4em 0 .4em;font-size:18px}p{line-height:1.65}td,th{vertical-align:top}td:first-child,th:first-child{white-space:normal;min-width:8em}.advice{table-layout:fixed}.advice td,.advice th{text-align:left;white-space:normal;overflow-wrap:anywhere;line-height:1.6;padding:14px}.advice :first-child:is(td,th){width:23%;font-weight:600}.advice.accounts :nth-child(2):is(td,th){width:19%}@media(max-width:680px){body{padding:18px}.advice,.advice tr,.advice td,.advice th{display:block;width:auto!important}.advice tr:first-child{display:none}.advice td{padding:5px 14px;border:none}.advice td:first-child{background:#dcece5;padding:10px 14px}.advice td:last-child{padding-bottom:16px}.advice.choices td:last-child:before{content:"Trade-off — ";font-weight:600}}
nav{display:flex;gap:6px 20px;flex-wrap:wrap}nav a{color:#125848;text-underline-offset:4px;padding:6px 0}h2{scroll-margin-top:18px}
details{background:white;border:1px solid #ccdcd5;border-radius:12px;margin:10px 0;padding:0 18px 8px}summary{cursor:pointer;font-weight:650;padding:14px 0 6px;color:#14574a}summary:hover,summary:focus-visible{color:#0b3872;text-decoration:underline}h4{color:#125848;margin:22px 0 5px;font-size:17px}h4+p{margin-top:0}p{max-width:76ch}details p{font-size:15px}@media print{details::details-content{display:block;content-visibility:visible}summary{break-after:avoid}}
</style><body><header>CASHCAST &nbsp; / &nbsp; PRIVATE &nbsp; / &nbsp; CAD</header><main>"#,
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
