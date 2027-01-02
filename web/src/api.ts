import type { Step } from "./LoadStatus";
import { unshareCards } from "./cardTexts";
import type {
  Action,
  ActionResult,
  BankSync,
  Doc,
  DocEntry,
  FixRows,
  FixStageRequest,
  FixStageResult,
  Groceries,
  Kept,
  MoneyWizCategories,
  OpenTransfers,
  Plan,
  RelocationAction,
  RelocationData,
  RelocationScenario,
  StrategyReport,
  SyncStatus,
  UserSummary,
  Weekly,
  WeeklyKept,
  WeeklyText,
} from "./types";

// The token comes in the URL fragment (#t=...) that `bin/cashcast web` prints.
// Fragments never reach a server log; we keep it for this tab only.
const KEY = "cashcast-token";

/** The launch file is created for one new local Orca tab. Keep the same
 * tab-scoped lifetime as the ordinary launch and discard it on tab close. */
export async function startWeekly(file: File): Promise<void> {
  const expected = `${location.origin}/#/weekly?open=orca`;
  if (location.hostname !== "127.0.0.1" || location.href !== expected || file.size < 34 || file.size > 65) {
    throw new Error("Start the weekly session from Cashcast.");
  }
  const [value, person, extra] = (await file.text()).split("\n");
  if (
    location.href !== expected ||
    extra !== undefined ||
    !/^[\w-]{32}$/.test(value) ||
    !person ||
    !/^[a-z0-9][a-z0-9-]{0,31}$/.test(person)
  )
    throw new Error("Invalid launch file.");
  sessionStorage.setItem("cashcast-person", person);
  sessionStorage.setItem(KEY, value);
  history.replaceState(null, "", "/#/weekly");
}

