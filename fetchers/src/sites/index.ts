// Every site cashcast can fetch with a script. The engine's `fetch run`
// refuses a service that is not listed here.

import type { Site } from "../site.ts";
import { casa } from "./casa.ts";
import { cibc } from "./cibc.ts";
import { etrade } from "./etrade.ts";
import { paypal } from "./paypal.ts";
import { scotiabank } from "./scotiabank.ts";
import { sunlife } from "./sunlife.ts";
import { td } from "./td.ts";
import { wealthsimple } from "./wealthsimple.ts";

export const SITES: Record<string, Site> = {
  cibc,
  td,
  scotiabank,
  wealthsimple,
  sunlife,
  etrade,
  casa,
  paypal,
};
