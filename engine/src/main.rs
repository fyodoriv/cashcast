//! `cashcast-engine`: exports in, aggregates out. Usually run through
//! `bin/cashcast`.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use cashcast_engine::{
    bills, cards, charges, config, duplicate_balance, inbox, inspect, invest_plan, knowledge,
    ledger, money, moneywiz, moneywiz_categorize, moneywiz_coverage, moneywiz_diagnose,
    moneywiz_edit, moneywiz_ledger, net_total, summarize, transfers, write_private,
};

const USAGE: &str = "\
usage: cashcast-engine COMMAND [--home DIR] [--today YYYY-MM-DD]

  import       Reads every file in DIR/inbox and prints the import report:
               files, accounts, pay, categories and data checks. Writes
               DIR/data/summary.json (aggregates) and DIR/data/review.md
               (private payee samples for the owner only).
  totals       Prints sums per account and per category.
  holdings     Reads the investment and crypto ledgers in DIR/inbox (Kraken,
               Wealthsimple activity, E*TRADE, crypto wallet CSVs) and
               prints holdings, average cost (ACB) and realized gains per
               tax year. Writes DIR/data/holdings.json (aggregates).
  first-error  Prints the first unreadable row (or file) and nothing else.
  moneywiz status
               Lists the MoneyWiz accounts and the export each one follows.
  moneywiz sync [--apply] [--resend]
               Compares MoneyWiz with the bank and card exports. With
               --apply, hands the missing rows to MoneyWiz (moneywiz:// links)
               and writes DIR/out/moneywiz-fixes.md for the owner.
  moneywiz edits [--fixes] [--account NAME [--archived yes|no] [--net-worth yes|no]]
                 [--accounts-file FILE]
               Resolves DIR/inbox/moneywiz-edits.toml (and with --fixes the
               wrong amounts and opening balances a sync finds) to exact
               MoneyWiz rows. Writes DIR/data/moneywiz-plan.json for the
               Core Data writer and prints counts. --archived archives the
               account NAME, or shows it again (no). --net-worth counts it
               in MoneyWiz's net worth (yes) or leaves it out (no).
               --accounts-file sets both flags for many accounts at once:
               [[account]] tables with name, net_worth and archived.
  moneywiz verify-edits [--db FILE]
               Checks that the MoneyWiz database (or FILE, a test copy)
               holds every change in DIR/data/moneywiz-plan.json.
  moneywiz coverage [--connectors DIR]
               The share of MoneyWiz rows (not cash) that the inbox exports
               match, per account, with the gap of each: counts only.
  moneywiz db  Prints the path of the MoneyWiz database.
  moneywiz categories [list|json|suggest|new [--name N] [--ops FILE]|plan [--rollback]|commit [--backup DIR]]
               list: the category tree with types and row counts, and the
               migrations in DIR/inbox/moneywiz-migrations/. suggest: writes
               proposed changes as the next migration file. new: an empty
               migration for the current tree. plan: the next pending
               migration (or the rollback of the last applied one) as
               DIR/data/moneywiz-plan.json, refused when the tree drifted.
               commit: records it in DIR/data/moneywiz-migrations.json after
               a verified write.
  columns      Prints each inbox file's header names and the shape of its
               first lines (date, num, empty, masked text). No values.
  invest-plan --input FILE
               Ranks investment moves from FILE (aggregates the assistant
               writes: values per account, cost bases, room, rates, evidence
               facts, overrides). Prints JSON with the Markdown plan.
  transfers --balance ID=AMOUNT ...
               Plans the e-Transfers that bring each bank in DIR/profile.toml
               to its keep amount (plus its card's paydown), at most the daily
               limit per sending account, in amounts quick to type.

  cards --catalog FILE [--balance CARD=AMOUNT ...] [--pending CARD=TASK ...]
               Which card to use now per spending category: cap used so far
               in each card's cap period (from the inbox rows), cap left and
               its reset date, rent charges counted, and credit left.

  charges --merchants FILE [find WORD]
               Unexpected charges across every inbox account: duplicate
               subscriptions, new recurring charges (last 60 days), price
               rises over 10% and charges after a pause. With find WORD,
               every charge series of the merchants matching WORD, per
               account. FILE is knowledge/data/merchants.toml (aliases).
               Names merchants and amounts: for the owner only.

  net-total --input FILE
               The net total (all you have minus all you owe) from the
               aggregate items in FILE, its trend (saved one point a day in
               DIR/data/net-total-history.json), and the options in FILE
               ranked by their effect on it. Options that break a boundary in
               [boundaries] of DIR/profile.toml are refused, with the reason.
               Prints JSON with the Markdown report.

DIR defaults to $CASHCAST_HOME, then ./private. Settings come from
DIR/cashcast.toml when it exists.";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("cli") {
        std::process::exit(cashcast_engine::core::cli::run(&args[1..]));
    }
    // `pdf-columns FILE`: the masked outline of one PDF statement anywhere
    // (a file in Downloads that `fetch collect` skips). Layout words and cell
    // shapes only, never a value or a name.
    if args.first().map(String::as_str) == Some("pdf-columns") {
        let path = args.get(1).ok_or("pdf-columns needs a FILE")?;
        print!(
            "{}",
            cashcast_engine::pdf::columns(std::path::Path::new(path))
        );
        return Ok(());
    }
    if args.first().map(String::as_str) == Some("proof") {
        std::process::exit(cashcast_engine::proof::main(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("health") {
        std::process::exit(cashcast_engine::core::health::main());
    }
    if args.first().map(String::as_str) == Some("forecast-run") {
        std::process::exit(cashcast_engine::forecast::main(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("strategy-sections") {
        std::process::exit(cashcast_engine::strategy::sections_main(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("web-get") {
        std::process::exit(web_get(&args[1..]));
    }
    if args.first().map(String::as_str) == Some("xlsx-cells") {
        let path = args.get(1).ok_or("usage: xlsx-cells FILE")?;
        print!(
            "{}",
            cashcast_engine::forecast::book::dump_xlsx(std::path::Path::new(path))?
        );
        return Ok(());
    }
    let Some(command) = args.first() else {
        println!("{USAGE}");
        return Ok(());
    };
    let flag = |name: &str| args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone());
    let home = PathBuf::from(
        flag("--home")
            .or_else(|| std::env::var("CASHCAST_HOME").ok())
            .unwrap_or_else(|| "private".into()),
    );
    let cfg = load_config(&home.join("cashcast.toml"))?;
    let inbox_dir = home.join("inbox");

    match command.as_str() {
        "import" => {
            let today = match flag("--today") {
                Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                    .map_err(|_| "--today must be YYYY-MM-DD")?,
                None => chrono::Local::now().date_naive(),
            };
            let inbox = inbox::load_dir(&inbox_dir, &cfg)?;
            let mut summary = summarize::summarize(&inbox, &cfg, today)?;
            // A group the file's own balance column cannot close: the MoneyWiz
            // balance may (a sync read; counts only).
            duplicate_balance::close_from_moneywiz(&mut summary, &inbox_dir, &cfg);
            let data = home.join("data");
            std::fs::create_dir_all(&data)
                .map_err(|e| format!("cannot create {}: {e}", data.display()))?;
            let json = serde_json::to_string_pretty(&summary).map_err(|e| format!("{e:?}"))?;
            write_private(&data.join("summary.json"), &json)?;
            write_private(
                &data.join("review.md"),
                &summarize::render_review(&inbox, &summary),
            )?;
            print!("{}", summarize::render(&summary));
            println!(
                "\nWrote data/summary.json. data/review.md is for the owner only; agents must not open it."
            );
        }
        "holdings" => {
            let holdings = ledger::load_dir(&inbox_dir, &cfg)?;
            let data = home.join("data");
            std::fs::create_dir_all(&data)
                .map_err(|e| format!("cannot create {}: {e}", data.display()))?;
            let json = serde_json::to_string_pretty(&holdings).map_err(|e| format!("{e:?}"))?;
            write_private(&data.join("holdings.json"), &json)?;
            print!("{}", ledger::render(&holdings));
            println!("\nWrote data/holdings.json.");
        }
        "totals" => {
            let inbox = inbox::load_dir(&inbox_dir, &cfg)?;
            print!("{}", inspect::render_totals(&inspect::totals(&inbox)));
        }
        "columns" => {
            for path in inbox::inbox_files(&inbox_dir)? {
                print!("{}", ledger::columns(&path));
            }
        }
        "first-error" => match inbox::first_problem(&inbox_dir, &cfg)? {
            None => println!("No unreadable rows."),
            Some(inbox::FirstProblem::File { file, error }) => {
                println!("{file}: the file cannot be read: {error}")
            }
            Some(inbox::FirstProblem::Row { file, row }) => {
                println!(
                    "{file}: {} records read OK. First error on line {}: {}",
                    row.records_before, row.line, row.reason
                );
                for (column, value) in &row.fields {
                    println!("  {column}: {value:?}");
                }
            }
        },
        "invest-plan" => {
            let path = flag("--input").ok_or("invest-plan needs --input FILE")?;
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?;
            println!("{}", invest_plan::run(&text)?);
        }
        "transfers" => {
            let path = home.join("profile.toml");
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            let today = match flag("--today") {
                Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                    .map_err(|_| "--today must be YYYY-MM-DD")?,
                None => chrono::Local::now().date_naive(),
            };
            let mut profile = transfers::parse(&text)?;
            if let Ok(catalog) = std::fs::read_to_string(knowledge::data_dir().join("savings.toml"))
            {
                profile.apply_catalog(&catalog, today);
            }
            if let Ok(banks) = std::fs::read_to_string(knowledge::data_dir().join("banks.toml")) {
                profile.apply_banks(&banks);
            }
            let mut balances = std::collections::BTreeMap::new();
            for w in args.windows(2).filter(|w| w[0] == "--balance") {
                let (id, amount) = w[1]
                    .split_once('=')
                    .ok_or("--balance takes ID=AMOUNT, like td-all-inclusive=1234.56")?;
                let cents = money::parse_cents(amount, '.')
                    .ok_or_else(|| format!("--balance {id}: not an amount"))?;
                balances.insert(id.to_string(), cents);
            }
            // Accounts with no balance today: the recorded, dated balance the
            // forecast uses (one cash definition), if it is at most 5 days old.
            let typed = std::fs::read_to_string(home.join("cashcast.toml"))
                .ok()
                .and_then(|t| t.parse::<toml::Table>().ok())
                .and_then(|t| {
                    t.get("balances")
                        .map(cashcast_engine::strategy::py::from_toml)
                })
                .unwrap_or(cashcast_engine::core::pyjson::Json::Obj(Vec::new()));
            let summary = std::fs::read_to_string(home.join("data").join("summary.json"))
                .ok()
                .and_then(|t| cashcast_engine::core::pyjson::loads(&t));
            let mut records = transfers::records_from(&profile, &typed, summary.as_ref(), today);
            // A record no newer than a refused read never fills that account.
            let refused = cashcast_engine::second_source::refused(&home, today);
            records.retain(|r| {
                refused
                    .get(&r.id)
                    .is_none_or(|(read, _)| r.date.is_some_and(|d| d > *read))
            });
            let (dated, record_notes) =
                transfers::fill_from_records(&profile.labels, &mut balances, &records, today);
            let mut unverified = cashcast_engine::fetch_run::unverified_for(&home, today);
            // A refusal that today's rows do not hold still says why it is not filled.
            for (id, (read, why)) in refused {
                if !balances.contains_key(&id)
                    && profile.holds(&id)
                    && !unverified.iter().any(|(x, _)| *x == id)
                {
                    unverified.push((id, format!("{why} (read {})", read.format("%-d %b"))));
                }
            }
            let unreadable = cashcast_engine::second_source::unreadable(&home);
            if balances.is_empty() {
                let mut why = String::from("give each balance you read: --balance ID=AMOUNT (ids: your profile's [[banking.accounts]] and [[wallet.cards]])");
                for (id, reason) in &unverified {
                    why += &format!(
                        "\n- {}",
                        transfers::unverified_line(&profile.labels, id, reason)
                    );
                }
                if let Some(line) = &unreadable {
                    why += &format!("\n- {line}");
                }
                return Err(why.into());
            }
            let mut plan = transfers::plan(&profile, &balances)?;
            plan.dated = dated;
            plan.record_notes = record_notes;
            plan.record_notes.extend(unreadable);
            plan.unverified = unverified;
            // Which balances the run read and which were given by hand.
            let verified = cashcast_engine::fetch_run::verified_in(&home, today);
            if !verified.is_empty() {
                let read: Vec<(&str, Option<i64>)> = verified
                    .iter()
                    .filter_map(|v| v.split_once('='))
                    .map(|(id, amount)| (id, money::parse_cents(amount, '.')))
                    .collect();
                for (id, _) in args
                    .windows(2)
                    .filter(|w| w[0] == "--balance")
                    .filter_map(|w| w[1].split_once('='))
                {
                    let cents = balances.get(id).copied();
                    let list = if read.contains(&(id, cents)) {
                        &mut plan.read
                    } else {
                        &mut plan.typed
                    };
                    list.push(id.to_string());
                }
            }
            print!("{}", transfers::render(&profile, &balances, &plan));
        }
        "net-total" => {
            let input_path =
                flag("--input").ok_or("--input FILE (data/net-total-input.json) is required")?;
            let read = |p: &Path| {
                std::fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))
            };
            let input = read(Path::new(&input_path))?;
            let profile = read(&home.join("profile.toml"))?;
            let data = home.join("data");
            let history_path = data.join("net-total-history.json");
            let history = std::fs::read_to_string(&history_path).ok();
            let (out, history) = net_total::run(&input, &profile, history.as_deref())?;
            std::fs::create_dir_all(&data)
                .map_err(|e| format!("cannot create {}: {e}", data.display()))?;
            write_private(&history_path, &history)?;
            println!("{out}");
        }
        "charges" => {
            let today = match flag("--today") {
                Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                    .map_err(|_| "--today must be YYYY-MM-DD")?,
                None => chrono::Local::now().date_naive(),
            };
            let path = flag("--merchants")
                .ok_or("--merchants FILE (knowledge/data/merchants.toml) is required")?;
            let aliases = charges::parse_aliases(
                &std::fs::read_to_string(&path).map_err(|e| format!("cannot read {path}: {e}"))?,
            )?;
            let inbox = inbox::load_dir(&inbox_dir, &cfg)?;
            let all = charges::series(&inbox.txns, &aliases);
            match args.iter().position(|a| a == "find") {
                Some(i) => {
                    let word = args.get(i + 1).ok_or("charges find WORD needs a word")?;
                    print!("{}", charges::render_find(&all, word));
                }
                None => {
                    let found = charges::findings(&all, today);
                    print!("{}", charges::render(&all, &found, today));
                }
            }
        }
        "cards" => {
            let today = match flag("--today") {
                Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                    .map_err(|_| "--today must be YYYY-MM-DD")?,
                None => chrono::Local::now().date_naive(),
            };
            let read = |p: &Path| {
                std::fs::read_to_string(p).map_err(|e| format!("cannot read {}: {e}", p.display()))
            };
            let catalog = read(Path::new(
                &flag("--catalog")
                    .ok_or("--catalog FILE (knowledge/data/credit_cards.toml) is required")?,
            ))?;
            let own = read(&home.join("knowledge").join("credit_cards.toml")).ok();
            let wallet =
                cards::parse(&read(&home.join("profile.toml"))?, &catalog, own.as_deref())?;
            if wallet.cards.is_empty() {
                return Err("no cards in [[wallet.cards]] of profile.toml".into());
            }
            let pairs = |name: &str| {
                args.windows(2)
                    .filter(|w| w[0] == name)
                    .map(|w| {
                        w[1].split_once('=')
                            .map(|(a, b)| (a.to_string(), b.to_string()))
                            .ok_or_else(|| format!("{name} takes CARD=VALUE"))
                    })
                    .collect::<Result<Vec<_>, String>>()
            };
            let mut balances = std::collections::BTreeMap::new();
            for (id, amount) in pairs("--balance")? {
                if !wallet.cards.iter().any(|c| c.id == id) {
                    return Err(format!("{id} is not a card in [[wallet.cards]]"));
                }
                let cents = money::parse_cents(&amount, '.')
                    .ok_or_else(|| format!("--balance {id}: not an amount"))?;
                balances.insert(id, cents);
            }
            let mut pending: std::collections::BTreeMap<String, Vec<String>> = Default::default();
            for (id, task) in pairs("--pending")? {
                pending.entry(id).or_default().push(task);
            }
            let inbox = inbox::load_dir(&inbox_dir, &cfg)?;
            let rows = summarize::summarize(&inbox, &cfg, today)?.charges;
            let report = cards::now(&wallet, &rows, &balances, &pending, today);
            if args.iter().any(|a| a == "bills") {
                let path = flag("--merchants")
                    .ok_or("--merchants FILE (knowledge/data/merchants.toml) is required")?;
                let aliases = charges::parse_aliases(&read(Path::new(&path))?)?;
                let all = charges::series(&inbox.txns, &aliases);
                let lines = bills::plan(&wallet, &report, &all, &inbox.txns, &aliases);
                print!("{}", bills::render(&wallet, &lines, today));
            } else if args.iter().any(|a| a == "missed") {
                let since = match flag("--since") {
                    Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                        .map_err(|_| "--since must be YYYY-MM-DD")?,
                    None => today - chrono::Days::new(7),
                };
                // MoneyWiz holds this week's card rows with their categories once
                // the sync ran; the forecast import ends at its last full month.
                let mw_rows = moneywiz::find_db(cfg.moneywiz.as_ref())
                    .and_then(|db| moneywiz::open(&db))
                    .map(|store| {
                        let links = cfg.moneywiz.as_ref().map(|m| m.accounts.clone());
                        cards::moneywiz_rows(&wallet, &store, &links.unwrap_or_default())
                    });
                let (rows, from) = match mw_rows {
                    Ok(r) if !r.is_empty() => (r, "MoneyWiz"),
                    Ok(_) => (
                        rows,
                        "the imported exports (no MoneyWiz rows on these cards)",
                    ),
                    Err(e) => (
                        rows,
                        if e.is_empty() {
                            "the imported exports"
                        } else {
                            "the imported exports (MoneyWiz not read)"
                        },
                    ),
                };
                let report = cards::now(&wallet, &rows, &balances, &pending, today);
                let (found, checked) = cards::missed(&wallet, &report, &rows, since);
                print!(
                    "{}",
                    cards::render_missed(&wallet, &found, &checked, since, today)
                );
                println!("\nRows read from {from}.");
            } else {
                print!("{}", cards::render(&wallet, &report));
            }
        }
        "moneywiz" => {
            let today = match flag("--today") {
                Some(d) => chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                    .map_err(|_| "--today must be YYYY-MM-DD")?,
                None => chrono::Local::now().date_naive(),
            };
            // The pair list and the "leave it as it is" entry read the inbox
            // and the config only: no MoneyWiz database, and nothing written to it.
            match args.get(1).map(String::as_str) {
                Some("transfers") => {
                    print!("{}", cashcast_engine::open_transfers::report(&home, today)?);
                    return Ok(());
                }
                Some("leave-transfer") => {
                    let pair = flag("--pair").ok_or("--pair \"A / B\" is required")?;
                    let dry = args.iter().any(|a| a == "--dry-run");
                    let line = if args.iter().any(|a| a == "--undo") {
                        cashcast_engine::open_transfers::undo(&home, &pair, dry)?
                    } else {
                        cashcast_engine::open_transfers::leave(&home, today, &pair, dry)?
                    };
                    println!("{line}");
                    return Ok(());
                }
                _ => {}
            }
            let db = moneywiz::find_db(cfg.moneywiz.as_ref())?;
            match args.get(1).map(String::as_str) {
                Some("status") => {
                    let store = moneywiz::open(&db)?;
                    let exports = inbox::load_exports(&inbox_dir, &cfg).ok();
                    print!(
                        "{}",
                        moneywiz::render_status(&store, exports.as_ref(), cfg.moneywiz.as_ref())
                    );
                }
                Some("sync") => {
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let apply = args.iter().any(|a| a == "--apply");
                    let resend = args.iter().any(|a| a == "--resend");
                    let result = moneywiz::sync_reviewed(
                        &db,
                        &exports,
                        &cfg,
                        &home,
                        today,
                        apply,
                        resend,
                        flag("--expect-edits").as_deref(),
                    )?;
                    let out = home.join("out");
                    std::fs::create_dir_all(&out)
                        .map_err(|e| format!("cannot create {}: {e}", out.display()))?;
                    if !result.fixes_md.is_empty() {
                        write_private(&out.join("moneywiz-fixes.md"), &result.fixes_md)?;
                    }
                    print!("{}", result.report);
                }
                Some("resync") => {
                    let day = |name: &str| -> Result<Option<chrono::NaiveDate>, String> {
                        flag(name)
                            .map(|d| {
                                chrono::NaiveDate::parse_from_str(&d, "%Y-%m-%d")
                                    .map_err(|_| format!("{name} must be YYYY-MM-DD"))
                            })
                            .transpose()
                    };
                    let store = moneywiz::open(&db)?;
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let plan = moneywiz::plan(&store, &exports, cfg.moneywiz.as_ref())?;
                    // A MoneyWiz account name stands for its export account.
                    let account = flag("--account").map(|a| {
                        plan.accounts
                            .iter()
                            .find(|ap| store.account(ap.mw).is_some_and(|m| m.name == a))
                            .map(|ap| ap.export_account.clone())
                            .unwrap_or(a)
                    });
                    print!(
                        "{}",
                        moneywiz_ledger::ask_resync(
                            &home.join("data"),
                            account,
                            day("--from")?,
                            day("--to")?,
                            today
                        )?
                    );
                }
                Some("income") => {
                    let store = moneywiz::open(&db)?;
                    let top = flag("--category").unwrap_or_else(|| "Employer".into());
                    print!(
                        "{}",
                        cashcast_engine::moneywiz_income::render(&store, &top, today, 24)
                    );
                }
                Some("budgets") if args.iter().any(|a| a == "--check") => {
                    let store = moneywiz::open(&db)?;
                    let budgets = moneywiz::budgets(&db)?;
                    print!(
                        "{}",
                        cashcast_engine::moneywiz_budgets::check(&store, &budgets, today)
                    );
                }
                Some("budgets") => {
                    let store = moneywiz::open(&db)?;
                    let tops: Vec<String> = flag("--category")
                        .map(|c| {
                            c.split(',')
                                .map(|s| s.trim().to_string())
                                .filter(|s| !s.is_empty())
                                .collect()
                        })
                        .unwrap_or_default();
                    let cut = match flag("--cut") {
                        Some(c) => c
                            .parse::<u32>()
                            .ok()
                            .filter(|c| *c < 100)
                            .ok_or("--cut is a whole percent from 0 to 99")?,
                        None => 15,
                    };
                    print!(
                        "{}",
                        cashcast_engine::moneywiz_budgets::render(&store, &tops, today, cut)
                    );
                }
                Some("fx-probe") => {
                    // `moneywiz probe --transfers`: counts and patterns only.
                    let store = moneywiz::open(&db)?;
                    let links = moneywiz::transfer_links(&db, &store)?;
                    print!(
                        "{}",
                        cashcast_engine::moneywiz_fx_probe::report(&db, &store, &links)?
                    );
                }
                Some("diagnose") => {
                    let store = moneywiz::open(&db)?;
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let plan = moneywiz::plan(&store, &exports, cfg.moneywiz.as_ref())?;
                    print!("{}", moneywiz_diagnose::render(&store, &exports, &plan));
                    if let Ok(h) = ledger::load_dir(&inbox_dir, &cfg) {
                        use cashcast_engine::moneywiz_invest as inv;
                        let empty = Default::default();
                        let map = cfg.moneywiz.as_ref().map_or(&empty, |m| &m.investments);
                        let empty_h = Default::default();
                        let held = cfg.moneywiz.as_ref().map_or(&empty_h, |m| &m.holdings);
                        let (adjust, problems) = inv::holding_adjustments(&h.trades, map, held);
                        let mut trades = h.trades.clone();
                        trades.extend(adjust);
                        let snaps = cashcast_engine::pdf::sunlife::snapshots(&inbox_dir);
                        let lot_problems = inv::statement_lots(&store, &mut trades, &snaps, map);
                        for p in problems.iter().chain(&lot_problems) {
                            println!("- {p}");
                        }
                        let rows = inv::compare(&store, &trades, map);
                        print!("{}", inv::render(&rows));
                        print!(
                            "{}",
                            inv::render_statement_checks(&inv::statement_checks(
                                &store, &snaps, map
                            ))
                        );
                        if let Some(m) = cfg.moneywiz.as_ref() {
                            let user = cashcast_engine::core::paths::resolve(None)
                                .map_err(|e| format!("{e:?}"))?;
                            let ok = cashcast_engine::core::consent::allowed(
                                &user,
                                "net:market-data",
                                today,
                            )
                            .unwrap_or(false);
                            if ok {
                                let mut tracked: Vec<String> = plan
                                    .accounts
                                    .iter()
                                    .filter_map(|ap| store.account(ap.mw).map(|a| a.name.clone()))
                                    .chain(m.investments.keys().cloned())
                                    .chain(m.balances.keys().map(|k| k.trim().to_string()))
                                    .collect();
                                tracked.sort();
                                tracked.dedup();
                                let mut price = |t: &str| {
                                    cashcast_engine::api::yahoo_price(&user, t, today)
                                        .ok()
                                        .flatten()
                                };
                                let r = cashcast_engine::moneywiz_networth::report(
                                    &store,
                                    &plan.accounts,
                                    &rows,
                                    &tracked,
                                    &m.tickers,
                                    &m.prices,
                                    &mut price,
                                );
                                print!("{}", cashcast_engine::moneywiz_networth::render(&r));
                            } else {
                                println!(
                                    "\nNet worth at market prices needs consent `net:market-data` (only ticker symbols leave this Mac): run `bin/cashcast consent grant net:market-data` in Terminal."
                                );
                            }
                        }
                        print!("{}", inv::render_unmapped(&inv::unmapped(&h.trades, map)));
                        print!("{}", inv::render_ambiguous(&inv::ambiguous(&h.trades, map)));
                    }
                }
                Some("categorize") => {
                    let store = moneywiz::open(&db)?;
                    if args.iter().any(|a| a == "--park-applied") {
                        let path = inbox_dir.join(moneywiz_edit::EDITS_FILE);
                        if moneywiz_categorize::park_applied(&store, &path)? {
                            println!("Archived the fully applied edits. Nothing new was staged.");
                        } else {
                            println!("No edits file to archive.");
                        }
                        return Ok(());
                    }
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let plan = moneywiz::plan(&store, &exports, cfg.moneywiz.as_ref())?;
                    let data = home.join("data");
                    let mut record = moneywiz_categorize::load_record(&data);
                    // Seeds the record from a backup made before an earlier run.
                    if let Some(i) = args.iter().position(|a| a == "--record-since") {
                        let dir = args
                            .get(i + 1)
                            .ok_or("--record-since needs a backup folder")?;
                        let before = std::fs::read_dir(dir)
                            .map_err(|e| format!("cannot read {dir}: {e}"))?
                            .flatten()
                            .map(|e| e.path())
                            .find(|p| p.extension().is_some_and(|x| x == "sqlite"))
                            .ok_or("no .sqlite file in that backup folder")?;
                        let found =
                            moneywiz_categorize::record_since(&moneywiz::open(&before)?, &store);
                        let n = found.len();
                        record.extend(found);
                        moneywiz_categorize::save_record(&data, &record)?;
                        println!(
                            "Recorded {n} rows cashcast categorized since that backup ({} in all).",
                            record.len()
                        );
                        return Ok(());
                    }
                    let (picks, left) =
                        moneywiz_categorize::picks_with(&store, &exports, &plan, &record);
                    if args.iter().any(|a| a == "--check") {
                        let ([(pn, pr), (gn, gr)], misses) =
                            moneywiz_categorize::check_misses(&store, &exports, &plan, &record);
                        let pct = |r: usize, n: usize| if n == 0 { 0 } else { r * 100 / n };
                        println!(
                            "# MoneyWiz categorize check\n\nEvery 5th row you categorized was hidden and predicted from the rest.\n\n| Source | Rows | Same as yours |\n|---|---:|---:|\n| Your rows for the same payee | {pn} | {}% |\n| Engine guess | {gn} | {}% |",
                            pct(pr, pn),
                            pct(gr, gn)
                        );
                        let (with, need) = moneywiz::category_coverage(&store, &plan);
                        println!(
                            "\nSynced rows with a category: {with} of {need} ({}%).",
                            pct(with, need)
                        );
                        let changed = picks.iter().filter(|p| !p.row.category.is_empty()).count();
                        println!(
                            "Rows cashcast categorized: {} ({} the rule still picks, {changed} it would change, {} it is unsure of now).",
                            left.agree + changed + left.unsure,
                            left.agree,
                            left.unsure
                        );
                        if !misses.is_empty() {
                            println!(
                                "\nMost common misses:\n\n| Your category | Picked | Rows |\n|---|---|---:|"
                            );
                            for (yours, picked, n) in misses {
                                println!("| {yours} | {picked} | {n} |");
                            }
                        }
                        return Ok(());
                    }
                    let written = if args.iter().any(|a| a == "--dry-run") {
                        None
                    } else {
                        let r = moneywiz_categorize::write_edits_into(
                            &store,
                            &picks,
                            &inbox_dir.join(moneywiz_edit::EDITS_FILE),
                            Some(&mut record),
                        )?;
                        moneywiz_categorize::save_record(&data, &record)?;
                        Some(r)
                    };
                    print!("{}", moneywiz_categorize::render(&picks, &left, written));
                    if args.iter().any(|a| a == "--list") {
                        print!(
                            "{}",
                            moneywiz_categorize::render_picks(
                                &store, &picks, &exports, &plan, &record
                            )
                        );
                        print!("{}", moneywiz_categorize::render_left(&store, &left));
                    }
                }
                Some("coverage") => {
                    let store = moneywiz::open(&db)?;
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let dir = flag("--connectors").map(PathBuf::from).unwrap_or_else(|| {
                        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"))
                    });
                    let connectors = moneywiz_coverage::load_connectors(&dir);
                    let mut c = moneywiz_coverage::coverage(
                        &store,
                        &exports,
                        cfg.moneywiz.as_ref(),
                        &connectors,
                        today,
                    )?;
                    moneywiz_coverage::add_trades(&mut c, &store, &inbox_dir, &cfg, today);
                    print!("{}", moneywiz_coverage::render(&c, today));
                }
                Some("history") => {
                    use cashcast_engine::moneywiz_history as hist;
                    let parse_day = |name: &str, d: &str| {
                        chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d")
                            .map_err(|_| format!("{name} must be YYYY-MM-DD"))
                    };
                    // The start day: the flag, else the profile's, else the
                    // earliest MoneyWiz row (below, once the store is open).
                    let since_flag = match flag("--since") {
                        Some(d) => Some(parse_day("--since", &d)?),
                        None => None,
                    };
                    let by = match flag("--by").as_deref() {
                        None | Some("year") => hist::By::Year,
                        Some("month") => hist::By::Month,
                        Some(_) => return Err("--by is year or month".into()),
                    };
                    let large_cents = flag("--large")
                        .map(|n| {
                            n.replace(',', "")
                                .parse::<f64>()
                                .ok()
                                .filter(|v| *v > 0.0)
                                .map(|v| (v * 100.0).round() as i64)
                                .ok_or("--large is an amount such as 5000")
                        })
                        .transpose()?;
                    let dir = flag("--connectors").map(PathBuf::from).unwrap_or_else(|| {
                        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"))
                    });
                    let hist::Inputs { store, ctx, since } =
                        hist::load_inputs(&home, &cfg, since_flag, &dir, today)?;
                    let options = hist::Options {
                        since,
                        today,
                        by,
                        large_cents,
                    };
                    if args.iter().any(|a| a == "--rows-json") {
                        // The rows to decide on: bank text and account names,
                        // so only the owner's web app (its token) may ask.
                        let given = std::env::var("CASHCAST_OWNER_UI").unwrap_or_default();
                        let in_root = std::fs::canonicalize(&home).ok().is_some_and(|h| {
                            std::fs::canonicalize(cashcast_engine::core::paths::private_root())
                                .is_ok_and(|r| h.starts_with(r))
                        });
                        if !in_root || !cashcast_engine::tasks::start::owner_token_ok(&given) {
                            return Err("--rows-json is for the web app only (it shows bank text); use --check".into());
                        }
                        println!(
                            "{}",
                            hist::check_json(&hist::check(&store, &ctx, &options), true)
                        );
                    } else if args.iter().any(|a| a == "--check") {
                        print!(
                            "{}",
                            hist::render_check(&hist::check(&store, &ctx, &options), &options)
                        );
                    } else {
                        print!("{}", hist::render(&store, &ctx, &options));
                    }
                }
                // Rows with their bank text: only for the owner's web app, which passes
                // its access token as CASHCAST_OWNER_UI. Agents and the CLI get the
                // counts-only reports.
                Some("sync-view") => {
                    let given = std::env::var("CASHCAST_OWNER_UI").unwrap_or_default();
                    // The token is checked against private_root()/out/web.json, which
                    // CASHCAST_PRIVATE moves: the home must sit under that same root, so a
                    // forged root cannot unlock a real user's rows.
                    let in_root = std::fs::canonicalize(&home).ok().is_some_and(|h| {
                        std::fs::canonicalize(cashcast_engine::core::paths::private_root())
                            .is_ok_and(|r| h.starts_with(r))
                    });
                    if !in_root || !cashcast_engine::tasks::start::owner_token_ok(&given) {
                        return Err("sync-view is for the web app only (it shows bank text); use moneywiz sync --dry-run".into());
                    }
                    let exports = inbox::load_exports(&inbox_dir, &cfg)?;
                    let dir = flag("--connectors").map(PathBuf::from).unwrap_or_else(|| {
                        PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"))
                    });
                    let connectors = moneywiz_coverage::load_connectors(&dir);
                    let store = moneywiz::open(&db)?;
                    let v = cashcast_engine::moneywiz_view::view(
                        &store,
                        &exports,
                        &cfg,
                        &home,
                        &connectors,
                        today,
                    )?;
                    println!("{v}");
                }
                Some("db") => println!("{}", db.display()),
                Some("categories") => {
                    use cashcast_engine::moneywiz_categories;
                    let store = moneywiz::open(&db)?;
                    let out = match args.get(2).map(String::as_str) {
                        None | Some("list") => moneywiz_categories::render_list(&store, &home)?,
                        Some("suggest") => moneywiz_categories::write_suggestions(
                            &store,
                            &home,
                            &today.to_string(),
                        )?,
                        Some("json") => moneywiz_categories::view_json(&store, &home)? + "\n",
                        Some("new") => match flag("--ops") {
                            Some(file) => {
                                let text = std::fs::read_to_string(&file)
                                    .map_err(|e| format!("cannot read {file}: {e}"))?;
                                let ops: Vec<moneywiz_categories::Op> = serde_json::from_str(&text)
                                    .map_err(|e| {
                                        format!("the picked changes are not valid: {e}")
                                    })?;
                                moneywiz_categories::write_ops(
                                    &store,
                                    &home,
                                    flag("--name").as_deref(),
                                    &ops,
                                )?
                            }
                            None => moneywiz_categories::new_file(
                                &store,
                                &home,
                                flag("--name").as_deref(),
                            )?,
                        },
                        Some("plan") => moneywiz_categories::plan(
                            &store,
                            &home,
                            args.iter().any(|a| a == "--rollback"),
                        )?,
                        Some("commit") => {
                            moneywiz_categories::commit(&store, &home, flag("--backup"))?
                        }
                        _ => USAGE.to_string() + "\n",
                    };
                    print!("{out}");
                }
                Some("edits") => {
                    let card_only = args.iter().any(|a| a == "--card-payments-only");
                    if card_only {
                        if args.iter().filter(|a| a.starts_with("--")).any(|a| {
                            !matches!(a.as_str(), "--card-payments-only" | "--home" | "--today")
                        }) {
                            return Err("Card payments cannot be mixed with other edits.".into());
                        }
                        moneywiz_edit::check_no_pending_edits(&inbox_dir)?;
                    }
                    let store = moneywiz::open(&db)?;
                    // CASHCAST_MONEYWIZ_EDITS: an edits file outside the inbox, such as the
                    // owner's answers an agent wrote down (agents never write the inbox).
                    let edits_path = std::env::var_os("CASHCAST_MONEYWIZ_EDITS")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| inbox_dir.join(moneywiz_edit::EDITS_FILE));
                    // `--expect-edits`: apply only the files a preview read.
                    let (mut file, previewed_accounts) = match flag("--expect-edits") {
                        Some(want) => moneywiz_edit::load_previewed(
                            &edits_path,
                            flag("--accounts-file").as_deref().map(Path::new),
                            &want,
                        )?,
                        None => (moneywiz_edit::load(&edits_path)?, None),
                    };
                    if !file.recategorize.is_empty() {
                        // Match a typed row by the bank's name for it too.
                        // No exports or no plan: match MoneyWiz's own text only.
                        if let Ok(ex) = inbox::load_exports(&inbox_dir, &cfg)
                            && let Ok(p) = moneywiz::plan(&store, &ex, cfg.moneywiz.as_ref())
                        {
                            file.bank_text = moneywiz_edit::bank_text(&ex.txns, &p);
                        }
                    }
                    // A moved link or a delete from the page needs bank proof,
                    // read the way the page reads it.
                    if file
                        .row
                        .iter()
                        .any(|r| r.relink_from.is_some() || r.copy_of.is_some())
                    {
                        let dir = flag("--connectors").map(PathBuf::from).unwrap_or_else(|| {
                            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"))
                        });
                        file.relink_proof = cashcast_engine::moneywiz_history::edit_proof(
                            &home, &cfg, &store, &dir, today,
                        )?;
                    }
                    let exports;
                    let mut payment_exports = None;
                    let sync_plan;
                    // The evidence rule 2 read, for the reasons the preview prints.
                    let mut pair_state: Option<(
                        cashcast_engine::moneywiz_auto_settle::Evidence,
                        cashcast_engine::moneywiz_auto_pairs::PairEvidence,
                        std::collections::HashMap<i64, moneywiz::LinkState>,
                    )> = None;
                    let fixes = if card_only || args.iter().any(|a| a == "--fixes") {
                        exports = inbox::load_exports(&inbox_dir, &cfg)?;
                        let mut plan =
                            moneywiz::plan_unchecked(&store, &exports, cfg.moneywiz.as_ref())?;
                        moneywiz::add_pending_trades(&mut plan, &store, &exports, &cfg, &home);
                        // Held accounts (the sync gate) get no edits either.
                        let mode = moneywiz::mode(cfg.moneywiz.as_ref())?;
                        let held = moneywiz::drop_held(&mut plan, &store, &exports, mode);
                        // One line per marked pair that gets no repair, with the
                        // gate that stopped it (counts and names only). The plan
                        // is built again: `drop_held` already took the held
                        // accounts out of the first one.
                        if !card_only && let Ok(full) =
                            moneywiz::plan_unchecked(&store, &exports, cfg.moneywiz.as_ref())
                        {
                            let names: Vec<String> = held.iter().map(|h| h.0.clone()).collect();
                            // Excluded by the config's `[accounts]` (an exact name,
                            // or the longest `prefix*` that fits).
                            let excluded = |name: &str| {
                                cfg.accounts
                                    .get(name)
                                    .or_else(|| {
                                        cfg.accounts
                                            .iter()
                                            .filter_map(|(k, v)| Some((k.strip_suffix('*')?, v)))
                                            .filter(|(p, _)| name.starts_with(p))
                                            .max_by_key(|(p, _)| p.len())
                                            .map(|(_, v)| v)
                                    })
                                    .is_some_and(|v| v.trim().eq_ignore_ascii_case("excluded"))
                            };
                            for line in moneywiz::pair_gates(
                                &store,
                                &exports.txns,
                                &full,
                                &names,
                                &excluded,
                            ) {
                                println!("{line}");
                            }
                            // The rows the statistics check leaves open, each in
                            // one bucket (read-only; counts and names only).
                            if let Ok(dir) = inbox::load_dir(&inbox_dir, &cfg)
                                && let Ok(s) = summarize::summarize(&dir, &cfg, today)
                            {
                                for line in moneywiz::leftover_report(
                                    &store,
                                    &dir.txns,
                                    &exports.txns,
                                    &full,
                                    &s.left_over,
                                    &moneywiz::transfer_links(&db, &store).unwrap_or_default(),
                                    &names,
                                    &excluded,
                                ) {
                                    println!("{line}");
                                }
                            }
                        }
                        for (account, reason) in held {
                            eprintln!("Held, no edits: {account}: {reason}");
                        }
                        // A pair is deleted only when the next sync adds that
                        // exact pair back as one transfer.
                        let skipped = moneywiz::drop_unsafe_pairs(
                            &mut plan,
                            &store,
                            &exports,
                            cfg.moneywiz.as_ref(),
                        );
                        if skipped > 0 {
                            println!(
                                "{skipped} transfer pairs left alone: the next sync would not add them back as one transfer."
                            );
                        }
                        payment_exports = Some(&exports);
                        sync_plan = plan;
                        Some((exports.txns.as_slice(), &sync_plan))
                    } else {
                        None
                    };
                    let blocked = moneywiz_edit::link_blocked(&store, cfg.moneywiz.as_ref());
                    let no_evidence = cashcast_engine::moneywiz_refund_fix::no_evidence_accounts(
                        &store,
                        cfg.moneywiz.as_ref(),
                    );
                    let mut resolved =
                        moneywiz_edit::resolve_full(&store, &file, fixes, &blocked, &no_evidence);
                    if card_only {
                        // Keep all exclusions and conflicts from the normal sync plan.
                        // Start the writer plan afresh so it can only contain Rule 1.
                        let (bank, sync) = fixes.ok_or("No card payment evidence.")?;
                        let exports = payment_exports.ok_or("No card payment exports.")?;
                        let links = moneywiz::transfer_links(&db, &store)?;
                        let taken = resolved
                            .plan
                            .rows
                            .iter()
                            .map(|r| r.gid.clone())
                            .chain(resolved.plan.to_transfers.iter().flat_map(|t| {
                                std::iter::once(t.gid.clone()).chain(t.from_gid.clone())
                            }))
                            .collect();
                        let barred: Vec<&str> = cfg
                            .moneywiz
                            .iter()
                            .flat_map(|m| {
                                m.gift_accounts
                                    .keys()
                                    .chain(m.not_tracked.keys())
                                    .chain(m.retire.keys())
                                    .chain(m.merge.keys())
                                    .chain(m.merge.values())
                            })
                            .map(String::as_str)
                            .collect();
                        use cashcast_engine::moneywiz_auto_settle as settle;
                        let mut ev =
                            settle::Evidence::from_plan(&store, bank, sync, &barred, taken);
                        ev.barred.extend(&blocked);
                        let settled =
                            settle::issuer_card_payments(&store, &links, &ev, exports, sync);
                        resolved = moneywiz_edit::resolve(&store, &Default::default(), None);
                        for line in settle::apply(&store, &settled, &mut resolved.plan) {
                            println!("{line}");
                        }
                    }
                    if args.iter().any(|a| a == "--fixes") {
                        if let (Ok(h), Some(m)) =
                            (ledger::load_dir(&inbox_dir, &cfg), cfg.moneywiz.as_ref())
                        {
                            use cashcast_engine::moneywiz_invest as inv;
                            let (adjust, held_problems) =
                                inv::holding_adjustments(&h.trades, &m.investments, &m.holdings);
                            let mut trades = h.trades.clone();
                            trades.extend(adjust);
                            resolved.problems.extend(held_problems);
                            let snaps = cashcast_engine::pdf::sunlife::snapshots(&inbox_dir);
                            resolved.problems.extend(inv::statement_lots(
                                &store,
                                &mut trades,
                                &snaps,
                                &m.investments,
                            ));
                            // Opening shares go to 0 (the broker file holds every
                            // trade), so the trade fixes count the rows alone.
                            let mut store = store.clone();
                            let held = std::mem::take(&mut store.holdings);
                            let rows = inv::compare(&store, &trades, &m.investments);
                            // Market prices (consent `net:market-data`): MoneyWiz
                            // values a holding at its own price per share.
                            let user = cashcast_engine::core::paths::resolve(None).ok();
                            let quotes = user.as_ref().is_some_and(|u| {
                                cashcast_engine::core::consent::allowed(u, "net:market-data", today)
                                    .unwrap_or(false)
                            });
                            let mut price = |t: &str| {
                                user.as_ref().and_then(|u| {
                                    cashcast_engine::api::yahoo_price(u, t, today)
                                        .ok()
                                        .flatten()
                                })
                            };
                            // A US share held in a CAD account keeps its US
                            // listing, not a CDR of the same symbol.
                            let tickers = if quotes {
                                let held: Vec<_> = rows
                                    .iter()
                                    .filter_map(|r| {
                                        let a =
                                            store.accounts.iter().find(|a| a.name == r.account)?;
                                        Some((
                                            r.symbol.clone(),
                                            a.currency.clone(),
                                            r.last_price.map(|(_, p)| p),
                                        ))
                                    })
                                    .collect();
                                cashcast_engine::moneywiz_networth::us_listings(
                                    &held, &m.tickers, &mut price,
                                )
                            } else {
                                m.tickers.clone()
                            };
                            resolved.plan.holdings = held
                                .iter()
                                .filter_map(|o| {
                                    let a = store.accounts.iter().find(|a| a.pk == o.account)?;
                                    let mapped = rows.iter().any(|r| r.account == a.name);
                                    if !mapped && !m.merge.contains_key(&a.name) {
                                        return None;
                                    }
                                    // A price read on the site needs no quote,
                                    // so no consent.
                                    let set = mapped
                                        .then(|| {
                                            cashcast_engine::moneywiz_networth::set_price(
                                                &o.symbol, &m.prices,
                                            )
                                        })
                                        .flatten();
                                    let quoted = (set.is_none() && quotes && mapped)
                                        .then(|| {
                                            cashcast_engine::moneywiz_networth::holding_price(
                                                &o.symbol,
                                                &a.currency,
                                                &tickers,
                                                &m.prices,
                                                &mut price,
                                            )
                                        })
                                        .flatten();
                                    let market = set
                                        .or(quoted)
                                        // No quote: the broker's last trade, as diagnose
                                        // values it.
                                        .or_else(|| {
                                            rows.iter()
                                                .find(|r| {
                                                    r.account == a.name
                                                        && inv::norm(&r.symbol)
                                                            == inv::norm(&o.symbol)
                                                })
                                                .and_then(|r| r.last_price.map(|(_, p)| p))
                                        })
                                        .filter(|p| (p - o.price).abs() > p * 1e-3);
                                    // MoneyWiz quotes the bare symbol: name the listing.
                                    let symbol = mapped
                                        .then(|| {
                                            cashcast_engine::moneywiz_networth::quote_symbol(
                                                &o.symbol,
                                                &a.currency,
                                                &tickers,
                                                &m.prices,
                                            )
                                        })
                                        .flatten();
                                    // A listing with no live quote (SPY.TO): a name
                                    // MoneyWiz cannot quote, so it keeps our price.
                                    let symbol =
                                        if quotes && mapped && set.is_none() && quoted.is_none() {
                                            cashcast_engine::moneywiz_networth::no_quote_name(
                                                symbol.as_deref().unwrap_or(&o.symbol),
                                            )
                                            .or(symbol)
                                        } else {
                                            symbol
                                        };
                                    (o.shares != 0.0 || market.is_some() || symbol.is_some()).then(
                                        || moneywiz_edit::HoldingEdit {
                                            gid: o.gid.clone(),
                                            expect_opening: o.shares,
                                            opening: 0.0,
                                            price: market,
                                            expect_price: o.price,
                                            symbol,
                                        },
                                    )
                                })
                                .collect();
                            let (adds, deletes) =
                                inv::trade_fixes(&store, &rows, m.bank_wins.unwrap_or(false));
                            resolved.plan.trades = adds;
                            resolved.plan.rows.extend(deletes);
                        }
                        if let Some(m) = cfg.moneywiz.as_ref() {
                            let taken: std::collections::HashSet<String> =
                                resolved.plan.rows.iter().map(|e| e.gid.clone()).collect();
                            let (moves, problems) = moneywiz_edit::merge_edits(
                                &store,
                                &m.merge,
                                &m.investments,
                                &taken,
                            );
                            resolved.plan.rows.extend(moves);
                            resolved.problems.extend(problems);
                            let taken: std::collections::HashSet<String> =
                                resolved.plan.rows.iter().map(|e| e.gid.clone()).collect();
                            resolved
                                .plan
                                .rows
                                .extend(moneywiz_edit::retire_edits(&store, &m.retire, &taken));
                            let problems = moneywiz_edit::balance_edits(
                                &store,
                                &m.balances,
                                &mut resolved.plan,
                            );
                            resolved.problems.extend(problems);
                        }
                        // Rule 1 of the auto-settle rules: card payments the
                        // bank proves (`moneywiz_auto_settle`). Last of the row
                        // edits, so it skips a row another edit changes.
                        if let (Some((bank, sync)), Ok(links)) =
                            (fixes, moneywiz::transfer_links(&db, &store))
                        {
                            let barred: Vec<&str> = cfg
                                .moneywiz
                                .iter()
                                .flat_map(|m| m.gift_accounts.keys().chain(m.not_tracked.keys()))
                                .map(String::as_str)
                                .collect();
                            let taken = resolved
                                .plan
                                .rows
                                .iter()
                                .map(|r| r.gid.clone())
                                .chain(resolved.plan.to_transfers.iter().flat_map(|t| {
                                    std::iter::once(t.gid.clone()).chain(t.from_gid.clone())
                                }))
                                .collect();
                            let ev = cashcast_engine::moneywiz_auto_settle::Evidence::from_plan(
                                &store, bank, sync, &barred, taken,
                            );
                            let settled = cashcast_engine::moneywiz_auto_settle::card_payments_with_exports(
                                &store, &links, &ev, payment_exports.map(|b| (b, sync)),
                            );
                            for line in cashcast_engine::moneywiz_auto_settle::apply(
                                &store,
                                &settled,
                                &mut resolved.plan,
                            ) {
                                println!("{line}");
                            }
                            // A link between two different amounts: two moves
                            // read as one (`moneywiz_split_link`).
                            let mut ev = ev;
                            ev.taken.extend(resolved.plan.to_transfers.iter().flat_map(|t| {
                                std::iter::once(t.gid.clone()).chain(t.from_gid.clone())
                            }));
                            ev.taken.extend(resolved.plan.relinks.iter().flat_map(|r| {
                                [r.gid.clone(), r.sender_gid.clone(), r.false_gid.clone()]
                            }));
                            let former = cfg
                                .moneywiz
                                .iter()
                                .flat_map(|m| m.prior_savings.iter())
                                .map(|p| p.prior_export.as_str())
                                .collect();
                            let exports = sync
                                .accounts
                                .iter()
                                .map(|ap| (ap.mw, ap.export_account.as_str()))
                                .collect::<Vec<_>>();
                            for line in cashcast_engine::moneywiz_split_link::apply(
                                cashcast_engine::moneywiz_split_link::find(
                                    &store, &links, &ev, bank, &exports, &former,
                                ),
                                &mut resolved.plan,
                            ) {
                                println!("{line}");
                            }
                        }
                        // Rule 2: two plain rows that are one move between the
                        // owner's accounts (`moneywiz_auto_pairs`). A pension
                        // account is the payroll rule's: it is left out here.
                        if let Some((bank, sync)) = fixes {
                            let barred: Vec<&str> = cfg
                                .moneywiz
                                .iter()
                                .flat_map(|m| {
                                    m.gift_accounts
                                        .keys()
                                        .chain(m.not_tracked.keys())
                                        .chain(m.payroll_clearing.keys())
                                })
                                .map(String::as_str)
                                .collect();
                            let taken = resolved
                                .plan
                                .rows
                                .iter()
                                .map(|r| r.gid.clone())
                                .chain(resolved.plan.to_transfers.iter().flat_map(|t| {
                                    std::iter::once(t.gid.clone()).chain(t.from_gid.clone())
                                }))
                                .collect();
                            let ev = cashcast_engine::moneywiz_auto_settle::Evidence::from_plan(
                                &store, bank, sync, &barred, taken,
                            );
                            let pe = cashcast_engine::moneywiz_auto_pairs::PairEvidence::from_plan(
                                bank,
                                sync,
                                &store,
                                cfg.moneywiz.as_ref(),
                                &Default::default(),
                            );
                            let links = moneywiz::transfer_links(&db, &store).unwrap_or_default();
                            let paired = cashcast_engine::moneywiz_auto_pairs::pairs(
                                &store, &ev, &pe, &links,
                            );
                            for line in cashcast_engine::moneywiz_auto_pairs::apply(
                                &store,
                                &paired,
                                &mut resolved.plan,
                            ) {
                                println!("{line}");
                            }
                            pair_state = Some((ev, pe, links));
                        }
                    }
                    // `--payroll` (also part of `--fixes`): payroll rows become transfers.
                    if let Some(m) = cfg.moneywiz.as_ref()
                        && args.iter().any(|a| a == "--fixes" || a == "--payroll")
                    {
                        // The "(member)" label may be only in the bank's text for the row.
                        let bank = if let Ok(ex) = inbox::load_exports(&inbox_dir, &cfg)
                            && let Ok(p) = moneywiz::plan(&store, &ex, cfg.moneywiz.as_ref())
                        {
                            moneywiz_edit::bank_text(&ex.txns, &p)
                        } else {
                            Default::default()
                        };
                        let (n, problems) = moneywiz_edit::payroll_edits(
                            &store,
                            &m.payroll_clearing,
                            &bank,
                            &mut resolved.plan,
                        );
                        resolved.problems.extend(problems);
                        if !m.payroll_clearing.is_empty() {
                            println!(
                                "Payroll rows: {} to transfers, {} unsure (left as they are), {} employer (stay income).",
                                n.converted, n.unsure, n.employer
                            );
                        }
                    }
                    // `--fixes`: refund, wrong-kind and no-category rows that one answer settles.
                    if args.iter().any(|a| a == "--fixes") {
                        let dir = flag("--connectors").map(PathBuf::from).unwrap_or_else(|| {
                            PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../connectors"))
                        });
                        match cashcast_engine::moneywiz_history::load_inputs(
                            &home, &cfg, None, &dir, today,
                        ) {
                            Ok(i) => {
                                // Every row, not the page's capped list.
                                let r = cashcast_engine::moneywiz_history::check_with_cap(
                                    &i.store,
                                    &i.ctx,
                                    &cashcast_engine::moneywiz_history::Options {
                                        since: i.since,
                                        today,
                                        by: cashcast_engine::moneywiz_history::By::Year,
                                        large_cents: None,
                                    },
                                    None,
                                );
                                let mut by_gid: std::collections::HashMap<String, usize> = resolved
                                    .plan
                                    .rows
                                    .iter()
                                    .enumerate()
                                    .map(|(j, e)| (e.gid.clone(), j))
                                    .collect();
                                let c = cashcast_engine::moneywiz_refund_fix::edits(
                                    &store,
                                    &i.ctx,
                                    &r.rows,
                                    &mut resolved.plan,
                                    &mut by_gid,
                                );
                                print!("{}", cashcast_engine::moneywiz_refund_fix::render(&c));
                                // Rule 2b: the same move in two currencies.
                                // `fx_ev` is the evidence as rule 2b sees it: every row
                                // another fix already changes is taken.
                                let mut fx_ev = pair_state.as_ref().map(|(ev, _, _)| ev.clone());
                                if let (Some((_, pe, links)), Some(fx_ev)) =
                                    (pair_state.as_ref(), fx_ev.as_mut())
                                {
                                    fx_ev
                                        .taken
                                        .extend(resolved.plan.rows.iter().map(|r| r.gid.clone()));
                                    fx_ev
                                        .taken
                                        .extend(resolved.plan.to_transfers.iter().flat_map(|t| {
                                            std::iter::once(t.gid.clone()).chain(t.from_gid.clone())
                                        }));
                                    let fx = cashcast_engine::moneywiz_auto_fx_pairs::fx_pairs(
                                        &store,
                                        &fx_ev.backed,
                                        &fx_ev.taken,
                                        &fx_ev.barred,
                                        pe,
                                        links,
                                        &i.ctx.rates,
                                    );
                                    for line in cashcast_engine::moneywiz_auto_fx_pairs::apply(
                                        &store,
                                        &fx,
                                        &mut resolved.plan,
                                    ) {
                                        println!("{line}");
                                    }
                                }
                                // Why each own-move candidate pair and each outlier
                                // row that reads like a move is not settled. Counts
                                // and fixed sentences only.
                                if let (Some((ev, pe, links)), Some(fx_ev)) =
                                    (pair_state.as_ref(), fx_ev.as_ref())
                                {
                                    use cashcast_engine::moneywiz_pair_reasons as why;
                                    let pairs = why::pair_reasons(
                                        &store,
                                        ev,
                                        fx_ev,
                                        pe,
                                        links,
                                        &i.ctx.rates,
                                        &r.pair_candidates,
                                    );
                                    let outliers = why::outlier_reasons(
                                        &store,
                                        ev,
                                        pe,
                                        links,
                                        &i.ctx.rates,
                                        &r.move_outliers,
                                    );
                                    for line in
                                        why::lines(r.pair_candidates.len(), &pairs, &outliers)
                                    {
                                        println!("{line}");
                                    }
                                }
                            }
                            Err(e) => println!(
                                "Refund, wrong-kind and no-category rows: not checked ({e})"
                            ),
                        }
                    }
                    // `--account NAME --archived yes|no`: archive the account,
                    // or show it again so the sync can add rows there.
                    let yes_no = |name: &str| -> Result<Option<bool>, String> {
                        match flag(name).as_deref() {
                            None => Ok(None),
                            Some("yes") => Ok(Some(true)),
                            Some("no") => Ok(Some(false)),
                            Some(_) => Err(format!("{name} takes yes or no")),
                        }
                    };
                    let archived = yes_no("--archived")?;
                    let net_worth = yes_no("--net-worth")?;
                    if let Some(path) = flag("--accounts-file") {
                        // Many accounts' flags in one plan, so one writer run.
                        if flag("--account").is_some() {
                            return Err("use --accounts-file or --account, not both".into());
                        }
                        let file = match previewed_accounts {
                            Some(file) => file,
                            None => moneywiz_edit::load_accounts(Path::new(&path))?,
                        };
                        let (archive, net_worth, already) =
                            moneywiz_edit::account_flag_edits(&store, &file)?;
                        resolved.plan.archive.extend(archive);
                        resolved.plan.net_worth.extend(net_worth);
                        resolved.flags_already += already;
                    } else if archived.is_some() || net_worth.is_some() {
                        let name = flag("--account")
                            .ok_or("--archived and --net-worth need --account NAME")?;
                        if let Some(v) = archived {
                            match moneywiz_edit::archive_edit(&store, &name, v) {
                                Ok(e) => resolved.plan.archive.push(e),
                                Err(p) => resolved.problems.push(p),
                            }
                        }
                        if let Some(v) = net_worth {
                            match moneywiz_edit::net_worth_edit(&store, &name, v) {
                                Ok(e) => resolved.plan.net_worth.push(e),
                                Err(p) => resolved.problems.push(p),
                            }
                        }
                    }
                    if args.iter().any(|a| a == "--budgets") {
                        // `budgets --fix`: tick what a budget misses, delete the named ones.
                        let del = cfg.moneywiz.as_ref().map(|m| m.budgets.delete.clone());
                        let (edits, problems) = cashcast_engine::moneywiz_budgets::fix_edits(
                            &store,
                            &moneywiz::budgets(&db)?,
                            &del.unwrap_or_default(),
                            today,
                        );
                        print!(
                            "{}",
                            cashcast_engine::moneywiz_budgets::render_fix(&edits, &problems)
                        );
                        resolved.plan.budgets = edits;
                    }
                    let data = home.join("data");
                    std::fs::create_dir_all(&data)
                        .map_err(|e| format!("cannot create {}: {e}", data.display()))?;
                    let json = serde_json::to_string_pretty(&resolved.plan)
                        .map_err(|e| format!("{e:?}"))?;
                    write_private(&data.join(moneywiz_edit::PLAN_FILE), &json)?;
                    print!(
                        "{}",
                        moneywiz_edit::render(
                            &resolved,
                            &format!("data/{}", moneywiz_edit::PLAN_FILE)
                        )
                    );
                    print!(
                        "{}",
                        moneywiz_edit::render_by_account(&store, &resolved.plan)
                    );
                }
                Some("verify-edits") => {
                    let target = flag("--db").map(PathBuf::from).unwrap_or(db);
                    let text =
                        std::fs::read_to_string(home.join("data").join(moneywiz_edit::PLAN_FILE))
                            .map_err(|_| "no edit plan: run `moneywiz edits` first")?;
                    let plan: moneywiz_edit::WriterPlan = serde_json::from_str(&text)
                        .map_err(|e| format!("the edit plan is damaged: {e}"))?;
                    let after = moneywiz::open(&target)?;
                    let (report, missing) = moneywiz_edit::verify(&after, &plan);
                    print!("{report}");
                    let links = moneywiz::transfer_links(&target, &after).unwrap_or_default();
                    let unlinked = moneywiz_edit::verify_links(&after, &plan, &links);
                    for line in &unlinked {
                        println!("{line}");
                    }
                    let fx_bad =
                        cashcast_engine::moneywiz_fx_verify::verify(&target, &after, &plan, &links);
                    for line in &fx_bad {
                        println!("{line}");
                    }
                    let missing = missing + unlinked.len() + fx_bad.len();
                    let (budget_report, budget_missing) =
                        cashcast_engine::moneywiz_budgets::verify_fix(&target, &plan.budgets);
                    print!("{budget_report}");
                    let missing = missing + budget_missing;
                    if missing > 0 {
                        return Err(format!("{missing} changes are not in the database"));
                    }
                }
                _ => println!("{USAGE}"),
            }
        }
        _ => println!("{USAGE}"),
    }
    Ok(())
}

fn load_config(path: &Path) -> Result<config::Config, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => config::parse(&text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(config::Config::default()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

/// `web-get PATH --today D`: one GET through the web handler, as the parity
/// check (`scripts/rust-parity.sh`) compares it with its goldens. The token is the running
/// server's (from `private/out/web.json`), so owner-only routes answer.
fn web_get(args: &[String]) -> i32 {
    let flag = |n: &str| args.windows(2).find(|w| w[0] == n).map(|w| w[1].clone());
    let (Some(path), Some(today)) = (args.first(), flag("--today")) else {
        return 2;
    };
    let Ok(today) = chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d") else {
        return 2;
    };
    let token = flag("--token").unwrap_or_default();
    let headers = vec![
        ("Host".to_string(), "127.0.0.1:1".to_string()),
        ("X-Cashcast-Token".to_string(), token.clone()),
    ];
    let (status, ctype, body) =
        cashcast_engine::web::handle("GET", path, &headers, &token, 1, today, b"");
    println!("{status} {ctype}");
    println!("{}", String::from_utf8_lossy(&body));
    eprint!("{}", cashcast_engine::profile::table());
    0
}
