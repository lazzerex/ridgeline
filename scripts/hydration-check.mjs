// Browser regression gate for Topcoat hydration.
//
// A hydration failure in this app is silent: the first bad signal reference
// throws mid-treewalk and every interactive feature after it stops working,
// while the server-rendered HTML still looks correct. Route-level checks cannot
// see that, so this drives a real browser over the DevTools protocol and fails
// on any console error.
//
// Zero dependencies: Node 22 has a native WebSocket client, and Edge speaks CDP.
//
//   node scripts/hydration-check.mjs [baseUrl]

import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BASE_URL = process.argv[2] ?? "http://127.0.0.1:3010";
const DEBUG_PORT = 9222;
const EDGE_PATHS = [
  "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
  "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
];

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

class Session {
  constructor(ws) {
    this.ws = ws;
    this.nextId = 1;
    this.pending = new Map();
    this.sessionId = null;
    this.consoleErrors = [];

    ws.addEventListener("message", ({ data }) => {
      const message = JSON.parse(data);
      if (message.id && this.pending.has(message.id)) {
        const { resolve, reject } = this.pending.get(message.id);
        this.pending.delete(message.id);
        message.error ? reject(new Error(JSON.stringify(message.error))) : resolve(message.result);
        return;
      }
      if (message.method === "Runtime.exceptionThrown") {
        const { exceptionDetails } = message.params;
        this.consoleErrors.push(
          exceptionDetails.exception?.description ?? exceptionDetails.text,
        );
      }
      if (message.method === "Runtime.consoleAPICalled" && message.params.type === "error") {
        this.consoleErrors.push(
          message.params.args.map((a) => a.description ?? a.value).join(" "),
        );
      }
    });
  }

  send(method, params = {}) {
    const id = this.nextId++;
    const payload = { id, method, params };
    if (this.sessionId) payload.sessionId = this.sessionId;
    this.ws.send(JSON.stringify(payload));
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      setTimeout(() => reject(new Error(`${method} timed out`)), 15000);
    });
  }

  // Returns the value of `expression`, which may be an async IIFE.
  async evaluate(expression) {
    const { result, exceptionDetails } = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
    });
    if (exceptionDetails) throw new Error(exceptionDetails.exception?.description ?? "eval failed");
    return result.value;
  }

  async goto(url) {
    this.consoleErrors.length = 0;
    await this.send("Page.navigate", { url });
    // Poll for the runtime's own readiness rather than the load event: hydration
    // runs after load, and a fixed sleep either flakes or wastes time.
    for (let i = 0; i < 60; i++) {
      const ready = await this.evaluate("document.readyState === 'complete'").catch(() => false);
      if (ready) break;
      await sleep(100);
    }
    await sleep(400);
  }
}

async function fetchJson(path) {
  const response = await fetch(`http://127.0.0.1:${DEBUG_PORT}${path}`);
  return response.json();
}

