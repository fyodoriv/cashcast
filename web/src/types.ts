// The shape of GET /api/plan, written by src/cashcast/web.py (plan_payload).

export interface UserSummary {
  name: string;
  display: string;
  province: string | null;
  ready: boolean;
}

export interface ForecastRow {
  month: string; // YYYY-MM
  paycheques: number;
  income: number;
  expenses: number;
  net: number;
  start: number;
  toInvest: number | null;
  end: number;
  /** 80 % range for month-end cash, from past forecast misses (backtest). */
  low?: number;
  high?: number;
  /** Set on the first month when it counts only what is still ahead of the as-of day. */
  partMonth?: { asOf: string; daysLeft: number; daysInMonth: number };
}

/** Share of the past the forecast got right (1 - WAPE), from `bin/cashcast backtest`. */
export interface ForecastAccuracy {
  monthEnd: number;
  netMonthly: number;
  netQuarterly: number;
}

export type Risk = "read" | "settings" | "money";

export interface PlanTask {
  id: string;
  title: string;
  due: string | null; // YYYY-MM-DD
  notes: string;
  risk: Risk;
  service: string; // the connector that does it ("" when none)
  action: string; // that connector's action id
}

/** One CLI command, as `GET /api/actions` lists it (generated from the CLI parser). */
export interface ActionArg {
  name: string;
  flag: string | null;
  kind: "flag" | "choice" | "int" | "text";
  choices: string[] | null;
  required: boolean;
  help: string;
  default: string | number | null;
}

export interface Action {
  name: string;
  command: string;
  help: string;
  args: ActionArg[];
  ui: boolean;
  terminal_only: string | null;
  terminal_only_choices: Record<string, string>;
  confirm: string | null;
  confirm_choices: Record<string, string>;
  agent_note: string | null;
}

export interface ActionResult {
  action: string;
  argv: string[];
  exit: number;
  output: string;
}

export interface Section {
  id: string;
  title: string;
  markdown: string;
}

export interface CashBack {
  gross: number;
  net: number;
  cardFees: number;
  serviceFees: number;
  membershipFees: number;
  routes: { category: string; card: string; amount: number; rate: number }[];
  bankPaid: Record<string, number>;
}

export interface Holding {
  symbol: string;
  account_bucket: string;
  quantity: number;
  acb_cad: number;
  cost_unknown?: boolean;
}

export interface Holdings {
  assets: Holding[];
  realized_by_year?: { year: number; gains_cad: number; losses_cad: number; net_cad: number; sales: number }[];
  income_by_year?: { year: number; kind: string; cad: number }[];
  superficial_loss_flags?: { asset: string; year: number; count: number }[];
  needs_cost?: { asset: string; account_bucket: string; reason: string; quantity: number }[];
  /** Computed holdings compared with counts the vendor reports. */
  checks?: string[];
}

export interface Connector {
  id: string;
  name: string;
  kinds: string[];
  formats: string[];
  noExport: string;
  api: string | null;
  actions: { id: string; title: string; risk: Risk; via: string[] }[];
}

export interface ConsentScope {
  scope: string;
  shares: string;
  recipient: string;
  grantedUntil: string | null;
}

/** The main number: all you have minus all you owe (engine/src/net_total.rs). */
export interface NetOption {
  id: string;
  title: string;
  section: string;
  netEffect: number;
  cashOut: number | null;
  why: string;
  refused: string[]; // the boundaries it breaks; empty when it is inside them
}

export interface NetTotal {
  total: number;
  byKind: Record<string, number>; // cash, investment, crypto, other, debt (negative)
  changes: { days: number; since: string; change: number }[];
  moved?: string[]; // what moved in 30 days, biggest first
  warning?: string; // a source that held money is not counted now
  history: { date: string; total: number }[];
  ranked: NetOption[];
  refused: NetOption[];
  stale: string[];
  missing: string[];
}

