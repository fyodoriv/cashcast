// A local model's advice on a pop-up no script knows (decision 0018).
//
// When a script meets a pop-up it does not know, it stops with the fixed
// reason `unknown-popup`. This module lets a model on THIS computer (Ollama,
// loopback only) read the pop-up's text and say one of three fixed words.
// The page text goes to the loopback host and nowhere else: any other host is
// refused before a request is made. The text is never logged, returned or
// put in an error.
//
// The label is advice only. The caller closes a pop-up only when the label
// is `dismiss` AND a button on the fixed safe list exists in it.
//
// Lifecycle: no state. Each call is one request; nothing is cached.

import type { Locator } from "playwright-core";

export type PopupLabel = "dismiss" | "needs-person" | "unknown";

export interface PopupReaderOptions {
  /** Ollama base URL. Default: CASHCAST_OLLAMA_URL, else http://127.0.0.1:11434. */
  url?: string;
  /** Model name. Default: CASHCAST_POPUP_MODEL, else llama3.1:8b. "off" disables. */
  model?: string;
  /** Request time limit in ms. Default 20 000. */
  timeoutMs?: number;
}

const DEFAULT_URL = "http://127.0.0.1:11434";
const DEFAULT_MODEL = "llama3.1:8b";
const MAX_TEXT = 2000;
const LOOPBACK = new Set(["127.0.0.1", "localhost", "[::1]", "::1"]);

const PROMPT = [
  "You sort pop-ups that appear over a bank website. Answer with JSON only:",
  '{"label": "dismiss" | "needs-person" | "unknown"}.',
  "dismiss: a notice, survey, promotion, what-is-new message or cookie banner that is safe to close.",
  "needs-person: sign-in, a code, a security question, consent to terms, or anything about money, a payment or a transfer.",
  "unknown: anything else, or when unsure.",
  "Examples (made-up):",
  'Text: "Tell us what you think. Take our 2-minute survey." -> {"label": "dismiss"}',
  'Text: "New: our app now has dark mode. Learn more." -> {"label": "dismiss"}',
  'Text: "Get a bonus offer when you refer a friend." -> {"label": "dismiss"}',
  'Text: "We use cookies to improve your visit." -> {"label": "dismiss"}',
  'Text: "What\'s new: a faster way to view statements." -> {"label": "dismiss"}',
  'Text: "Please sign in again to continue." -> {"label": "needs-person"}',
  'Text: "Enter the 6-digit code we texted you." -> {"label": "needs-person"}',
  'Text: "Answer your security question to go on." -> {"label": "needs-person"}',
  'Text: "Review and accept the updated terms and conditions." -> {"label": "needs-person"}',
  'Text: "Confirm this payment to a new payee." -> {"label": "needs-person"}',
  "Now the pop-up text:",
].join("\n");

/** True only for an http(s) URL whose host is this computer. */
export function isLoopback(url: string): boolean {
  try {
    const u = new URL(url);
    if (u.protocol !== "http:" && u.protocol !== "https:") return false;
    return LOOPBACK.has(u.hostname.toLowerCase());
  } catch {
    return false;
  }
}

function labelOf(value: unknown): PopupLabel {
  return value === "dismiss" || value === "needs-person" ? value : "unknown";
}

/** One label for a pop-up's visible text. Never throws, never returns or logs the text. */
export async function classifyPopup(text: string, opts: PopupReaderOptions = {}): Promise<PopupLabel> {
  const model = opts.model ?? process.env.CASHCAST_POPUP_MODEL ?? DEFAULT_MODEL;
  if (!model || model === "off") return "unknown";
  const base = opts.url ?? process.env.CASHCAST_OLLAMA_URL ?? DEFAULT_URL;
  // The privacy guarantee: no request leaves this computer.
  if (!isLoopback(base)) return "unknown";
  const ctl = new AbortController();
  const timer = setTimeout(() => ctl.abort(), opts.timeoutMs ?? 20_000);
  try {
    const res = await fetch(new URL("/api/generate", base), {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        model,
        prompt: `${PROMPT}\n"""\n${text.slice(0, MAX_TEXT)}\n"""`,
        stream: false,
        format: "json",
        options: { temperature: 0 },
      }),
      redirect: "error",
      signal: ctl.signal,
    });
    if (!res.ok) return "unknown";
    const outer = (await res.json()) as { response?: unknown };
    if (typeof outer.response !== "string") return "unknown";
    const inner = JSON.parse(outer.response) as { label?: unknown };
    return labelOf(inner.label);
  } catch {
    return "unknown";
  } finally {
    clearTimeout(timer);
  }
}

/** The only button names the code will click to close a pop-up. Exact match. */
export const SAFE_CLOSE = /^(close|dismiss|no,? thanks|not now|got it|skip|maybe later)$/i;

export function isSafeCloseName(name: string): boolean {
  return SAFE_CLOSE.test(name.replace(/\s+/g, " ").trim());
}

/** A close control inside `dialog` whose accessible name is on the safe list
 * (a button's text or its aria-label). Accept, Agree, Continue, Confirm,
 * Submit, Pay, Send and Transfer are not on the list, so they never match. */
export function safeCloseControl(dialog: Locator): Locator {
  return dialog.getByRole("button", { name: SAFE_CLOSE });
}
