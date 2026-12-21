// The local pop-up reader: a fake Ollama on loopback stands in for the model.
// The pop-up text is a canary: it must never come back out.

import assert from "node:assert/strict";
import { createServer, type IncomingMessage, type Server } from "node:http";
import type { AddressInfo } from "node:net";
import { test } from "node:test";
import { classifyPopup, isLoopback, isSafeCloseName } from "../src/popup-reader.ts";

const CANARY = "CANARY-PAGE take our survey";

interface Fake {
  url: string;
  server: Server;
  hits: { body: string }[];
}

/** A fake Ollama: `reply` builds the HTTP answer; `hang` never answers. */
async function fake(reply: (req: IncomingMessage) => { status?: number; body: string } | "hang"): Promise<Fake> {
  const hits: { body: string }[] = [];
  const server = createServer((req, res) => {
    let body = "";
    req.on("data", (c) => (body += c));
    req.on("end", () => {
      hits.push({ body });
      const out = reply(req);
      if (out === "hang") return;
      res.writeHead(out.status ?? 200, { "content-type": "application/json" });
      res.end(out.body);
    });
  });
  await new Promise<void>((ok) => server.listen(0, "127.0.0.1", ok));
  const { port } = server.address() as AddressInfo;
  return { url: `http://127.0.0.1:${port}`, server, hits };
}

const says = (label: string) => ({ body: JSON.stringify({ response: JSON.stringify({ label }) }) });

async function withFake<T>(
  reply: Parameters<typeof fake>[0],
  fn: (f: Fake) => Promise<T>,
): Promise<T> {
  const f = await fake(reply);
  try {
    return await fn(f);
  } finally {
    f.server.closeAllConnections();
    f.server.close();
  }
}

test("labels map: dismiss, needs-person, unknown", async () => {
  for (const label of ["dismiss", "needs-person", "unknown"] as const) {
    await withFake(() => says(label), async (f) => {
      assert.equal(await classifyPopup(CANARY, { url: f.url, model: "m" }), label);
      const sent = JSON.parse(f.hits[0].body);
      assert.equal(sent.stream, false);
      assert.equal(sent.format, "json");
    });
  }
});

test("an unexpected label, bad JSON and an HTTP error give unknown", async () => {
  const cases = [
    says("accept"),
    { body: "not json" },
    { body: JSON.stringify({ response: "not json either" }) },
    { body: JSON.stringify({ response: 5 }) },
    { status: 500, body: "{}" },
  ];
  for (const c of cases) {
    await withFake(() => c, async (f) => {
      assert.equal(await classifyPopup(CANARY, { url: f.url, model: "m" }), "unknown");
    });
  }
});

test("a timeout gives unknown", async () => {
  await withFake(() => "hang", async (f) => {
    assert.equal(await classifyPopup(CANARY, { url: f.url, model: "m", timeoutMs: 200 }), "unknown");
  });
});

test("a model server that is down gives unknown", async () => {
  const f = await fake(() => says("dismiss"));
  const url = f.url;
  f.server.close();
  assert.equal(await classifyPopup(CANARY, { url, model: "m", timeoutMs: 500 }), "unknown");
});

test("loopback only: a non-loopback URL is refused without any request", async () => {
  await withFake(() => says("dismiss"), async (f) => {
    // A lookalike host name and a LAN address must not be reached.
    for (const url of [
      "http://example.com:11434",
      "http://127.0.0.1.example.com:11434",
      "http://192.168.1.5:11434",
      "http://0.0.0.0:11434",
      "file:///tmp/x",
      "not a url",
    ]) {
      assert.equal(isLoopback(url), false, url);
      assert.equal(await classifyPopup(CANARY, { url, model: "m" }), "unknown");
    }
    assert.equal(f.hits.length, 0);
    for (const url of ["http://127.0.0.1:1", "http://localhost:1", "http://[::1]:1"]) {
      assert.equal(isLoopback(url), true, url);
    }
  });
});

test("a redirect off the computer is not followed", async () => {
  await withFake(
    () => ({ status: 302, body: "" }),
    async (f) => {
      assert.equal(await classifyPopup(CANARY, { url: f.url, model: "m" }), "unknown");
    },
  );
});

test("off disables it: no request is made", async () => {
  await withFake(() => says("dismiss"), async (f) => {
    assert.equal(await classifyPopup(CANARY, { url: f.url, model: "off" }), "unknown");
    assert.equal(f.hits.length, 0);
  });
});

test("env overrides: CASHCAST_POPUP_MODEL and CASHCAST_OLLAMA_URL", async () => {
  await withFake(() => says("dismiss"), async (f) => {
    const was = { m: process.env.CASHCAST_POPUP_MODEL, u: process.env.CASHCAST_OLLAMA_URL };
    try {
      process.env.CASHCAST_OLLAMA_URL = f.url;
      process.env.CASHCAST_POPUP_MODEL = "tiny";
      assert.equal(await classifyPopup(CANARY), "dismiss");
      assert.equal(JSON.parse(f.hits[0].body).model, "tiny");
      process.env.CASHCAST_POPUP_MODEL = "off";
      assert.equal(await classifyPopup(CANARY), "unknown");
      assert.equal(f.hits.length, 1);
    } finally {
      for (const [k, v] of [["CASHCAST_POPUP_MODEL", was.m], ["CASHCAST_OLLAMA_URL", was.u]] as const) {
        if (v === undefined) delete process.env[k];
        else process.env[k] = v;
      }
    }
  });
});

test("the pop-up text never appears in the returned value or in a log line", async () => {
  const lines: string[] = [];
  const out = process.stderr.write.bind(process.stderr);
  const log = console.log;
  process.stderr.write = ((c: string | Uint8Array) => (lines.push(String(c)), true)) as typeof process.stderr.write;
  console.log = (...a: unknown[]) => void lines.push(a.join(" "));
  const results: string[] = [];
  try {
    // The model echoes the text back in its answer: still not returned.
    await withFake(
      () => ({ body: JSON.stringify({ response: JSON.stringify({ label: "dismiss", echo: CANARY }) }) }),
      async (f) => results.push(await classifyPopup(CANARY, { url: f.url, model: "m" })),
    );
    await withFake(() => ({ status: 500, body: CANARY }), async (f) =>
      results.push(await classifyPopup(CANARY, { url: f.url, model: "m" })),
    );
    results.push(await classifyPopup(CANARY, { url: "http://example.com", model: "m" }));
  } finally {
    process.stderr.write = out;
    console.log = log;
  }
  assert.deepEqual(results, ["dismiss", "unknown", "unknown"]);
  assert.ok(!JSON.stringify(results).includes("CANARY"));
  assert.ok(!lines.join("\n").includes("CANARY"));
});

test("never click Accept: only the fixed close names are safe", () => {
  for (const name of ["Close", "Dismiss", "No thanks", "No, thanks", "Not now", "Got it", "Skip", "Maybe later", " close "]) {
    assert.equal(isSafeCloseName(name), true, name);
  }
  for (const name of [
    "Accept", "Accept all", "Agree", "I agree", "Continue", "Confirm", "Submit", "Pay", "Send", "Transfer",
    "Close and transfer", "Skip verification and pay", "OK", "",
  ]) {
    assert.equal(isSafeCloseName(name), false, name);
  }
});