export interface Plan {
  /** Set when the engine answered from its kept copy: when that copy was read. */
  readAt?: string;
  user: { name: string; display: string; province: string };
  today: string;
  disclaimer: string;
  headline: {
    netCashBack: number | null;
    canInvest: number | null;
    investToday?: number | null;
    investNote?: string | null;
    lowestMonthEnd: number | null;
    lowestMonth: string | null;
    nextReview: string | null;
    pivot: boolean;
    emergencyFund: number | null;
    investAbove: number | null;
    /** The cash floor the forecast used (it can differ from `investAbove`, the reserve line). */
    forecastFloor: number | null;
    /** The forecast floor plus any cash excluded from investment scenarios. */
    investmentFloor?: number | null;
    /** Cash by the one definition (spendable accounts in CAD) and the day its oldest balance was read. */
    cash: { total: number; asOf: string | null } | null;
    marginalRate: number | null;
  };
  sections: Section[];
  forecast: ForecastRow[];
  forecastAccuracy?: ForecastAccuracy | null;
  /** Net worth by month, with assumptions and what the forecast learned. Absent on an old engine. */
  netWorthForecast?: NetWorthForecast | null;
  tasks: PlanTask[];
  netTotal: NetTotal | null;
  cashback: CashBack | null;
  holdings: Holdings | null;
  connectors: Connector[];
  knowledge: {
    files: number;
    facts: number;
    estimates: number;
    heuristics: number;
    stale: string[];
    problems: string[];
    topics: { name: string; title: string; asOf: string; reviewBy: string }[];
  };
  consent: ConsentScope[];
}

// GET /api/docs and /api/doc (src/cashcast/docs.py): the owner's private documents.
export interface DocEntry {
  path: string;
  title: string;
  folder: string;
  snippet?: string;
}

export interface Doc {
  path: string;
  title: string;
  markdown: string;
}

// GET /api/moneywiz-categories (src/cashcast/moneywiz_write.py `view`): names and counts only.
/** One step of a category migration, as in `inbox/moneywiz-migrations/*.toml` (decision 0012). */
export interface CategoryOp {
  add?: string;
  kind?: "income" | "expense";
  rename?: string;
  /** Identifies the exact category to rename when several share one path. */
  source_id?: string;
  to?: string;
  move?: string;
  only?: string;
  delete?: string;
  move_to?: string;
}

export interface MoneyWizCategory {
  variants?: {
    id: string;
    kind: "income" | "expense" | "unknown";
    rows: number;
    subcategories: number;
    /** Total transactions here and in all nested categories. */
    totalRows?: number;
    /** Examples of direct children. */
    childNames?: string[];
  }[];
  kinds?: ("income" | "expense" | "unknown")[];
  path: string;
  kind: "income" | "expense" | "unknown";
  rows: number;
  incomeRows: number;
  subcategories: number;
  /** The cashcast category ("Parent > Child") this one matches, if any. */
  cashcast: string | null;
  /** A name at this level or above is shared. Only a direct duplicate has variants. */
  shared: boolean;
  /** Indexes into `suggestions` that touch this category. */
  suggested: number[];
}

/** Visible in the owner's open review only. Never include in drafts or category changes. */
export interface CategoryEvidence {
  date: string;
  account: string;
  currency: string;
  cents: number;
  description: string;
  path: string;
  split: boolean;
}

/** Creation evidence is for the open review, never for drafts or settings. */
export interface CategoryOrigin {
  status: "cashcast" | "likely" | "unknown";
  imported: number;
  rows: number;
  splits: number;
  kind: string;
  path: string;
  reason: string;
  suggestedFix?: string;
}

export interface MoneyWizCategories {
  origins?: Record<string, CategoryOrigin>;
  /** Keyed by the exact duplicate id or by path:<unique category>. */
  transactions?: Record<string, CategoryEvidence[]>;
  error?: string;
  tree: string;
  categories: MoneyWizCategory[];
  /** Categories cashcast uses ("Parent/Child") that MoneyWiz lacks. */
  missing: string[];
  suggestions: { reason: string; ops: CategoryOp[] }[];
  applied: number;
  lastApplied: { file: string; backup: string | null } | null;
  pending: string[];
  /** Exact operations in the first saved plan, in review order. */
  pendingOps?: CategoryOp[];
}

