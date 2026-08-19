import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";

const BASE = "http://127.0.0.1:3010";
const PORT = 9226;
const EDGE = "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe";
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

const profile = await mkdtemp(join(tmpdir(), "auth-"));
const browser = spawn(EDGE, ["--headless=new", `--remote-debugging-port=${PORT}`,
  `--user-data-dir=${profile}`, "--no-first-run", "--disable-gpu", "about:blank"], { stdio: "ignore" });

let version;
for (let i = 0; i < 50; i++) {
  try { version = await (await fetch(`http://127.0.0.1:${PORT}/json/version`)).json(); break; }
  catch { await sleep(200); }
}
const ws = new WebSocket(version.webSocketDebuggerUrl);
await new Promise((res) => ws.addEventListener("open", res, { once: true }));

let id = 1; const pending = new Map(); let sessionId = null; const errors = [];
ws.addEventListener("message", ({ data }) => {
  const m = JSON.parse(data);
  if (m.id && pending.has(m.id)) { pending.get(m.id)(m.result); pending.delete(m.id); return; }
  if (m.method === "Runtime.exceptionThrown") errors.push(m.params.exceptionDetails.text);
});
const send = (method, params = {}) => {
  const mid = id++;
  ws.send(JSON.stringify({ id: mid, method, params, ...(sessionId ? { sessionId } : {}) }));
  return new Promise((r) => pending.set(mid, r));
};
const evaluate = async (e) =>
  (await send("Runtime.evaluate", { expression: e, awaitPromise: true, returnByValue: true })).result.value;
/// polls instead of sleeping: every page makes several round trips to the
/// database before it renders, so a fixed wait is a coin toss
const waitForRender = async () => {
  for (let i = 0; i < 100; i++) {
    const ready = await evaluate(
      "document.readyState === 'complete' && !!document.querySelector('header nav')",
    ).catch(() => false);
    if (ready) return true;
    await sleep(100);
  }
  return false;
};
const goto = async (url) => { await send("Page.navigate", { url }); await waitForRender(); };
const submitForm = async () => {
  await evaluate("document.querySelector('form').submit()");
  await waitForRender();
};

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
({ sessionId } = await send("Target.attachToTarget", { targetId, flatten: true }));
await send("Page.enable"); await send("Runtime.enable"); await send("Network.enable");
// own rate-limit bucket: without a forwarded-for every local client shares one,
// and a suite run just before this one would leave nothing to register with
await send("Network.setExtraHTTPHeaders", {
  headers: { "X-Forwarded-For": `198.51.100.${2 + Math.floor(Math.random() * 200)}` },
});

const user = `probe${Date.now().toString().slice(-8)}`;
const pass = "a-long-enough-password";
let failed = 0;
const check = (name, ok, detail) => {
  console.log(`  ${ok ? "PASS" : "FAIL"}  ${name}${ok || !detail ? "" : ` -- ${detail}`}`);
  if (!ok) failed++;
};

await goto(`${BASE}/register`);
check("register page renders", await evaluate("!!document.querySelector('#register-username')"));

await evaluate(`(() => {
  const set = (sel, v) => {
    const el = document.querySelector(sel);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  };
  set('#register-username', ${JSON.stringify(user)});
  set('#register-email', ${JSON.stringify(user + "@example.com")});
  set('#register-password', ${JSON.stringify(pass)});
  document.querySelector('form').submit();
})()`);
await waitForRender();

const nav = async () =>
  (await evaluate("document.querySelector('header nav')?.textContent ?? '<no header: not a rendered page>'")) ?? "<eval failed>";

const headerAfterRegister = await nav();
check("registering signs the user in", headerAfterRegister.includes(user), headerAfterRegister.trim());

const cookies = await send("Network.getCookies", { urls: [BASE] });
const sessionCookie = (cookies.cookies ?? []).find((c) => c.name.includes("session") || c.name.startsWith("__Host"));
check("session cookie is set", !!sessionCookie, JSON.stringify((cookies.cookies ?? []).map(c => c.name)));
if (sessionCookie) {
  check("session cookie is httpOnly", sessionCookie.httpOnly === true);
  check("session cookie is sameSite=Lax", sessionCookie.sameSite === "Lax", sessionCookie.sameSite);
}