export function token(): string {
  const match = window.location.hash.match(/t=([\w-]+)/);
  if (match) {
    sessionStorage.removeItem("cashcast-person");
    sessionStorage.setItem(KEY, match[1]);
    // Keep a deep link such as #/weekly; only the token leaves the address bar.
    const route = window.location.hash.replace(/&?t=[\w-]+/, "").replace(/^#?\/?$/, "");
    history.replaceState(null, "", window.location.pathname + route);
  }
  return sessionStorage.getItem(KEY) ?? "";
}

async function raw(path: string, signal?: AbortSignal): Promise<Response> {
  const res = await fetch(path, { headers: { "X-Cashcast-Token": token() }, signal });
  if (!res.ok) {
    const text = await res.text();
    throw new Error(
      res.status === 401 ? "Open the link that bin/cashcast web printed (it holds the access token)." : text,
    );
  }
  return res;
}

async function get<T>(path: string, signal?: AbortSignal): Promise<T> {
  return (await (await raw(path, signal)).json()) as T;
}

/** The step a slow read is on, as the engine reports it; undefined when it reports none. */
export async function fetchProgress(route: string, signal?: AbortSignal): Promise<Step | undefined> {
  const p = await get<{ active?: boolean; step?: number; of?: number; label?: string }>(
    `/api/progress?route=${encodeURIComponent(route)}`,
    signal,
  );
  return p.active && p.label && typeof p.step === "number"
    ? { step: p.step, of: p.of ?? 0, label: p.label }
    : undefined;
}

export const fetchUsers = (signal?: AbortSignal) => get<UserSummary[]>("/api/users", signal);
export const fetchPlan = (user: string, signal?: AbortSignal, refresh?: boolean) =>
  get<Plan>(`/api/plan?user=${encodeURIComponent(user)}${refresh ? "&refresh=1" : ""}`, signal);
/** The last good plan, or null when none is kept. */
export const fetchPlanKept = (user: string, signal?: AbortSignal) =>
  get<Kept<Plan>>(`/api/plan-kept?user=${encodeURIComponent(user)}`, signal).catch(() => null);

const q = (user: string) => `user=${encodeURIComponent(user)}`;
export const fetchDocs = (user: string, search = "", signal?: AbortSignal) =>
  get<DocEntry[]>(`/api/docs?${q(user)}${search ? `&q=${encodeURIComponent(search)}` : ""}`, signal);
export const fetchDoc = (user: string, path: string, signal?: AbortSignal) =>
  get<Doc>(`/api/doc?${q(user)}&path=${encodeURIComponent(path)}`, signal);
/** An image from the owner's documents, as a blob: URL (the token cannot ride on an <img> request). */
export async function fetchDocFile(user: string, path: string): Promise<string> {
  const res = await raw(`/api/doc-file?${q(user)}&path=${encodeURIComponent(path)}`);
  return URL.createObjectURL(await res.blob());
}

export const fetchBankSync = (user: string, signal?: AbortSignal) =>
  get<BankSync>(`/api/moneywiz-sync?${q(user)}`, signal);
export const fetchCategories = (user: string, signal?: AbortSignal) =>
  get<MoneyWizCategories>(`/api/moneywiz-categories?${q(user)}`, signal);

export const fetchFixRows = (user: string) => get<FixRows>(`/api/fix-categories?${q(user)}`).then(unshareCards);
/** Open transfer pairs with their rows and bank text: the owner's page only. */
export const fetchOpenTransfers = (user: string) => get<OpenTransfers>(`/api/open-transfers?${q(user)}`);
/** Saves the picks: the edits file for `moneywiz edit` and the rows to leave alone. Counts come back. */
export async function stageFixes(user: string, req: FixStageRequest): Promise<FixStageResult> {
  const res = await fetch(`/api/fix-categories/stage?${q(user)}`, {
    method: "POST",
    headers: { "X-Cashcast-Token": token(), "Content-Type": "application/json" },
    body: JSON.stringify(req),
  });
  const body = await res.json().catch(() => ({ error: res.statusText }));
  if (!res.ok) throw new Error(body.error ?? res.statusText);
  return body;
}

export const fetchGroceries = (user: string, items: string[] = [], signal?: AbortSignal) =>
  get<Groceries>(
    `/api/groceries?${q(user)}${items.length ? `&items=${encodeURIComponent(items.join(","))}` : ""}`,
    signal,
  );

export const fetchRelocation = (user: string, signal?: AbortSignal) =>
  get<RelocationData>(`/api/relocation?${q(user)}`, signal);

export async function runRelocation(
  user: string,
  action: RelocationAction,
  scenario: RelocationScenario,
): Promise<RelocationData> {
  const res = await fetch(`/api/relocation?${q(user)}`, {
    method: "POST",
    headers: { "X-Cashcast-Token": token(), "Content-Type": "application/json" },
    body: JSON.stringify({ action, scenario }),
  });
  const body = await res.json().catch(() => ({ error: res.statusText }));
  if (!res.ok) throw new Error(body.error ?? res.statusText);
  return body as RelocationData;
}

export const fetchActions = (signal?: AbortSignal) => get<Action[]>("/api/actions", signal);
/** Runs one CLI action as the owner. A 400 carries the reason (a missing field, a needed confirm). */
export async function runAction(
  user: string,
  name: string,
  values: Record<string, string | boolean>,
  confirm: boolean,
): Promise<ActionResult> {
  const res = await fetch(`/api/actions/${encodeURIComponent(name)}?${q(user)}`, {
    method: "POST",
    headers: { "X-Cashcast-Token": token(), "Content-Type": "application/json" },
    body: JSON.stringify({ values, confirm }),
  });
  const body = await res.json().catch(() => ({ error: res.statusText }));
  if (!res.ok) throw new Error(body.error ?? res.statusText);
  return body as ActionResult;
}

export const fetchWeekly = (user: string, week?: string, refresh?: boolean, signal?: AbortSignal) =>
  get<Weekly>(
    `/api/weekly?${q(user)}${week ? `&week=${encodeURIComponent(week)}` : ""}${refresh ? "&refresh=1" : ""}`,
    signal,
  );
/** The status table alone: it paints first while the rest of the report loads. */
export const fetchWeeklyStatus = (user: string) =>
  get<{ status: SyncStatus }>(`/api/weekly-status?${q(user)}`).then((r) => r.status);
const weekQuery = (week?: string) => (week ? `&week=${encodeURIComponent(week)}` : "");
/** The last good report, or null when none is kept (a 404 is not an error here). */
export const fetchWeeklyKept = (user: string, week?: string, signal?: AbortSignal) =>
  get<WeeklyKept>(`/api/weekly-kept?${q(user)}${weekQuery(week)}`, signal).catch(() => null);
/** The profile's text parts alone: they need no slow read. */
export const fetchWeeklyText = (user: string, week?: string) =>
  get<WeeklyText>(`/api/weekly-text?${q(user)}${weekQuery(week)}`);
export const fetchStrategy = (user: string, signal?: AbortSignal, refresh?: boolean) =>
  get<StrategyReport>(`/api/strategy?${q(user)}${refresh ? "&refresh=1" : ""}`, signal);
/** The last good strategy report, or null when none is kept. */
export const fetchStrategyKept = (user: string, signal?: AbortSignal) =>
  get<Kept<StrategyReport>>(`/api/strategy-kept?${q(user)}`, signal).catch(() => null);
