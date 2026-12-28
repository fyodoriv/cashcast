// Synthetic Chromium checks. Every API response is supplied here.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";

const { chromium } = createRequire(new URL("../../fetchers/package.json", import.meta.url))("playwright-core");
const fixture = JSON.parse(readFileSync(new URL("../src/test/fixture.json", import.meta.url), "utf8"));
const server = await createServer({
  root: fileURLToPath(new URL("../", import.meta.url)),
  configFile: false,
  cacheDir: "node_modules/.vite-session",
  server: { host: "127.0.0.1", port: 0 },
  esbuild: { jsx: "automatic" },
});

async function check(browser, url, width, colorScheme) {
  const page = await browser.newPage({
    viewport: { width, height: 900 },
    colorScheme,
    reducedMotion: "reduce",
    serviceWorkers: "block",
  });
  page.setDefaultTimeout(6000);
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const { plan, users } = structuredClone(fixture);
  const responses = { plan, users };
  const past = "2025-12-28";
  await page.route("**/*", (route) => {
    const req = new URL(route.request().url());
    if (req.origin !== new URL(url).origin) return route.abort();
    if (!req.pathname.startsWith("/api/")) return route.continue();
    const key = req.pathname.slice(5);
    if (key === "weekly" && req.searchParams.get("week") === past)
      return route.fulfill({ json: { ...responses.weekly, week: past, live: false } });
    if (!Object.hasOwn(responses, key) || responses[key] === undefined)
      return route.fulfill({ status: 503, body: "CANARY unavailable" });
    return route.fulfill({ json: responses[key] });
  });
  await page.goto(new URL("harness/weekly.html", url).href);
  const report = await page.evaluate(async () => (await import("/harness/data.ts")).realSizeReport());
  report.weeks = [report.week, past];
  const { today, actions, calendar, holds, fiveDay } = report;
  const strategy = {
    today,
    actions,
    calendar,
    holds,
    fiveDay,
    headline: plan.headline,
    saved: null,
    sections: plan.sections.filter((section) => section.id === "reserve"),
  };
  responses.strategy = strategy;
  responses.weekly = report;
  assert.ok(holds.length && plan.headline.investToday > 0);
  const open = async (key) => {
    await page.goto(`${url}#/${key}`);
    await page.waitForSelector(`main[data-view="${key}"] h2`);
  };
  for (const key of ["overview", "plan"]) {
    await open(key);
    await page
      .getByText(/Cash limit today/)
      .first()
      .waitFor();
    await page.getByRole("link", { name: "Check investment holds" }).click();
    await page.getByText(holds[0].title, { exact: false }).first().waitFor();
    await page.getByText(/No saved investment plan/).waitFor();
    if (width < 760) assert.equal(await page.locator(".nav-more").getAttribute("aria-current"), "location");
  }
  responses.strategy = undefined;
  const refresh = page.getByRole("button", { name: "Read again" });
  await refresh.click();
  const wait = page.getByText(/Wait for a successful read before acting/);
  await wait.waitFor();
  await page
    .getByText(/Previous actions/)
    .first()
    .waitFor();
  await page
    .locator("#report-reserve")
    .getByText(/Previous cash limit/)
    .waitFor();
  responses.strategy = strategy;
  await refresh.click();
  await wait.waitFor({ state: "detached" });
  await page
    .locator("#report-reserve")
    .getByText(/Cash limit today/)
    .waitFor();
  await open("forecast");
  await page.getByText(/Projected investments depend/).waitFor();
  await page.getByRole("link", { name: "Check investment holds" }).waitFor();
  const label = await page.locator(".cash-low p").boundingBox();
  const number = await page.locator(".cash-low > strong").boundingBox();
  assert.ok(number.y >= label.y + label.height && Math.abs(number.x - label.x) < 2, "forecast headline split");
  await open("review");
  const steps = page.locator(".review-list a");
  assert.equal(await steps.count(), 8);
  for (let i = 0; i < 8; i++) {
    await steps.nth(i).click();
    await page.locator(".session-return").click();
    await page.waitForFunction(
      (index) => document.activeElement === document.querySelectorAll(".review-list a")[index],
      i,
    );
  }
  await open("weekly");
  const nav = page.locator(".report-nav");
  await nav.waitFor();
  const week = page.getByLabel("week", { exact: true });
  await week.selectOption(past);
  await page.getByText(/Live numbers are not kept/).waitFor();
  assert.equal(await page.locator("#report-payments").count(), 0);
  assert.doesNotMatch(await nav.textContent(), /today|this week/i);
  // Native type-ahead selects the only archive option starting with R, Review checks.
  await nav.locator("select").press("r");
  assert.equal(await page.evaluate(() => document.activeElement.id), "report-checked");
  for (const id of ["status", "today", "rest", "changed", "improvements"]) {
    const shortcut = nav.locator(`a[data-id="${id}"]`);
    if (await shortcut.isVisible()) await shortcut.press("Enter");
    else await nav.locator("select").selectOption(id);
    assert.equal(await page.evaluate(() => document.activeElement.id), `report-${id}`);
  }
  await week.selectOption(report.week);
  await page.locator("#report-payments").waitFor();
  const options = await nav.locator("option:not([disabled])").evaluateAll((els) => els.map((el) => el.value));
  const links = await nav.locator("a:visible").evaluateAll((els) => els.map((el) => el.dataset.id));
  assert.equal(options.length + links.length, 14);
  assert.equal(new Set([...options, ...links]).size, 14);
  const groups = await nav.locator("optgroup").count();
  assert.ok(groups > 1 && groups <= 7);
  const controls = links.length + (await nav.locator("select:visible").count());
  assert.ok(controls <= 7);
  for (const id of [...links, ...options]) {
    if (links.includes(id)) await nav.locator(`a[data-id="${id}"]`).click();
    else await nav.locator("select").selectOption(id);
    assert.equal(await page.evaluate(() => document.activeElement.id), `report-${id}`);
  }
  responses.weekly = undefined;
  await page.getByRole("button", { name: "Refresh" }).click();
  for (const id of ["today", "rest", "forecast"])
    await page
      .locator(`#report-${id}`)
      .getByText(/Account checks did not refresh/)
      .waitFor();
  await page
    .locator("#report-forecast")
    .getByText(/Previous cash limit/)
    .waitFor();
  responses.weekly = report;
  await page.getByRole("button", { name: "Refresh" }).click();
  await page
    .locator("#report-forecast")
    .getByText(/Cash limit today/)
    .waitFor();
  assert.equal(await page.getByText(/Account checks did not refresh/).count(), 0);
  await page.getByText(holds[0].title, { exact: false }).first().waitFor();
  responses.weekly = { ...report, status: null, forecast: { rows: [], low: null, floor: null, accuracy: null } };
  await page.reload();
  await page.getByText("Sync status is unknown.").waitFor();
  await page.getByText("No forecast yet.").first().waitFor();
  const sample = await page.evaluate(async () => (await import("/src/test/fixCardsFixture.ts")).cardData);
  responses["fix-categories"] = {
    ...sample,
    decisions: 1,
    groups: [{ ...sample.groups[0], count: 1 }],
    rows: [sample.rows[2]],
  };
  responses["moneywiz-categories"] = fixture.moneywizCategories;
  responses["open-transfers"] = { pairs: [] };
  responses["fix-categories/stage"] = { edits: 0, remembered: 0 };
  await open("fixcategories");
  await page.getByRole("button", { name: "See all rows" }).first().click();
  await page.getByRole("button", { name: "It is a transfer", exact: true }).click();
  const choices = page.locator(".fix-transfer");
  await choices.waitFor();
  for (const w of [width, 960]) {
    await page.setViewportSize({ width: w, height: 820 });
    const bounds = await choices.boundingBox();
    assert.ok(bounds.width >= 240 && bounds.x + bounds.width <= w, `narrow transfer choices at ${w}`);
  }
  assert.deepEqual(errors, []);
  await page.close();
  console.log(
    `${width} ${colorScheme} passed. Verified holds, stale and empty reports, 14 section jumps, ${controls} visible controls, ${groups} section groups and forecast alignment.`,
  );
}

try {
  await server.listen();
  const browser = await chromium.launch({
    channel: "chromium",
    args: ["--use-mock-keychain", "--password-store=basic"],
  });
  try {
    for (const width of [390, 1440])
      for (const scheme of ["light", "dark"]) await check(browser, server.resolvedUrls.local[0], width, scheme);
  } finally {
    await browser.close();
  }
} finally {
  await server.close();
}
