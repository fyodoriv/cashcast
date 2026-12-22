// A masked outline of a page, for fixing a script after a site changes,
// without real data. Like `bin/cashcast columns`: structure stays, values go.
//
// Kept: tag names, roles and input types, and in controls (links, buttons, tabs,
// menu items, options, labels, headings, table headers, legends, dialog and table
// names, and any element inside one) each word that is a common UI word from
// VOCAB. Every other word there is masked: a name, a payee or an account nickname
// is not in VOCAB, so "Pay Jane" shows as "Pay aaaa".
// Masked: every other text and aria-label (letters become "a", digits "9").

import type { Page } from "playwright-core";

/** Words banks and brokers use on controls. Only these survive the mask. */
export const VOCAB = new Set(
  `a about account accounts activity add all and apply at available back balance balances bank banking benefit
  bill bills build by cad cancel card cards cash centre chequing close confirm continue create credit csv current custom date
  day days decline description detail details dialog dismiss document documents done download downloads edit error expand expanded
  export feedback file filter financial for format frame from gains go help history home in introducing investment
  investments last later learn less limited log login logon losses manage maybe menu month monthly months more my
  new next no not now of off offer ok on open options or other overview password pay payment payments pdf
  period plan plans pre-approved previous print qfx quicken range rate ready refresh remind report reporting reports request save savings
  search see select settings show sign skip smart sorry special start statement statements stock submit summary survey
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
    const KEEP = new Set(["A", "BUTTON", "TH", "LEGEND", "TABLE", "LABEL", "OPTION", "H1", "H2", "H3", "H4"]);
    const KEEP_ROLES = new Set(["link", "button", "tab", "menuitem", "option", "heading", "columnheader", "dialog", "table"]);
    // A table or dialog names itself; its content is page text, not a control.
    const holds = (el: Element, role: string | null) => el.tagName !== "TABLE" && role !== "table" && role !== "dialog";
    const m = (t: string) => t.replace(/[A-Za-z]/g, "a").replace(/\d/g, "9");
    // Word by word: only a UI word from the list shows.
    const words = (t: string) => t.replace(/[^\s,.:;!?()&*+]+/g, (w) => (V.has(w.toLowerCase()) ? w : m(w)));
    const lines: string[] = [];
    const walk = (el: Element, depth: number, inside: boolean) => {
      if (lines.length > 4000) return;
      const tag = el.tagName.toLowerCase();
      if (["script", "style", "svg", "noscript"].includes(tag)) return;
      const role = el.getAttribute("role");
      const aria = el.getAttribute("aria-label");
      const type = el.getAttribute("type");
      const control = KEEP.has(el.tagName) || (role !== null && KEEP_ROLES.has(role));
      const keep = inside || control;
      const own = [...el.childNodes]
        .filter((n) => n.nodeType === 3)
        .map((n) => n.textContent ?? "")
        .join(" ")
        .replace(/\s+/g, " ")
        .trim();
      let line = `${"  ".repeat(depth)}${tag}`;
      if (role) line += `[role=${role}]`;
      if (type) line += `[type=${type}]`;
      if (aria) line += ` aria="${keep ? words(aria.slice(0, 40)) : m(aria.slice(0, 40))}"`;
      if (own) line += ` "${keep ? words(own.slice(0, 40)) : m(own.slice(0, 40))}"`;
      lines.push(line);
      for (const c of el.children) walk(c, depth + 1, inside || (control && holds(el, role)));
    };
    walk(document.body, 0, false);
    return lines.join("\n");
  }, [...VOCAB]);
}