await goto(`${BASE}/`);
check("session survives navigation", (await nav()).includes(user));

await evaluate("document.querySelector('form[action=\"/logout\"]').submit()");
await waitForRender();
const afterLogout = await nav();
check("logout clears the session", afterLogout.includes("Sign in") && !afterLogout.includes(user), afterLogout.trim());

await goto(`${BASE}/login`);
await evaluate(`(() => {
  const set = (sel, v) => {
    const el = document.querySelector(sel);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  };
  set('#login-identifier', ${JSON.stringify(user)});
  set('#login-password', ${JSON.stringify(pass)});
  document.querySelector('form').submit();
})()`);
await waitForRender();
check("login with correct password works", (await nav()).includes(user));

// votes are procedure POSTs and share the register/login bucket, so this block
// spends its own address rather than draining what is left of that one
await send("Network.setExtraHTTPHeaders", {
  headers: { "X-Forwarded-For": `198.51.100.${2 + Math.floor(Math.random() * 200)}` },
});

const upvote = 'li button[aria-label="Upvote"]';
const scoreOf = async () =>
  Number(await evaluate(`document.querySelector('${upvote}')?.nextElementSibling?.textContent?.trim()`));
const waitForScore = async (target) => {
  for (let i = 0; i < 50; i++) {
    if ((await scoreOf()) === target) return true;
    await sleep(100);
  }
  return false;
};

await goto(`${BASE}/`);
check("signed-in visitors get vote controls", await evaluate(`!!document.querySelector('${upvote}')`));
const before = await scoreOf();
await evaluate(`document.querySelector('${upvote}').click()`);
check("upvoting raises the score", await waitForScore(before + 1), `${before} -> ${await scoreOf()}`);

await goto(`${BASE}/`);
check("the vote survives a reload", (await scoreOf()) === before + 1, `expected ${before + 1}, got ${await scoreOf()}`);
// the voted style rides a data attribute plus a static tailwind variant, so it
// has to survive a reload from server-rendered html, not just hydration
check(
  "the button reads as voted after a reload",
  (await evaluate(`document.querySelector('${upvote}').dataset.voted`)) === "true",
);
const votedColor = await evaluate(`getComputedStyle(document.querySelector('${upvote}')).color`);
const mutedColor = await evaluate("getComputedStyle(document.querySelector('footer')).color");
check("the voted button is visually distinct", votedColor !== mutedColor, `both ${votedColor}`);

await evaluate(`document.querySelector('${upvote}').click()`);
check("voting the same way again clears it", await waitForScore(before), `expected ${before}, got ${await scoreOf()}`);
await goto(`${BASE}/`);
check("clearing the vote survives a reload", (await scoreOf()) === before, `expected ${before}, got ${await scoreOf()}`);

await evaluate("document.querySelector('form[action=\"/logout\"]').submit()");
await waitForRender();
await goto(`${BASE}/`);
check(
  "anonymous visitors get a sign-in link rather than a vote button",
  await evaluate(
    `!document.querySelector('${upvote}') && !!document.querySelector('li a[aria-label="Sign in to vote"]')`,
  ),
);

await goto(`${BASE}/login`);
await evaluate(`(() => {
  const set = (sel, v) => {
    const el = document.querySelector(sel);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, v);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  };
  set('#login-identifier', ${JSON.stringify(user)});
  set('#login-password', 'definitely-the-wrong-one');
  document.querySelector('form').submit();
})()`);
await waitForRender();
const wrongUrl = await evaluate("location.search");
check("wrong password is rejected", wrongUrl.includes("error=invalid"), wrongUrl);

check("no console errors", errors.length === 0, errors.join(" | "));

console.log("");
console.log(failed === 0 ? "All auth checks passed." : `${failed} auth check(s) failed.`);
browser.kill();
await rm(profile, { recursive: true, force: true }).catch(() => {});
process.exitCode = failed === 0 ? 0 : 1;
