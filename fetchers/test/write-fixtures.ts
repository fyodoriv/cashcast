// `node fetchers/test/write-fixtures.ts SERVICE DIR`: writes one site's
// synthetic pages to DIR, for the e2e story (tests/e2e/us-40-scripted-fetch.sh).
// Every value is made up; canaries mark what must stay in the inbox.

import { mkdir, writeFile } from "node:fs/promises";
import { dirname, join } from "node:path";
import * as fx from "./site-fixtures.ts";

const [service, dir] = process.argv.slice(2);
const make = (fx as Record<string, () => Record<string, string | Buffer>>)[service ?? ""];
if (!make || !dir) {
  process.stderr.write("usage: write-fixtures.ts SERVICE DIR\n");
  process.exit(2);
}
for (const [path, body] of Object.entries(make())) {
  const f = join(dir, path);
  await mkdir(dirname(f), { recursive: true });
  await writeFile(f, body);
}