/** One row a bank sync adds to MoneyWiz. Owner's eyes only. */
export interface SyncRow {
  date: string;
  text: string;
  amount: string;
  cents: number;
  category: string;
}

export interface SyncAccount {
  readyCorrections?: { label: string; amount: string; date: string }[];
  moneywiz: string;
  kind: "bank" | "card";
  export: string;
  from: string | null;
  to: string | null;
  daysOld: number | null;
  /** Downloaded once a month: old only after 35 days. */
  monthly?: boolean;
  bankRows: number;
  matched: number;
  add: SyncRow[];
  fix: { date: string; text: string; moneywiz: string; bank: string }[];
  onlyInMoneywiz: number;
  conflicts: number;
  balance: string;
  /** Why the sync gate holds this account (nothing is sent for it), or null. */
  held?: string | null;
  /** MoneyWiz reconcile rows in the period that the sync offsets. */
  reconcile?: number;
  /** MoneyWiz rows with no bank row that the sync offsets (loose mode, balance-checked). */
  standIn?: number;
  onlyInMoneywizRows?: { date: string; text: string; amount: string }[];
  /** From the sync ledger: bank rows per status, and the last day one was checked. */
  ledger?: { statuses: Record<string, number>; lastChecked: string | null } | null;
}

/** One sync, from the ledger (newest first). */
export interface SyncRun {
  at: string;
  apply: boolean;
  sent: number;
  held: number;
}

/** GET /api/moneywiz-sync: what `moneywiz sync` would do now. */
export interface BankSync {
  error?: string;
  database: string;
  mode: "list" | "adjust" | "edit";
  today: string;
  accounts: SyncAccount[];
  untouched: string[];
  unlinkedExports: string[];
  links: { review?: string; toSend: number; waiting: number; gone: number; held?: number };
  runs?: SyncRun[];
  recheck?: { account: string | null; from: string | null; to: string | null }[];
  coverage: {
    percent: number | null;
    covered: number;
    rows: number;
    accounts: {
      name: string;
      kind: string;
      rows: number;
      covered: number;
      connector: string | null;
      source: string;
      gap: string | null;
      last: string | null;
    }[];
    suggestions: { moneywiz: string; export: string }[];
  };
  moneywizExports: number;
}

/** One saved store price (`/api/groceries`). */
export interface GroceryPrice {
  item: string;
  store: string;
  name: string;
  price: number;
  was: number | null;
  organic: boolean;
  per100: number | null;
  checked: string;
  link: string | null;
}

export interface GroceryBasket {
  store: string;
  lines: { item: string; best: GroceryPrice | null; sub: GroceryPrice | null }[];
  missing: string[];
  subtotal: number;
  discount: number;
  delivery: number | null;
  service: number | null;
  total: number | null;
  fee_note: string;
}

export interface Groceries {
  error?: string;
  items: { item: string; stores: number; checked: string }[];
  fees: {
    store: string;
    delivery: number;
    service: number;
    free_over: number | null;
    pct_off: number | null;
    max_off: number | null;
    min_order: number | null;
    note: string;
    checked: string;
  }[];
  months: { month: string; orders: number; total: number }[];
  orders: { day: string; store: string; total: number; note: string }[];
  compare: GroceryBasket[];
  asked: string[];
  freshDays: number;
  rules: string[];
}

/** Personal estimates are monthly CAD. A null amount uses the selected price source. */
export interface RelocationEstimate {
  rent: number | null;
  spending: number | null;
  source: string;
  date: string;
}

/** Amounts are in CAD. Salary and tax overrides are annual. Living costs are monthly. */
export interface RelocationScenario {
  name: string;
  gross: number | null;
  rent: number | null;
  spending: number | null;
  baseline: string;
  restriction: "ON" | "CA" | "any";
  provider: "official" | "numbeo" | "livingcost";
  mode: "cities" | "countries";
  updated?: string;
  gbTax?: number | null;
  gbPayroll?: number | null;
  auTax?: number | null;
  auPayroll?: number | null;
  estimates?: Record<string, RelocationEstimate>;
}

