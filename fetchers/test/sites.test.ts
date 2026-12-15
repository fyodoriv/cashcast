// Each site script's happy path on a synthetic copy of its pages, built from
// the steps in connectors/playbooks/<service>.md. These prove the script and
// the adapter fit together; a real site's own words are checked on the
// owner's first headed run (docs/scripted-downloads-plan.md, "Phases").

import { SITES } from "../src/sites/index.ts";

for (const id of Object.keys(SITES)) {
  await import(`./sites/${id}/cases.ts`);
}
