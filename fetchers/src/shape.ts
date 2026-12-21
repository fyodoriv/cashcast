// A masked outline of a page, for fixing a script after a site changes,
// without real data. Like `bin/cashcast columns`: structure stays, values go.
//
// Kept: tag names, roles and input types, and the words of controls (links, buttons,
// tabs, menu items, table headers, legends, dialog and table names) only when
// every word is a common UI word from VOCAB. A name, a payee or an account
// nickname is never in VOCAB, so it is masked even inside a button.
// Masked: every other text and aria-label (letters become "a", digits "9").

import type { Page } from "playwright-core";

/** Words banks and brokers use on controls. Only these survive the mask. */
export const VOCAB = new Set(
  `a about account accounts activity add all and apply at available back balance balances bank banking benefit
  bill bills by cad cancel card cards cash centre chequing close confirm continue create credit csv current date
  day days decline description detail details dismiss document documents done download downloads edit expanded
  export feedback file filter financial for format frame from gains go help history home in introducing investment
  investments last later learn less limited log login logon losses manage maybe menu month monthly months more my
  new next no not now of off offer ok on open options or other overview password pay payment payments pdf
  period plan plans pre-approved previous print qfx quicken rate remind report reporting reports save savings
  search see select settings show sign skip smart special start statement statements stock submit summary survey
  tax tfsa rrsp fhsa resp thanks the time timeframe to today total transaction transactions transfer type update
  usd vault vaults view visit welcome what's year years yes you your`.split(/\s+/),
);

export function mask(text: string): string {
  return text.replace(/[A-Za-z]/g, "a").replace(/\d/g, "9");
}

/** True when every word of `text` is a UI word from VOCAB. */
export function uiWord(text: string): boolean {
  const words = text.toLowerCase().replace(/[,.:;!?()&*+]/g, " ").split(/\s+/).filter(Boolean);
  return words.length > 0 && words.length <= 5 && words.every((w) => VOCAB.has(w));
}

export async function maskedShape(page: Page, timeoutMs = 3000): Promise<string> {
  // Navigation can stall page evaluation. Preserve the original stop reason.
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    return await Promise.race([
      readAllFrames(page),
      new Promise<string>((resolve) => { timer = setTimeout(() => resolve(""), timeoutMs); }),
    ]);
  } finally {
    clearTimeout(timer);
  }
}

/** The main page, then every child frame (an old page can be only a frameset).
 * Frames are numbered, never named by address. */
async function readAllFrames(page: Page): Promise<string> {
  const main = await readShape(page);
  const parts = [main];
  let n = 0;
  for (const frame of page.frames()) {
    if (frame === page.mainFrame()) continue;
    n += 1;
    const shape = await readShape(frame).catch(() => "");
    if (shape) parts.push(`frame ${n}:\n${shape}`);
  }
  return parts.join("\n");
}

async function readShape(page: Page | import("playwright-core").Frame): Promise<string> {
  return page.evaluate((vocab: string[]) => {
    const V = new Set(vocab);
    const KEEP = new Set(["A", "BUTTON", "TH", "LEGEND", "TABLE"]);
    const KEEP_ROLES = new Set(["link", "button", "tab", "menuitem", "columnheader", "dialog", "table"]);
    const m = (t: string) => t.replace(/[A-Za-z]/g, "a").replace(/\d/g, "9");
    const ok = (t: string) => {
      const w = t.toLowerCase().replace(/[,.:;!?()&*+]/g, " ").split(/\s+/).filter(Boolean);
      return w.length > 0 && w.length <= 5 && w.every((x) => V.has(x));
    };
    const lines: string[] = [];
    const walk = (el: Element, depth: number) => {
      if (lines.length > 4000) return;
      const tag = el.tagName.toLowerCase();
      if (["script", "style", "svg", "noscript"].includes(tag)) return;
      const role = el.getAttribute("role");
      const aria = el.getAttribute("aria-label");
      const type = el.getAttribute("type");
      const keep = KEEP.has(el.tagName) || (role !== null && KEEP_ROLES.has(role));
      const own = [...el.childNodes]
        .filter((n) => n.nodeType === 3)
        .map((n) => n.textContent ?? "")
        .join(" ")
        .replace(/\s+/g, " ")
        .trim();
      let line = `${"  ".repeat(depth)}${tag}`;
      if (role) line += `[role=${role}]`;
      if (type) line += `[type=${type}]`;
      if (aria) line += ` aria="${keep && ok(aria) ? aria : m(aria.slice(0, 40))}"`;
      if (own) line += ` "${keep && ok(own) ? own : m(own.slice(0, 40))}"`;
      lines.push(line);
      for (const c of el.children) walk(c, depth + 1);
    };
    walk(document.body, 0);
    return lines.join("\n");
  }, [...VOCAB]);
}
