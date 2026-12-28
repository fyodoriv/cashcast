//! The CLI parser, as Python's `cli.parser()` declared it, and the action
//! catalog generated from it (`bin/cashcast actions --json`, the web app's
//! Actions view). One source: a new command is an action the moment it exists.

use super::argparse::{Arg, Parser, Sub, Val};
use super::consent;
use super::pyjson::Json;

/// One line per command, in parser order.
pub const SUMMARY: [(&str, &str); 51] = [
    (
        "start",
        "set up, start the web app, refresh, and print what matters now (also: no command)",
    ),
    ("stop", "stop the web app that `bin/cashcast` started"),
    (
        "weekly",
        "the Sunday session in one run: fresh data, MoneyWiz, forecast, transfers, cards, charges, investing, tasks, and this week's moves",
    ),
    ("help", "print the command overview"),
    ("init", "create your data folder"),
    ("import", "read the exports in your inbox"),
    ("status", "import, then the forecast summary"),
    ("forecast", "import, then the month-by-month forecast"),
    (
        "backtest",
        "import, then the last forecast vs actual, a backtest per line, and the spending methods learned",
    ),
    (
        "numbers",
        "make an Apple Numbers copy of the forecast workbook",
    ),
    ("totals", "totals per category and month"),
    ("first-error", "print the first unreadable export row"),
    (
        "columns",
        "header names and masked cell shapes of each inbox file (no values)",
    ),
    (
        "holdings",
        "investments and crypto: quantity, cost base (ACB) and gains",
    ),
    (
        "actions",
        "list every action with its arguments (for agents: --json)",
    ),
    (
        "config",
        "show the settings and where each value comes from, or set one",
    ),
    ("users", "list, add or adopt people"),
    (
        "consent",
        "list, grant or revoke what may leave this computer",
    ),
    (
        "telemetry",
        "opt-in anonymous usage counts to PostHog EU: status, on, off, send (--dry-run shows the body)",
    ),
    ("strategy", "the full money plan (saved to out/strategy.md)"),
    (
        "net-total",
        "your net total (all you have minus all you owe), its trend, and the options ranked by what they add, inside your boundaries",
    ),
    ("review", "the monthly review and checklist"),
    ("budget", "the budget section"),
    ("tax", "rates, room and tax moves"),
    (
        "rrsp",
        "this year's RRSP contributions (Sun Life and others) against your deduction limit",
    ),
    ("alternatives", "cheaper cards, banks and services"),
    ("payments", "fees, interest and recurring payments"),
    (
        "spending",
        "spending checkup: more than usual, spend vs earn, interest and fees paid",
    ),
    (
        "invest-plan",
        "ranked investment moves: gain ranges, evidence, risk, cost and do-nothing (override in [invest])",
    ),
    (
        "invest",
        "long-term investing: core, placement and watchlist screen",
    ),
    (
        "reminders",
        "preview or sync your tasks to one Apple Reminders list",
    ),
    (
        "calendar",
        "preview or sync your dated deadlines to one Apple Calendar",
    ),
    (
        "tasks",
        "your open finance tasks: who does each (list), resolve what cashcast can and name every blocker (resolve), or record an agent check (verdict)",
    ),
    (
        "changes",
        "bank and card settings to change, ready for a browser session",
    ),
    (
        "transfers",
        "e-Transfers that bring each bank to its keep amount, from balances you read (daily limit, amounts quick to type)",
    ),
    (
        "charges",
        "unexpected charges on every account: duplicate subscriptions, new recurring charges, price rises, charges after a pause; find WORD lists one merchant's charges",
    ),
    (
        "jobs",
        "compare a job in two cities: what you would save a year after tax and living costs; pay facts come from careerbrew, or pass one offer with --pay and --city",
    ),
    (
        "grocery",
        "grocery prices per store: best pack per 100 g, substitutes, store totals with fees and promos, orders and spend per month",
    ),
    (
        "cards",
        "which card to use now per spending category: cap used and left, reset date, rent charges, credit left; missed totals charges that went on a card earning less; bills lists each recurring bill with the best card to move it to",
    ),
    (
        "optimize",
        "where new money goes to reach your target weights (you place the trades)",
    ),
    (
        "connectors",
        "the services cashcast knows, and how to export from each",
    ),
    ("action", "the safe steps for one service action, by risk"),
    (
        "api",
        "read balances or download exports through a service's API, or record balances read in the browser",
    ),
    (
        "fetch",
        "which exports are stale and how to get each (plan), move new downloads into the inbox unopened (collect), or download them with scripts, no AI on the page (run)",
    ),
    (
        "sync",
        "keep Reminders, Calendar and Notion in step (all, status, install hourly), or write the forecast to a Google Sheet",
    ),
    (
        "moneywiz",
        "compare, sync and fix MoneyWiz against your exports; income totals money in per month under one category; budgets proposes monthly rollover budgets below the last 12 months; history totals earned and spent per year or month since a start day, in one currency",
    ),
    ("notion", "import a Notion Markdown & CSV export, offline"),
    ("web", "run the web app in this terminal"),
    (
        "knowledge",
        "check, list, propose or refresh (live rates) the sourced facts",
    ),
    (
        "paperwork",
        "citizenship steps, presence count and official sources, sealed on this Mac (terminal only)",
    ),
    (
        "citizenship",
        "the guided citizenship application: answers, judges, proofs and the local evidence page (terminal only)",
    ),
];