interface RelocationPlace {
  id: string;
  place: string;
  region: string;
}

/** All comparison amounts are monthly CAD. */
export interface RelocationRow extends RelocationPlace {
  allowed: boolean;
  tax: number | null;
  payroll: number | null;
  net: number | null;
  rent: number | null;
  spending: number | null;
  total: number | null;
  savings: number | null;
  delta: number | null;
  sources: string[];
  notes: string[];
}

export type RelocationAction = "compare" | "save" | "sync";

export interface RelocationData {
  scenario: RelocationScenario;
  saved: RelocationScenario[];
  cities: RelocationPlace[];
  rows: RelocationRow[];
  notes: string[];
  asOf: string;
}

// GET /api/fix-categories (engine/src/web_fix.rs over `moneywiz history --check --rows-json`): private rows, for the owner's page only.
export interface FixGroup {
  word: string;
  title: string;
  count: number;
  status: "needs-decision" | "explained";
  note: string;
  /** Rows per year in the group: {"2024": 3}. */
  years?: Record<string, number>;
}

/** The row a flagged row was matched with: the other side of a pair, or the purchase a refund undoes. */
export interface FixMatch {
  day: string;
  account: string;
  text: string;
  cents: number;
  currency: string;
  /** The account this row is already a transfer with, when it is one. */
  linked?: string | null;
  /** The row's id: a link names its other row by it. */
  gid?: string;
  /** A plain, whole row the writer can join into a transfer. */
  linkable?: boolean;
  /** The category the row holds: a link drops it (a transfer has none). */
  category?: string;
}

/** An earlier row with the same payee text. */
export interface FixBefore {
  day: string;
  cents: number;
  currency: string;
  category: string;
}

/** For an outlier: what is usual for the category and the biggest rows of the period. */
export interface FixUsual {
  category: string;
  /** YYYY-MM for a month, YYYY for a year. */
  period: string;
  total_cents: number;
  usual_cents: number | null;
  biggest: FixMatch[];
}

/** The story of a flagged row: only in the owner's rows JSON, never in the check text. */
export interface FixStory {
  what: string;
  others: FixMatch[];
  no_other: string | null;
  before: FixBefore[];
  before_counts: { category: string; count: number }[];
  /** Absent when the row has a card: its buttons say what each choice does. */
  effects?: { choice: "now" | "set" | "transfer" | "leave"; text: string }[];
  usual: FixUsual | null;
  /** The decision card (engine/src/moneywiz_fix_card.rs): the page and an agent read the same answer. */
  card?: FixCard;
}

/** One button of a card: a category, a link with another row, or "leave as is". */
export interface FixChoice {
  action: "category" | "link" | "leave" | "relink" | "delete" | "later";
  label: string;
  /** What changes for the owner, in one short line. */
  effect: string;
  category?: string;
  account?: string;
  other_gid?: string;
  /** A moved link: the row in the wrong account, which goes. */
  false_gid?: string;
  reason?: string;
}

/** The far side of a transfer that a possible other side belongs to. */
export interface FixPartner {
  day: string;
  account: string;
  text: string;
  cents: number;
  currency: string;
  linked: string;
}

export type FixConfidence = "sure" | "likely" | "not-sure";

export interface FixCard {
  kind: string;
  title: string;
  /** The bank's text in plain words, when it is a known bank code. */
  text_words: string | null;
  added_by: string;
  sentence: string;
  recommendation: string;
  confidence: FixConfidence;
  reason: string;
  /** The recommendation first. */
  choices: FixChoice[];
  /** What the possible other sides are linked to. */
  partners: FixPartner[];
}

export interface FixRow {
  pk: number;
  gid: string;
  entity: string;
  day: string;
  account: string;
  text: string;
  merchant?: string | null;
  bank_text?: string | null;
  processor_hint?: string | null;
  memo: string;
  cents: number;
  currency: string;
  category: string;
  category_kind: 1 | 2 | null;
  proposed_path?: string;
  suggested: string | null;
  why: string | null;
  group: string;
  matched?: FixMatch | null;
  story?: FixStory;
}

