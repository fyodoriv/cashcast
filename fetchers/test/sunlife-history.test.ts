import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import { runInNewContext } from "node:vm";

test("Sun Life updates the activity on a shared date and carries it across fund lines", async () => {
  const script = await readFile(new URL("../../connectors/scripts/sunlife-history.js", import.meta.url), "utf8");
  const row = (day: string, type: string, fund: string) => ({
    cells: [
      { innerText: day },
      { innerText: day ? "RRSP" : "" },
      {
        querySelector: () => type ? { innerText: type } : null,
        querySelectorAll: () => [fund, "2 units at $10.00"].map(innerText => ({
          innerText, querySelector: () => null,
        })),
      },
      { innerText: "$20.00" },
    ],
  });
  const rows = [
    {},
    row("06 May 2026", "Contribution (Member)", "Alpha"),
    row("", "Contribution (Employer)", "Beta"),
    row("", "", "Gamma"),
    row("", "Transfer (interfund)", "Delta"),
  ];
  let download: Blob | undefined;
  const document = {
    querySelector: (selector: string) => selector.startsWith("table") ? { rows } : null,
    createElement: () => ({ click() {}, remove() {} }),
    body: { appendChild() {} },
  };
  await runInNewContext(script, {
    document, Blob, URL: { createObjectURL(blob: Blob) { download = blob; return "blob:test"; } },
  });
  assert.ok(download);
  const lines = (await download.text()).trim().split("\n").slice(1);
  assert.deepEqual(lines.map(line => line.split(",").slice(0, 3).join(",")), [
    "2026-05-06,RRSP,Contribution (Member)",
    "2026-05-06,RRSP,Contribution (Employer)",
    "2026-05-06,RRSP,Contribution (Employer)",
    "2026-05-06,RRSP,Transfer (interfund)",
  ]);
});