/// Whole commands, or one choice of a command ("consent.grant"), that need a terminal.
const TERMINAL_ONLY: [(&str, &str); 7] = [
    (
        "paperwork",
        "paperwork is private: run `bin/cashcast paperwork` in Terminal on this Mac",
    ),
    (
        "citizenship",
        "the application holds ID numbers: run `bin/cashcast citizenship` in Terminal on this Mac",
    ),
    ("web", "it is the web app itself"),
    (
        "start",
        "it starts the web app you are using; run `bin/cashcast` in a terminal",
    ),
    (
        "stop",
        "it stops the web app you are using; run `bin/cashcast stop` in a terminal",
    ),
    (
        "consent.grant",
        "consent is typed into your own terminal, so no web page or agent can grant it",
    ),
    (
        "api.etrade-auth",
        "the E*TRADE code goes to a prompt in your own terminal",
    ),
];

const CONFIRM: [(&str, &str); 17] = [
    ("reminders.sync", "writes your tasks to Apple Reminders"),
    (
        "calendar.sync",
        "writes your dated deadlines to Apple Calendar",
    ),
    ("moneywiz.sync", "adds rows to MoneyWiz"),
    ("moneywiz.edit", "changes rows in MoneyWiz"),
    (
        "moneywiz.leave-transfer",
        "saves a decision in cashcast.toml (it never changes MoneyWiz)",
    ),
    ("sync.sheets", "writes the forecast to your Google Sheet"),
    (
        "sync.all",
        "writes your tasks to Reminders, Calendar and Notion, and records the ones you ticked done",
    ),
    (
        "sync.install",
        "adds a LaunchAgent that runs sync all every hour",
    ),
    ("sync.uninstall", "removes the hourly sync"),
    (
        "notion.import",
        "imports documents (with delete_source it deletes the export)",
    ),
    ("first-error", "shows one raw row of your data on screen"),
    ("consent.revoke", "turns off a consent you granted"),
    (
        "telemetry.send",
        "sends anonymous usage counts to PostHog EU (with consent net:usage-counts and a key)",
    ),
    (
        "tasks.resolve",
        "marks due tasks done that cashcast resolved itself (undo: changes undo ID)",
    ),
    ("users.add", "creates a person's data folder"),
    (
        "weekly",
        "adds and fixes MoneyWiz rows, marks resolved tasks done and writes them to Reminders, Calendar and Notion (--dry-run changes nothing)",
    ),
    (
        "users.adopt",
        "moves the single-user data folder into a person's folder",
    ),
];