/** A row the owner already decided: what the page lists back under "Your decisions". No story, no ids to show. */
export interface FixSettled {
  gid: string;
  day: string;
  account: string;
  text: string;
  cents: number;
  currency: string;
  group: string;
  /** The day the owner decided. */
  decided: string;
  /** The reason in plain words ("this is real", "leave as is"). */
  reason: string;
}

/** An account the owner decided: left out of the questions, or removed from the totals. */
export interface FixDecidedAccount {
  account: string;
  /** Plain words: "stop asking" or "removed from totals". */
  how: string;
  decided: string;
  reason: string;
}

export interface FixRows {
  error?: string;
  /** Card texts and choices that repeat; `unshareCards` puts them back on the rows. */
  card_texts?: unknown[];
  /** Rows the owner decided earlier; they no longer ask. */
  settled?: FixSettled[];
  /** Accounts the owner decided earlier. */
  decided_accounts?: FixDecidedAccount[];
  /** Decisions for rows that are no longer in MoneyWiz. */
  decided_missing?: number;
  /** The currency the totals are in. */
  home?: string;
  decisions: number;
  rows_total?: number;
  groups: FixGroup[];
  rows: FixRow[];
  /** Accounts MoneyWiz leaves out of net worth that hold counted rows (only for the owner's page). */
  off_net_worth_accounts?: FixAccount[];
}

/** One bank row of an open transfer pair, and the MoneyWiz row it links to (owner's page only). */
export interface TransferLine {
  from_moneywiz?: boolean;
  bank_reason?: string | null;
  possible_bank_entry?: { day: string; text: string } | null;
  bank_description?: { day: string; text: string } | null;
  day: string;
  account: string;
  cents: number;
  currency: string;
  text: string;
  /** Why the check still counts the row, from the MoneyWiz trace. Null when MoneyWiz is not read. */
  trace: string | null;
  linked: { account: string; day: string | null; cents: number | null; currency: string; text: string } | null;
  /** How many equal and opposite plain rows in the pair's other account could join this one. */
  candidates?: number;
  /** The one link this row can make (a plain row, exactly one candidate); null when none. */
  join?: TransferJoin | null;
}

/** One link a left-over pair row can make: the MoneyWiz row as `moneywiz edit` names it, and its exact partner. */
export interface TransferJoin {
  gid: string;
  account: string;
  day: string;
  cents: number;
  text: string;
  /** The row's own category; a transfer has none, so the link drops it. */
  category: string;
  /** The other account and its exact row. */
  with: string;
  other_gid: string;
  other_day: string;
  other_cents: number;
  other_text: string;
  other_category: string;
}

/** One own-account pair the statistics check cannot settle. */
export interface TransferPair {
  key: string;
  a: string;
  b: string;
  gap_cents: number;
  rows: number;
  months: string[];
  reason: string;
  open: boolean;
  /** The saved note when the owner left the pair as it is. */
  accepted: string | null;
  /** True when the note is the one "Leave as it is" wrote (Undo may remove it). */
  ours: boolean;
  lines: TransferLine[];
}

/** GET /api/open-transfers */
export interface OpenTransfers {
  gifts?: Pick<TransferLine, "account" | "day" | "currency" | "cents">[];
  error?: string;
  pairs: TransferPair[];
}

export interface FixAccount {
  account: string;
  kind: string;
  rows: number;
  needs_decision: boolean;
}

