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
  server: { host: "127.0.0.1", port: 0, hmr: false },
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
  const responses = {
    plan,
    users,
    "session-run": { running: false, stage: "", done: [], failed: [], revision: "initial" },
  };
  let weeklyReads = 0;
  await page.clock.setFixedTime(new Date("2026-01-04T12:00:00"));
  const past = "2025-12-28";
  await page.route("**/*", (route) => {
    const req = new URL(route.request().url());
    if (req.origin !== new URL(url).origin) return route.abort();
    if (!req.pathname.startsWith("/api/")) return route.continue();
    const key = req.pathname.slice(5);
    if (key === "weekly") weeklyReads++;
    if (key === "weekly" && req.searchParams.get("week") === past)
      return route.fulfill({ json: { ...responses.weekly, week: past, live: false } });
    if (!Object.hasOwn(responses, key) || responses[key] === undefined)
      return route.fulfill({ status: 503, body: "CANARY unavailable" });
    return route.fulfill({ json: responses[key] });
  });
  await page.goto(new URL("harness/weekly.html", url).href);
  const report = await page.evaluate(async () => (await import("/harness/data.ts")).realSizeReport());
  const forecastCheck = report.status.checks.find((c) => c.id === "fc0");
  const strategyCheck = report.status.checks.find((c) => c.id === "inv0");
  forecastCheck.id = "forecast-run";
  strategyCheck.id = "strategy-run";
  report.weeks = [report.week, past];
  const { today, actions, calendar, holds, fiveDay } = report;
  plan.today = today;
  const strategy = {
    user: plan.user,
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
    await page.waitForSelector(`main[data-view="${key === "plan" ? "forecast" : key}"] h2`);
  };
  for (const key of ["overview", "plan"]) {
    await open(key);
    await page
      .getByText(/Cash limit today/)
      .first()
      .waitFor();
    if (key === "plan") {
      await page.getByLabel("one-off cost").fill("125");
      await page
        .getByText(/Unsaved scenario/)
        .first()
        .waitFor();
      assert.equal(await page.locator("main figure").count(), 1);
      await page.getByRole("button", { name: "Reset", exact: true }).click();
    }
    await page.getByRole("link", { name: /Check investment holds/ }).click();
    await page.getByText(holds[0].title, { exact: false }).first().waitFor();
    await page.getByText(/No saved investment plan/).waitFor();
    await page.waitForFunction(() => document.activeElement?.id === "forecast-strategy");
    if (width < 760) assert.equal(await page.locator(".nav-more").getAttribute("aria-current"), null);
  }
  responses.strategy = undefined;
  const refresh = page.getByRole("button", { name: "Read again" });
  await refresh.click();
  const wait = page.getByText(/Could not read the strategy report/);
  await wait.waitFor();
  assert.equal(await page.locator("#report-reserve, #report-decide").count(), 0);
  responses.strategy = strategy;
  await page.getByRole("button", { name: "Try again" }).click();
  await wait.waitFor({ state: "detached" });
  await page
    .locator("#report-reserve")
    .getByText(/Cash limit today/)
    .waitFor();
  await open("forecast");
  await page.getByText(/Projected investments depend/).waitFor();
  await page.getByRole("link", { name: /Check investment holds/ }).waitFor();
  const label = await page.locator(".cash-low p").boundingBox();
  const number = await page.locator(".cash-low > strong").boundingBox();
  assert.ok(number.y >= label.y + label.height && Math.abs(number.x - label.x) < 2, "forecast headline split");
  await open("weekly");
  const timeline = page.getByRole("region", { name: "Weekly progress" });
  await timeline.getByText("30 of 32 checks passed · 2 open").waitFor();
  assert.equal(await page.locator(".report-block, .report-nav, .automatic-checks").count(), 0);
  assert.ok(await timeline.getByRole("link", { name: "Cash forecast" }).isVisible());
  await timeline.getByRole("button", { name: "Investment strategy" }).click();
  await page.getByText(holds[0].title, { exact: false }).first().waitFor();
  await timeline.getByRole("button", { name: "Needs input for Account checks" }).press("Enter");
  await page.getByRole("region", { name: "Review details" }).waitFor();
  await timeline.getByRole("button", { name: "Needs input for Questions" }).press("Enter");
  const decide = page.locator(".weekly-detail").getByRole("link", { name: "Fix categories" });
  assert.equal(await page.locator(".weekly-detail input, .weekly-detail select, .automatic-checks").count(), 0);
  await decide.press("Enter");
  await page.getByRole("button", { name: "Back to Weekly report" }).click();
  await page.waitForFunction(() => document.activeElement === document.querySelector(".weekly-detail a"));
  assert.equal(weeklyReads, 1, "Returning from a question reuses the same verified revision.");
  const reviewLinks = page.locator("nav.review-links");
  const checkLinks = async () => {
    assert.equal(await reviewLinks.evaluate((nav) => getComputedStyle(nav).position), "static");
    assert.ok((await reviewLinks.boundingBox()).height <= (width < 760 ? 104 : 48));
  };
  const released = await page.evaluate(async () => {
    const { readyReport } = await import("/src/test/weeklyTopFixture.ts");
    return readyReport((await import("/harness/data.ts")).realSizeReport());
  });
  released.weeks = report.weeks;
  released.status.checks.push(forecastCheck, strategyCheck);
  released.status.overall.passed = released.status.overall.total = released.status.checks.length;
  responses.weekly = released;
  responses["session-run"].revision = "updated";
  await open("review");
  await page.getByText("Current records loaded.").waitFor();
  assert.equal(weeklyReads, 2, "New evidence requires a new read.");
  await checkLinks();
  const evidence = page.locator("details.monthly-evidence");
  assert.equal(await evidence.evaluate((el) => el.open), false);
  await evidence.locator("summary").press("Enter");
  const steps = page.locator(".review-list a");
  assert.equal(await steps.count(), 8);
  assert.equal(await page.locator(".monthly input").count(), 0);
  assert.equal(await evidence.locator(".monthly-outcome").count(), 8);
  assert.equal((await evidence.locator('[data-outcome="On hold"]').count()) > 0, true);
  for (let i = 0; i < 8; i++) {
    await steps.nth(i).click();
    await page.locator(".session-return").click();
    // Navigation can restore focus before the revision poll validates current records.
    await page.getByText("Current records loaded.").waitFor();
    await page.waitForFunction(
      (index) => document.activeElement === document.querySelectorAll(".review-list a")[index],
      i,
    );
    assert.ok(await evidence.evaluate((el) => el.open));
    assert.equal(await page.locator(".monthly input").count(), 0);
  }
  assert.ok((await evidence.locator("summary").boundingBox()).height >= 44);
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
  responses.weekly = await page.evaluate(async () => {
    const { check, readyReport } = await import("/src/test/weeklyTopFixture.ts");
    const { monthlyFacts } = await import("/src/test/monthlyFixture.ts");
    const current = monthlyFacts(readyReport());
    current.status.checks.push(
      check("moneywiz-coverage", "MoneyWiz", "pass", {
        value: "10 of 10 MoneyWiz rows (100.0 %), 0 bank rows not in MoneyWiz",
      }),
    );
    return current;
  });
  responses["session-run"].revision = "reconciled";
  await page.reload();
  await page.getByText("No decisions needed.").waitFor();
  assert.equal(await page.locator(".monthly input").count(), 0);
  await page.getByText(/2 unverified/).waitFor();
  responses.weekly = released;
  responses["session-run"].revision = "later";
  await page.reload();
  await page.getByText("No decisions identified so far.").waitFor();
  await open("weekly");
  const nav = page.locator(".report-nav");
  await nav.waitFor();
  const week = page.getByLabel("week", { exact: true });
  await week.selectOption(past);
  await page.getByText(/Live numbers are not kept/).waitFor();
  assert.equal(await page.locator("#report-payments").count(), 0);
  assert.equal(await page.getByRole("navigation", { name: "Continue this review" }).count(), 0);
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
  await timeline.getByRole("button", { name: "Payment checks" }).press("Enter");
  const automatic = page.getByRole("region", { name: "Automatic checks" });
  await automatic.waitFor();
  responses.weekly = undefined;
  await page.getByRole("button", { name: "Refresh" }).click();
  await page.getByRole("button", { name: "Try again" }).waitFor();
  assert.equal(await page.locator(".report-block, .report-nav, .automatic-checks").count(), 0);
  responses.weekly = released;
  await page.getByRole("button", { name: "Refresh" }).click();
  await page
    .locator("#report-forecast")
    .getByText(/Cash limit today/)
    .waitFor();
  assert.equal(await page.getByText(/Account checks did not refresh/).count(), 0);
  await page.getByText(holds[0].title, { exact: false }).first().waitFor();
  responses.weekly = { ...report, status: null, forecast: { rows: [], low: null, floor: null, accuracy: null } };
  await page.reload();
  await timeline.getByText("Account checks unavailable.").waitFor();
  assert.equal(await page.locator(".report-block").count(), 0);
  assert.equal(await timeline.getByRole("link", { name: "Cash forecast" }).count(), 0);
  // Five automatic holds and an unverified sync must not create six owner questions.
  responses.weekly = await page.evaluate(async () => {
    const { check, weeklyData } = await import("/src/test/weeklyTopFixture.ts");
    const data = weeklyData([check("card-sign", "Downloads", "open"), check("reminders-sync", "Tasks", "open")]);
    data.actions.payments = Array.from({ length: 5 }, (_, i) => ({
      status: i % 2 ? "Hold" : "Check",
      subject: `Test card ${i + 1}`,
      next: "CANARY private instruction",
      asOf: data.today,
      evidence: "Statement unverified.",
    }));
    return data;
  });
  await page.reload();
  await timeline.getByText("0 of 2 checks passed · 2 open").waitFor();
  assert.equal(await timeline.getByText("Needs input").count(), 0);
  assert.equal(await timeline.locator('li[data-state="done"]').getByText("Questions").count(), 1);
  for (const button of ["Payment checks", "Card evidence", "Sync status"]) {
    if (button !== "Payment checks") await timeline.getByRole("button", { name: "Account checks" }).press("Enter");
    await page.getByRole("button", { name: button, exact: true }).press("Enter");
    await automatic.getByText("Sync unverified").waitFor();
    assert.equal(await automatic.getByText("On hold", { exact: true }).count(), 5);
    assert.equal(await automatic.locator("select, input, textarea").count(), 0);
    assert.equal(await page.locator(".report-block").count(), 0);
    assert.doesNotMatch(await automatic.textContent(), /CANARY/);
    assert.ok(await page.evaluate(() => document.activeElement.classList.contains("weekly-detail")));
  }
  assert.ok(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth));
  responses.weekly = report;
  responses["session-run"].revision = "held-strategy";
  strategyCheck.state = "open";
  await open("forecast");
  await page.reload();
  await page.getByText("Investment strategy on hold").waitFor();
  assert.equal(await page.locator("#report-decide").count(), 0);
  forecastCheck.state = "open";
  await page.reload();
  await page.getByText(/Forecast unavailable/).waitFor();
  assert.equal(await page.locator("#forecast-strategy, main figure").count(), 0);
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