const AGENT_NOTES: [(&str, &str); 12] = [
    (
        "grocery",
        "agents: follow skills/grocery-cart; fill carts in the owner's Chrome, never check out or pay",
    ),
    (
        "telemetry",
        "agents: ask the owner in chat before `telemetry send` (without --dry-run) or `telemetry on`",
    ),
    (
        "consent",
        "agents: never grant; give the owner the `consent grant SCOPE` command to run in a terminal",
    ),
    (
        "first-error",
        "agents: only with the owner's OK in chat and the agent:raw-row scope",
    ),
    (
        "changes",
        "agents: follow skills/bank-change; ask for a yes in chat right before each final click",
    ),
    (
        "tasks",
        "agents: use /cashcast-tasks; report every BLOCKED task to the owner, never call it done",
    ),
    (
        "action",
        "agents: money actions become reminders; never move money",
    ),
    (
        "optimize",
        "agents: show the plan; the owner places every trade",
    ),
    (
        "reminders",
        "agents: preview here; the owner runs `sync` in Terminal (the sandbox blocks osascript)",
    ),
    (
        "calendar",
        "agents: preview here; the owner runs `sync` in Terminal (the sandbox blocks osascript)",
    ),
    (
        "fetch",
        "agents: `fetch run` needs actions:site-fetch; it opens the bank sites with scripts, so never open or read those pages yourself",
    ),
    (
        "sync",
        "agents: run `sync status`; the owner runs `sync all` and `sync install` in Terminal (the sandbox blocks osascript and launchctl)",
    ),
];

const MARKET: &str = "use live market data (needs net:market-data)";