/** POST /api/fix-categories/stage: one pick that changes a category. */
export interface FixEdit {
  gid: string;
  account: string;
  day: string;
  cents: number;
  text: string;
  /** Empty for a transfer pick. */
  category: string;
  category_kind?: "expense" | "income";
  create_category?: boolean;
  /** The other account: `moneywiz edit` joins the row with its equal and opposite row there. */
  transfer_with?: string;
  /** With `transfer_with` or `relink_from`: the exact other row; the edit uses it or is refused. */
  other_gid?: string;
  /** Remove the row (a second copy). */
  delete?: boolean;
  /** With `delete`: the row that stays. The engine checks the bank proof again, at preview and at apply. */
  copy_of?: string;
  /** Move a wrong link to this row: the account the money left. */
  relink_from?: string;
  /** With `relink_from`: the row the link points at now, which goes. */
  false_gid?: string;
}
export interface FixStageRequest {
  edits: FixEdit[];
  /** The edits and accounts files become exactly this batch: nothing staged earlier stays. */
  replace?: boolean;
  /** Remove only the refused input row, even when another row has the same details. */
  forget?: Pick<FixEdit, "gid" | "account" | "day" | "cents" | "text">[];
  accepted: { gid: string; reason: string }[];
  /** Accounts to count (or not) in net worth: applied through `moneywiz edit --accounts-file`. */
  accounts?: { name: string; net_worth: boolean }[];
  /** Accounts the owner chose to leave out: remembered only. */
  accepted_accounts?: { account: string; reason: string }[];
  /** Accounts the owner removes from earned, spent and net worth. */
  not_tracked?: { account: string; reason: string }[];
  /** Saved decisions to take back: the rows ask again. */
  reopen?: string[];
  /** Accounts whose saved decision (stop asking, or removed from totals) is taken back. */
  reopen_accounts?: string[];
}
export interface FixStageResult {
  edits: number;
  remembered: number;
  accounts?: number;
  accounts_file?: string;
  reopened?: number;
  /** Names the exact files staged: preview and apply refuse any other. */
  digest?: string;
}

// GET /api/weekly and GET /api/strategy (engine/src/web_reports.rs): this week's report, from the engine.
export type CheckState = "pass" | "open" | "blocked" | "unknown";

/** One open item of a check, as data: the page draws it, never parses a sentence. */
export interface SyncCheckItem {
  id: string;
  kind: "transfer-pair" | "duplicate-group" | "check";
  /** A short title: the pair "A / B", or the check name. */
  title: string;
  /** Same as `title` (older field). */
  name: string;
  /** Same as `rows` (older field). */
  count: number;
  rows: number;
  months: string[];
  /** The gap of a pair, as text without a currency sign, or null. */
  gap: string | null;
  /** Plain reasons, one short sentence each. */
  reasons: string[];
  /** What the owner has to answer, one sentence. */
  ask: string;
  /** The page that settles it, or null. */
  link: string | null;
  /** Account names of a duplicate group. */
  accounts?: string[];
  next: { text: string; who: string };
}

export interface SyncCheck {
  id: string;
  group: string;
  label: string;
  state: CheckState;
  value: string;
  target: string;
  measuredOn: string | null;
  why: string;
  next: { text: string; who: string };
  link: string | null;
  baseline: string | null;
  /** What the check counts, one entry each, when it counts items. */
  items?: SyncCheckItem[];
}

/** The status of the latest weekly sync; `weekly --status --json` prints the same object. */
export interface SyncStatus {
  overall: { finished: boolean; passed: number; total: number; line: string; style: "finished" | "warning" };
  baselineOn: string | null;
  checks: SyncCheck[];
}

export interface WeeklyAction {
  when: string;
  action: string;
  why: string;
  planB: string;
}

export interface PaymentDecision {
  status: "Pay" | "Transfer" | "Check" | "Hold" | "Covered" | "No action";
  subject: string;
  asOf: string;
  evidence: string;
  next: string;
}

export interface ActionsBlock {
  payments?: PaymentDecision[];
  asOf: string;
  stale: boolean;
  rows: WeeklyAction[];
}

export interface FiveDayRow {
  account: string;
  holdings: string;
  balance: string;
  orders: string;
  status: string;
  cause: string;
}

export interface CalendarStep {
  by: string;
  title: string;
  action: string;
  why: string;
  planB: string;
  done: boolean;
}