async function main() {
  const edge = EDGE_PATHS.find((path) => existsSync(path));
  if (!edge) throw new Error("Microsoft Edge not found");

  const profile = await mkdtemp(join(tmpdir(), "ridgeline-cdp-"));
  const browser = spawn(edge, [
    "--headless=new",
    `--remote-debugging-port=${DEBUG_PORT}`,
    `--user-data-dir=${profile}`,
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-gpu",
    "about:blank",
  ], { stdio: "ignore" });

  const failures = [];
  const pass = (name) => console.log(`  PASS  ${name}`);
  const fail = (name, detail) => {
    console.log(`  FAIL  ${name}${detail ? ` -- ${detail}` : ""}`);
    failures.push(name);
  };

  try {
    let version;
    for (let i = 0; i < 50; i++) {
      try {
        version = await fetchJson("/json/version");
        break;
      } catch {
        await sleep(200);
      }
    }
    if (!version) throw new Error("Edge did not expose a debugging endpoint");

    const ws = new WebSocket(version.webSocketDebuggerUrl);
    await new Promise((resolve, reject) => {
      ws.addEventListener("open", resolve, { once: true });
      ws.addEventListener("error", reject, { once: true });
    });

    const session = new Session(ws);
    const { targetId } = await session.send("Target.createTarget", { url: "about:blank" });
    const { sessionId } = await session.send("Target.attachToTarget", { targetId, flatten: true });
    session.sessionId = sessionId;
    await session.send("Page.enable");
    await session.send("Runtime.enable");
    await session.send("Network.enable");
    // own rate-limit bucket: upvotes are POSTs, and without a forwarded-for
    // every local client shares one bucket with the other suites
    await session.send("Network.setExtraHTTPHeaders", {
      headers: { "X-Forwarded-For": `198.51.100.${2 + Math.floor(Math.random() * 200)}` },
    });

    console.log("Hydration and interactivity");

    await session.goto(`${BASE_URL}/`);
    if (session.consoleErrors.length === 0) {
      pass("front page loads with no console errors");
    } else {
      fail("front page loads with no console errors", session.consoleErrors.join(" | "));
    }

    const themeBefore = await session.evaluate(
      "document.querySelector('body > div').className.includes('dark')",
    );
    await session.evaluate(
      "document.querySelector('[aria-label=\"Toggle color theme\"]').click()",
    );
    await sleep(600);
    const themeAfter = await session.evaluate(
      "document.querySelector('body > div').className.includes('dark')",
    );
    themeBefore !== themeAfter
      ? pass("theme toggle flips the dark class")
      : fail("theme toggle flips the dark class", `stayed ${themeBefore}`);

    const scoreBefore = await session.evaluate(
      "document.querySelector('ol li span.tabular-nums').textContent.trim()",
    );
    await session.evaluate("document.querySelector('ol li button[aria-label=\"Upvote\"]').click()");
    await sleep(800);
    const scoreAfter = await session.evaluate(
      "document.querySelector('ol li span.tabular-nums').textContent.trim()",
    );
    scoreAfter !== scoreBefore
      ? pass(`front-page upvote updates in place (${scoreBefore} -> ${scoreAfter})`)
      : fail("front-page upvote updates in place", `stayed ${scoreBefore}`);

    const rowsBefore = await session.evaluate("document.querySelectorAll('ol li').length");
    await session.evaluate(`(() => {
      const input = document.querySelector('#item-search');
      const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
      setter.call(input, 'tokio');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    })()`);
    await sleep(1200);
    const rowsAfter = await session.evaluate("document.querySelectorAll('ol li').length");
    rowsAfter < rowsBefore
      ? pass(`search shard refetches and narrows the list (${rowsBefore} -> ${rowsAfter})`)
      : fail("search shard refetches and narrows the list", `${rowsBefore} -> ${rowsAfter}`);

    await session.goto(`${BASE_URL}/items/1`);
    if (session.consoleErrors.length === 0) {
      pass("item detail loads with no console errors");
    } else {
      fail("item detail loads with no console errors", session.consoleErrors.join(" | "));
    }

    const detailBefore = await session.evaluate(
      "document.querySelector('article button[aria-label=\"Upvote\"]').textContent.trim()",
    );
    await session.evaluate(
      "document.querySelector('article button[aria-label=\"Upvote\"]').click()",
    );
    await sleep(800);
    const detailAfter = await session.evaluate(
      "document.querySelector('article button[aria-label=\"Upvote\"]').textContent.trim()",
    );
    detailAfter !== detailBefore
      ? pass(`item-detail upvote updates in place (${detailBefore} -> ${detailAfter})`)
      : fail("item-detail upvote updates in place", `stayed ${detailBefore}`);

    // the voted style rides a data attribute plus a static tailwind variant, so
    // it has to survive a reload from server-rendered html, not just hydration
    const votedAttr = await session.evaluate(
      "document.querySelector('article button[aria-label=\"Upvote\"]').getAttribute('data-voted')",
    );
    votedAttr === "true"
      ? pass("voted state renders as data-voted=true after voting")
      : fail("voted state renders as data-voted=true after voting", `got ${votedAttr}`);

    await session.goto(`${BASE_URL}/items/1`);
    const afterReload = await session.evaluate(
      "document.querySelector('article button[aria-label=\"Upvote\"]').getAttribute('data-voted')",
    );
    const styled = await session.evaluate(`(() => {
      const button = document.querySelector('article button[aria-label="Upvote"]');
      return getComputedStyle(button).color;
    })()`);
    const muted = await session.evaluate(`(() => {
      const link = document.querySelector('footer');
      return getComputedStyle(link).color;
    })()`);
    afterReload === "true"
      ? pass("voted state survives a reload (server-rendered)")
      : fail("voted state survives a reload (server-rendered)", `got ${afterReload}`);
    styled !== muted
      ? pass(`voted button is visually distinct (${styled})`)
      : fail("voted button is visually distinct", `same as muted: ${styled}`);

    ws.close();
  } finally {
    browser.kill();
    await rm(profile, { recursive: true, force: true }).catch(() => {});
  }

  console.log("");
  if (failures.length === 0) {
    console.log("All checks passed.");
  } else {
    console.log(`${failures.length} check(s) failed.`);
    process.exitCode = 1;
  }
}

main().catch((error) => {
  console.error(error);
  process.exitCode = 1;
});