fn lookup(table: &[(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// The arguments of one command, in the order Python added them.
fn command_args(name: &str) -> Vec<Arg> {
    let s = |v: &str| Val::Str(v.to_string());
    match name {
        "actions" => vec![Arg::switch("--json").help("the catalog as JSON")],
        "config" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("show"))
                .choices(&["show", "set"]),
            Arg::positional("key")
                .maybe()
                .help("a setting key, for example web.port"),
            Arg::positional("value").maybe().help("the new value"),
        ],
        "users" => vec![
            Arg::positional("action").choices(&["list", "add", "adopt"]),
            Arg::positional("name")
                .maybe()
                .help("a short name (letters, digits)"),
            Arg::option("--province")
                .default(s(""))
                .help("two-letter province or territory, for example ON"),
            Arg::option("--display").help("the name shown in reports"),
        ],
        "consent" => {
            let scopes: Vec<&'static str> = consent::SCOPES.iter().map(|s| s.name).collect();
            vec![
                Arg::positional("action").choices(&["list", "grant", "revoke"]),
                Arg::positional("scope").maybe().choices(&scopes),
            ]
        }
        "telemetry" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("status"))
                .choices(&["status", "on", "off", "send"]),
            Arg::switch("--dry-run")
                .help("send: print the exact body with the key hidden; send nothing"),
        ],
        "strategy" => vec![
            Arg::option("--section")
                .append()
                .help("limit the report to one section id"),
            Arg::switch("--market").help(MARKET),
        ],
        "invest" => vec![Arg::switch("--market").help(MARKET)],
        "forecast" => vec![Arg::switch("--json-net-worth")
            .help("print only the net worth by month, as JSON")],
        "backtest" => vec![Arg::switch("--learn")
            .help("also print how the forecast learns: the method in use, the past forecasts scored, the last decision")],
        "weekly" => vec![
            Arg::switch("--after-fetch")
                .help("continue after checking sites individually; skip only the browser downloads"),
            Arg::switch("--status")
                .help("print the status of the latest weekly sync (one line, then one row per check) and run nothing else"),
            Arg::switch("--json").help("with --status: the same status as JSON"),
            Arg::switch("--dry-run")
                .help("show what MoneyWiz and the task list would change; change neither"),
            Arg::switch("--sync").help(
                "also write the week's tasks to Reminders and Calendar (default: only after you confirm)",
            ),
            Arg::option("--balance")
                .append()
                .metavar("ID=AMOUNT")
                .help("a balance read today on the bank or card site, for transfers and cards; repeat per account"),
        ],
        "reminders" | "calendar" => vec![Arg::positional("action").choices(&["preview", "sync"])],
        "tasks" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("list"))
                .choices(&["list", "resolve", "verdict"]),
            Arg::positional("id")
                .maybe()
                .help("verdict: the check's task id"),
            Arg::positional("result")
                .maybe()
                .choices(&["pass", "fail"])
                .help("verdict: what the evidence showed"),
            Arg::option("--reason").help(
                "verdict: what the evidence showed, in words; no amounts, balances or scores",
            ),
            Arg::option("--source")
                .choices(&["local", "browser"])
                .default(s("local"))
                .help("verdict: browser needs agent:browser-read"),
            Arg::switch("--json")
                .help("list: one JSON row per task (id, due, lane, step, risk)"),
        ],
        "changes" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("list"))
                .choices(&["list", "show", "done", "undo"]),
            Arg::positional("id")
                .maybe()
                .help("a change id from the list"),
        ],
        "transfers" => vec![
            Arg::option("--balance")
                .append()
                .metavar("ID=AMOUNT")
                .help("a balance read from the bank site; repeat per account or card"),
        ],
        "charges" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("check"))
                .choices(&["check", "find"]),
            Arg::positional("word")
                .maybe()
                .help("find: a merchant name or billing word, for example anthropic"),
        ],
        "jobs" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("compare"))
                .choices(&["compare"]),
            Arg::option("--role").help("for example web or ai-engineer"),
            Arg::option("--level").help("for example senior or staff"),
            Arg::option("--pay").help(
                "one offer: yearly pay before tax, in that city's currency (needs --city; careerbrew is not used)",
            ),
            Arg::option("--city").help("with --pay: the offer's city id, for example toronto"),
            Arg::switch("--salary-only").help("with --pay: the offer has no bonus or stock figure"),
            Arg::option("--home").help(
                "a pay row id to compare with (default: your [job]); `market` ignores your job and compares market rows",
            ),
            Arg::option("--rent").help("your monthly rent in CAD (default: rent.monthly)"),
            Arg::option("--spending")
                .help("all monthly spending in CAD, rent included (default: goals.monthly_spending)"),
            Arg::option("--rent-away").help("monthly rent in the other city, in its currency"),
            Arg::option("--fx").help("CAD per USD (default: the rate cashcast uses)"),
            Arg::option("--filing")
                .choices(&["single", "joint"])
                .help("US filing status (default single)"),
        ],
        "grocery" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("items"))
                .choices(&[
                    "items", "show", "best", "stale", "compare", "save", "fee", "fees", "order",
                    "orders", "prefs", "import",
                ]),
            Arg::positional("name")
                .maybe()
                .help("show, best: an item; fee, order: a store"),
            Arg::option("--items").help("stale, compare: items, comma-separated"),
            Arg::option("--file").help("save: a JSON array of {item, store, name, price, ...}"),
            Arg::option("--from").help("import: an older groceries.sqlite (left unchanged)"),
            Arg::option("--days")
                .int()
                .help("show, best, stale, compare: prices no older than N days (default: profile, else 3)"),
            Arg::option("--organic-premium")
                .help("best, compare: organic wins within this share above the cheapest (default 0.75)"),
            Arg::option("--delivery").help("fee: delivery after memberships"),
            Arg::option("--free-over").help("fee: free delivery from this subtotal"),
            Arg::option("--service").help("fee: service fee"),
            Arg::option("--pct-off").help("fee: store promo percent off"),
            Arg::option("--max-off").help("fee: promo cap"),
            Arg::option("--min-order").help("fee: promo minimum order"),
            Arg::option("--total").help("order: the checkout total paid"),
            Arg::option("--note").help("fee, order: a short note"),
        ],
        "cards" => vec![
            Arg::positional("action")
                .maybe()
                .default(s("now"))
                .choices(&["now", "missed", "bills"])
                .help("now: the card to use per category; missed: charges that went on a card earning less; bills: each recurring bill, the card that pays it and the best card, with reminder blocks for the switches"),
            Arg::option("--since")
                .metavar("YYYY-MM-DD")
                .help("missed: the first day to check (default: 7 days ago)"),
            Arg::option("--balance").append().metavar("CARD=AMOUNT").help(
                "a card balance read on the card site; repeat per card (default: recorded balances)",
            ),
        ],
        "optimize" => vec![
            Arg::option("--input").help("a TOML file with [optimize]; default: profile.toml"),
        ],
        "connectors" => vec![
            Arg::positional("action").choices(&["list", "show"]),
            Arg::positional("service")
                .maybe()
                .help("a service id, for example td"),
        ],
        "action" => vec![
            Arg::positional("service").help("a service id, for example td"),
            Arg::positional("action_id").help("an action id from `connectors show SERVICE`"),
        ],
        "api" => vec![
            Arg::positional("action").choices(&["balances", "download", "etrade-auth", "record"]),
            Arg::positional("service")
                .maybe()
                .default(s("etrade"))
                .help("a service id"),
            Arg::positional("target")
                .maybe()
                .help("Google Sheets: the sheet id"),
            Arg::positional("gid")
                .maybe()
                .help("Google Sheets: the tab id"),
            Arg::option("--set").help(
                "record: balances read in the browser, NAME=AMOUNT,NAME=AMOUNT (for example TFSA=1000,RRSP=500)",
            ),
            Arg::option("--unset").help(
                "record: remove these recorded names for the service (NAME,NAME); prints only removed or not found, never a value",
            ),
            Arg::option("--currency")
                .default(s("CAD"))
                .help("record: the currency of the amounts"),
        ],
        "fetch" => vec![
            Arg::positional("action").choices(&["plan", "collect", "run", "shape", "downloads"]),
            Arg::positional("service")
                .maybe()
                .help("run: one service or a comma-separated list with --headed (default: all enabled); shape: the service"),
            Arg::switch("--all")
                .help("plan: every service with an export, not only those in the inbox"),
            Arg::option("--minutes")
                .int()
                .default(Val::Int(60))
                .help("collect: files saved in the last N minutes"),
            Arg::switch("--headed")
                .help("run: show the browser, to sign in with a passkey or code"),
            Arg::switch("--monthly").help("run: also download statements"),
        ],
        "sync" => vec![
            Arg::positional("action").choices(&["all", "status", "install", "uninstall", "sheets"]),
            Arg::positional("dest")
                .maybe()
                .help("sheets: the Google Sheet id"),
            Arg::switch("--allow-removals").help("all: remove more than 10 items in one run"),
            Arg::positional("range")
                .maybe()
                .help("where to write, for example Cashcast!A1"),
        ],
        "moneywiz" => vec![
            Arg::positional("action").choices(&[
                "status",
                "coverage",
                "diagnose",
                "categorize",
                "sync",
                "weekly",
                "resync",
                "edit",
                "probe",
                "categories",
                "income",
                "budgets",
                "history",
                "transfers",
                "leave-transfer",
            ]),
            Arg::switch("--dry-run").help("show what would change, change nothing"),
            Arg::positional("step")
                .maybe()
                .choices(&["list", "suggest", "new", "migrate", "rollback"])
                .help("categories: what to do"),
            Arg::option("--name").help("categories new: a short name for the migration file"),
            Arg::option("--ops").help(
                "categories new: the changes as JSON, a list of [[op]] tables (the web app sends them)",
            ),
            Arg::switch("--yes").help(
                "categories migrate, rollback: change MoneyWiz (after a --dry-run preview)",
            ),
            Arg::switch("--ui").help("probe: also check the window fallback"),
            Arg::switch("--fixes").help("edit: also apply the fixes a sync found"),
            Arg::switch("--park-applied").help(
                "categorize: archive a fully applied edits file without staging new suggestions",
            ),
            Arg::switch("--no-download").help("sync: skip the API downloads"),
            Arg::option("--account")
                .help("resync: only this MoneyWiz or export account; edit: the account --archived or --net-worth changes"),
            Arg::option("--archived").choices(&["yes", "no"]).help(
                "edit: archive the --account in MoneyWiz (yes), or show it again so the sync can add rows (no)",
            ),
            Arg::option("--net-worth").choices(&["yes", "no"]).help(
                "edit: count the --account in MoneyWiz's net worth (yes) or leave it out (no)",
            ),
            Arg::option("--accounts-file").help(
                "edit: a TOML file of [[account]] tables (name, net_worth, archived) to set in one MoneyWiz write",
            ),
            Arg::option("--expect-edits").help(
                "edit: change nothing unless the edits files still have this digest (the web page's preview)",
            ),
            Arg::option("--from").help("resync: first day to check again, YYYY-MM-DD"),
            Arg::option("--to").help("resync: last day to check again, YYYY-MM-DD"),
            Arg::switch("--check").help(
                "categorize: hide every 5th row you categorized and report how often learning agrees; budgets: check each MoneyWiz budget against the rows; history: list the anomalies in the report (counts only)",
            ),
            Arg::switch("--payroll").help(
                "edit: turn the \"(member)\" payroll rows of the accounts in [moneywiz.payroll_clearing] into transfers from their clearing account (--fixes does this too; --dry-run previews)",
            ),
            Arg::switch("--transfers").help(
                "probe: report how MoneyWiz stores the transfers it holds in two currencies (which columns each leg fills, signs, relations): counts and patterns only, never an amount, date, payee or account name",
            ),
            Arg::switch("--copy-only").help(
                "edit: write the plan and test it on a copy of the database, then stop: the live database, its backup and the checksum gate are never reached (the proof before a live save)",
            ),
            Arg::switch("--fix").help(
                "budgets: tick the parent and subcategories a budget misses and delete the budgets named in [moneywiz.budgets] delete (a backup first; --dry-run previews)",
            ),
            Arg::switch("--list").help(
                "categorize: also list the rows with no category found (private: day, account, amount, payee)",
            ),
            Arg::switch("--resend").help(
                "sync: send again the rows MoneyWiz held once and lacks now (deleted there?)",
            ),
            Arg::option("--pair").help(
                "leave-transfer: the pair to leave as it is, as \"Account A / Account B\" (see `moneywiz transfers`)",
            ),
            Arg::switch("--undo")
                .help("leave-transfer: take the saved entry back, so the pair counts again"),
            Arg::option("--record-since").help(
                "categorize: note the rows categorized since this backup folder as cashcast's",
            ),
            Arg::option("--category").help(
                "income: the top-level MoneyWiz category to total per month (default Employer); budgets: categories to budget, comma separated (default all)",
            ),
            Arg::option("--cut").help(
                "budgets: how much less to spend than the last 12 months, in percent (default 15)",
            ),
            Arg::option("--since").help(
                "history: first day, YYYY-MM-DD (default: [moneywiz] since, else the earliest MoneyWiz row)",
            ),
            Arg::option("--by").choices(&["year", "month"]).help(
                "history: group earned and spent by year (default) or month",
            ),
            Arg::option("--large").help(
                "history: also list the single rows of this amount or more that count, for example 5000 (owner-only)",
            ),
        ],
        "notion" => vec![
            Arg::positional("action").choices(&["import"]),
            Arg::positional("source").help("path to the export .zip or folder"),
            Arg::switch("--delete-source").help("delete the export after the import"),
        ],
        "web" => vec![
            Arg::switch("--open-categories").help("open Fix categories in the local browser on Mac"),
            Arg::switch("--open-weekly-orca").help("open the weekly session in Orca on this Mac"),
            Arg::option("--port")
                .int()
                .default(Val::Int(0))
                .help("0 picks a free port"),
        ],
        "paperwork" | "citizenship" => vec![Arg::positional("verb")
            .maybe()
            .help("a verb, then its words; `help` lists them")],
        "knowledge" => vec![
            Arg::positional("action").choices(&["check", "list", "propose", "refresh"]),
            Arg::positional("file")
                .maybe()
                .help("propose: path to a <topic>.toml"),
        ],
        _ => Vec::new(),
    }
}