/** One engine command's text, or why it could not run. */
export interface BudgetsBlock {
  error?: string;
  headers?: string[];
  rows?: string[][];
  summary?: string;
  notes?: string[];
  empty?: string | null;
}

export interface TextBlock {
  text?: string;
  error?: string;
}

/** One MoneyWiz account against its bank (`/api/weekly`, `moneywiz.rows`). */
export interface AccountRow {
  account: string;
  moneywiz: string | null;
  bank: string | null;
  difference: string | null;
  off: boolean | null;
  lastDay: string | null;
  /** Downloaded once a month: old only after 35 days. */
  monthly?: boolean;
  note: string;
}

/** One planned transfer or card payment (`/api/weekly`, `transfers.rows`). */
export interface TransferRow {
  kind: "move" | "payment";
  from: string;
  to: string;
  amount: string;
  by: string;
  why: string;
}

export interface BankFact<T> {
  value: T | null;
  source: string | null;
  asOf: string | null;
  reason: string | null;
}

export interface AutomaticCheck {
  provider: "td" | "cibc" | "wealthsimple" | "scotiabank";
  kind: "card" | "chequing";
  balance: BankFact<number>;
  funding: BankFact<number>;
  payment: BankFact<"Covered" | "No action">;
  scheduled: BankFact<boolean>;
}

export interface CardReview {
  afterBillCents?: number | null;
  postedCents?: number | null;
  postedAsOf?: string | null;
  postedSource?: string | null;
  referenceCents?: number | null;
  referenceAsOf?: string | null;
  scheduledCents?: number | null;
  manualCents?: number | null;
  extraCents?: number | null;
  missing?: string[];
  name: string;
  targetCents: number | null;
  reviewOn: string | null;
  closesOn: string | null;
  statement: null | {
    remainingCents: number | null;
    due: string | null;
    autopay: "on" | "off" | "unknown";
    asOf: string;
  };
}

export interface Weekly {
  /** The parts whose read failed. Absent when the report is complete. */
  incomplete?: string[];
  /** Set when the engine answered from its kept copy: when that copy was read. */
  readAt?: string;
  cardReviews?: CardReview[];
  /** Aggregate review facts from this live plan. Absent on past and kept reports. */
  monthly?: {
    month: string | null;
    cards: number;
    rentByCard: boolean;
    minimums: { total: number; verified: number; below: number } | null;
    budget: { categories: number; over: number } | null;
  };
  automatic?: AutomaticCheck[] | null;
  syncPreview?: { reminders: number; calendar: number } | null;
  user: { name: string; display: string; province: string };
  today: string;
  week: string;
  weeks: string[];
  live: boolean;
  numbersAsOf: string;
  /** Null for a past week: live numbers are not kept for past weeks. */
  status: SyncStatus | null;
  /** A past week: the numbers stored when its run started, or null when none were stored. */
  pastBaseline: { takenOn: string; rows: { id: string; label: string; value: string }[] } | null;
  notes: {
    today: string[];
    restOfWeek: string[];
    changed: string[];
    improvements: string[];
    checked: string[];
    asks: { title: string; steps: string[] }[];
  };
  actions: ActionsBlock;
  holds: { title: string; text: string }[];
  calendar: CalendarStep[];
  forecast: {
    rows: ForecastRow[];
    investToday?: number | null;
    total?: number | null;
    by?: string | null;
    low: { month: string; end: number } | null;
    floor: number | null;
    accuracy: ForecastAccuracy | null;
  };
  netTotal: NetTotal | null;
  cards: CashBack | null;
  tasks: PlanTask[];
  moneywiz: {
    error?: string;
    accounts?: number;
    toAdd?: number;
    coverage?: { percent: number; since: string } | null;
    rows?: AccountRow[];
  };
  transfers: {
    rows: TransferRow[];
    holds?: string[];
    text?: string;
    error?: string;
    notRead?: string;
    caveat?: string | null;
  };
  budgets: BudgetsBlock;
  fiveDay: { allVerified: boolean; rows: FiveDayRow[] };
}

