const cad = new Intl.NumberFormat("en-CA", { style: "currency", currency: "CAD", maximumFractionDigits: 0 });
const short = new Intl.NumberFormat("en-CA", { notation: "compact", maximumFractionDigits: 1 });

export const money = (x: number | null | undefined) =>
  x === null || x === undefined ? "—" : cad.format(Math.abs(x) < 0.5 ? 0 : x);
const exactCad = new Intl.NumberFormat("en-CA", { style: "currency", currency: "CAD" });
/** The current limit is a ceiling. Rounding to a whole dollar can overstate it. */
export const investmentLimit = (x?: number | null) =>
  x == null || !Number.isFinite(x) ? "unknown" : Number.isInteger(x) ? money(x) : exactCad.format(x);
/** Axis labels: $12k, -$3.5k. */
export const compact = (x: number) => `${x < 0 ? "-" : ""}$${short.format(Math.abs(x))}`;
export const pct = (x: number | null | undefined, digits = 1) =>
  x === null || x === undefined ? "—" : `${(x * 100).toFixed(digits)}%`;
/** "neg" for amounts below zero, so they show red. */
export const sign = (x: number | null | undefined) => (x !== null && x !== undefined && x < 0 ? "neg" : undefined);

export function monthLabel(ym: string): string {
  const [y, m] = ym.split("-").map(Number);
  return new Date(y, m - 1, 1).toLocaleDateString("en-CA", { month: "short", year: "numeric" });
}

/** "Oct 16" from YYYY-MM-DD. */
export function dayLabel(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString("en-CA", { month: "short", day: "numeric" });
}

const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** "Mar 4, 2024" from YYYY-MM-DD: the full date, with its year, the same in every locale. */
export function dateLabel(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return `${MONTHS[m - 1] ?? "?"} ${d}, ${y}`;
}

export const monthOf = (isoDate: string) => isoDate.slice(0, 7);

/** "Sun, Oct 18" from YYYY-MM-DD: a date people read, never ISO. */
export function weekdayLabel(iso: string): string {
  const [y, m, d] = iso.split("-").map(Number);
  return new Date(y, m - 1, d).toLocaleDateString("en-CA", { weekday: "short", month: "short", day: "numeric" });
}

/** Rewrites every YYYY-MM-DD in engine text as "Apr 30, 2027". */
export function friendlyDates(text: string): string {
  return text.replace(/\b(\d{4})-(\d{2})-(\d{2})\b/g, (whole, y, m, d) => {
    const date = new Date(Number(y), Number(m) - 1, Number(d));
    // A date that rolls over (2027-13-40) is not a real date: leave the text as it is.
    if (date.getMonth() !== Number(m) - 1 || date.getDate() !== Number(d)) return whole;
    return date.toLocaleDateString("en-CA", { month: "short", day: "numeric", year: "numeric" });
  });
}

/** The one map from the engine's forecast method names to words for a person. */
const METHOD_LABELS: Record<string, string> = {
  "trailing-12 median": "Median of the last 12 months",
  "trailing-12 average": "Average of the last 12 months",
  "mean of methods": "Average of all methods",
  "median of methods": "Middle of all methods",
  "flat baseline": "Your fixed monthly number",
  "your own baseline": "12-month average, raised to your number",
  "same month last year": "Same month last year",
};

/** A method name for a person; an unknown name shows as it is. */
export const methodLabel = (name: string): string => METHOD_LABELS[name] ?? name;

/** Engine text with every known method name swapped for its plain label. */
export const plainMethods = (text: string): string =>
  Object.keys(METHOD_LABELS)
    .sort((a, b) => b.length - a.length)
    .reduce((t, k) => t.split(k).join(METHOD_LABELS[k]), text);

/** A five-day check row that passes: verified, or a monthly account's last value. */
export const fiveDayOk = (status: string) => status === "Verified" || status.startsWith("Monthly, from ");