/// `cli.parser()`.
pub fn parser() -> Parser {
    let mut p = Parser::new("bin/cashcast", false);
    p.add(Arg::option("--user"));
    p.add(Arg::option("--today"));
    let parsers = SUMMARY
        .iter()
        .map(|(name, help)| {
            let mut sp = Parser::new(&format!("bin/cashcast {name}"), true);
            for a in command_args(name) {
                sp.add(a);
            }
            (*name, *help, sp)
        })
        .collect();
    p.sub = Some(Sub {
        dest: "command",
        parsers,
    });
    p
}

fn opt_str(v: Option<&str>) -> Json {
    v.map_or(Json::Null, |s| Json::Str(s.into()))
}

/// `actions._arg`: one argument as the catalog lists it.
fn arg_json(a: &Arg) -> Json {
    use super::argparse::Kind;
    let flag = a.flags.iter().find(|f| f.starts_with("--")).copied();
    let kind = if a.kind == Kind::StoreTrue {
        "flag"
    } else if a.choices.is_some() {
        "choice"
    } else if a.int {
        "int"
    } else {
        "text"
    };
    // Python: `None if a.default in (None, SUPPRESS, False)`, and 0 == False.
    let default = match &a.default {
        Val::None | Val::Bool(false) | Val::Int(0) => Json::Null,
        Val::Bool(true) => Json::Bool(true),
        Val::Int(n) => Json::Int(*n),
        Val::Str(s) => Json::Str(s.clone()),
        Val::List(l) => Json::List(l.iter().map(|s| Json::Str(s.clone())).collect()),
    };
    Json::Obj(vec![
        ("name".into(), Json::Str(a.dest.into())),
        ("flag".into(), opt_str(flag)),
        ("kind".into(), Json::Str(kind.into())),
        (
            "choices".into(),
            a.choices.as_ref().map_or(Json::Null, |c| {
                Json::List(c.iter().map(|s| Json::Str((*s).into())).collect())
            }),
        ),
        (
            "required".into(),
            Json::Bool(a.flags.is_empty() && !a.optional),
        ),
        ("help".into(), Json::Str(a.help.unwrap_or("").into())),
        ("default".into(), default),
    ])
}