/** `GET /api/weekly-kept`: the last good report of a week, with when it was read. Never counted as read now. */
export interface Kept<T> {
  /** `readAt` is an ISO time with its zone offset; `older` is true when an input changed since. */
  /** `complete` is true when no read behind the report failed. */
  kept: { readAt: string; older: boolean; complete?: boolean };
  report: T;
}
export type WeeklyKept = Kept<Weekly>;

/** `GET /api/weekly-text`: the parts that come from the profile alone, with no slow read. */
export interface WeeklyText {
  today: string;
  week: string;
  weeks: string[];
  live: boolean;
  notes: Weekly["notes"];
  actions: Weekly["actions"];
  holds: Weekly["holds"];
  calendar: Weekly["calendar"];
}

export interface StrategyReport {
  /** Set when the engine answered from its kept copy: when that copy was read. */
  readAt?: string;
  headline?: Plan["headline"];
  user: { name: string; display: string; province: string };
  today: string;
  sections: Section[];
  saved: { markdown: string; savedOn: string } | null;
  actions: ActionsBlock;
  holds: { title: string; text: string }[];
  calendar: CalendarStep[];
  fiveDay: { allVerified: boolean; rows: FiveDayRow[] };
}

// ---- Net worth forecast (plan.netWorthForecast), from the engine ----

export type NetWorthStatus = "ok" | "no-net-total" | "no-forecast";

export interface NetWorthMonth {
  month: string; // YYYY-MM
  cash: number;
  toInvest: number;
  /** Why this month's amount is smaller than the forecast's, when it is. */
  toInvestNote: string | null;
  payroll: number;
  growth: number;
  investments: number;
  crypto: number;
  debts: number;
  debtsNote?: string | null;
  netWorth: number;
  /** 80 % range; null when there is too little history to compute one. */
  low: number | null;
  high: number | null;
  /** The same month with no new investing, cash kept as cash. */
  doNothing: number;
  /** Net worth in today's dollars. */
  realNetWorth: number;
}

export interface NetWorthAssumption {
  id: string;
  label: string;
  value: number;
  low: number | null;
  high: number | null;
  unit: string; // per_year, ratio, ...
  /** Empty or null when no source page backs the value. */
  source: string | null;
  asOf: string | null;
  confidence: "verified" | "estimate" | "heuristic";
  changeWhere: string | null;
}

export interface NetWorthScore {
  method: string;
  monthEndWape: number | null;
  netWape: number | null;
  coverage80: number | null;
  role: string;
}

export interface NetWorthDecision {
  date: string;
  action: string;
  from?: string | null;
  to?: string | null;
  why: string;
}

export interface NetWorthMiss {
  made: string;
  month: string;
  forecast: number;
  actual: number;
  low: number | null;
  high: number | null;
  inside: boolean | null;
  byPart: { cash: number; investments: number; crypto: number; debts: number };
}

export interface NetWorthLearning {
  mode: string; // auto | a method name
  champion: string;
  since: string | null;
  intervalScale: number;
  origins: number;
  matured: number;
  scores: NetWorthScore[];
  policy: { loop: number | null; neverSwitch: number | null; naive: number | null } | null;
  lastDecision: { date: string; action: string; why: string } | null;
  history: NetWorthDecision[];
  misses: NetWorthMiss[];
  /** Manual mode only: what the gate would do, in words. Advice only; never applied. Null in auto mode or when the gate would keep the method. */
  advice: string | null;
}

export interface NetWorthForecast {
  asOf: string;
  status: NetWorthStatus;
  warnings: string[];
  /** Null when there is no net total to start from. */
  start: {
    cash: number;
    investments: number;
    crypto: number;
    debts: number;
    /** Words for debts when they are a credit, such as "$785.07 owed to you"; else null. */
    debtsNote?: string | null;
    netWorth: number;
  } | null;
  /** Where the range comes from, in words. */
  rangeNote?: string | null;
  /** What the do-nothing line means, in words. */
  doNothingNote?: string | null;
  months: NetWorthMonth[];
  assumptions: NetWorthAssumption[];
  learning?: NetWorthLearning | null;
}