/// `actions.catalog()`: every command with its arguments, terminal-only
/// reasons, confirmations and agent notes.
pub fn catalog() -> Json {
    let mut out = Vec::new();
    for (name, help) in SUMMARY {
        let args = command_args(name);
        let choices: Vec<&str> = args
            .iter()
            .find(|a| a.dest == "action" && a.choices.is_some())
            .and_then(|a| a.choices.clone())
            .unwrap_or_default();
        let terminal_choices: Vec<(String, Json)> = choices
            .iter()
            .filter_map(|c| {
                lookup(&TERMINAL_ONLY, &format!("{name}.{c}"))
                    .map(|r| ((*c).to_string(), Json::Str(r.into())))
            })
            .collect();
        let confirm_choices: Vec<(String, Json)> = choices
            .iter()
            .filter_map(|c| {
                lookup(&CONFIRM, &format!("{name}.{c}"))
                    .map(|r| ((*c).to_string(), Json::Str(r.into())))
            })
            .collect();
        out.push(Json::Obj(vec![
            ("name".into(), Json::Str(name.into())),
            ("command".into(), Json::Str(format!("bin/cashcast {name}"))),
            ("help".into(), Json::Str(help.into())),
            (
                "args".into(),
                Json::List(args.iter().map(arg_json).collect()),
            ),
            (
                "ui".into(),
                Json::Bool(lookup(&TERMINAL_ONLY, name).is_none()),
            ),
            (
                "terminal_only".into(),
                opt_str(lookup(&TERMINAL_ONLY, name)),
            ),
            ("terminal_only_choices".into(), Json::Obj(terminal_choices)),
            ("confirm".into(), opt_str(lookup(&CONFIRM, name))),
            ("confirm_choices".into(), Json::Obj(confirm_choices)),
            ("agent_note".into(), opt_str(lookup(&AGENT_NOTES, name))),
        ]));
    }
    Json::List(out)
}
