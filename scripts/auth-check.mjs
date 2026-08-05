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
const goto = async (url) => { await send("Page.navigate", { url }); await sleep(1200); };

const { targetId } = await send("Target.createTarget", { url: "about:blank" });
({ sessionId } = await send("Target.attachToTarget", { targetId, flatten: true }));
await send("Page.enable"); await send("Runtime.enable"); await send("Network.enable");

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
await sleep(2500);

const headerAfterRegister = await evaluate("document.querySelector('header nav').textContent");
check("registering signs the user in", headerAfterRegister.includes(user), headerAfterRegister.trim());

const cookies = await send("Network.getCookies", { urls: [BASE] });
const sessionCookie = (cookies.cookies ?? []).find((c) => c.name.includes("session") || c.name.startsWith("__Host"));
check("session cookie is set", !!sessionCookie, JSON.stringify((cookies.cookies ?? []).map(c => c.name)));
if (sessionCookie) {
  check("session cookie is httpOnly", sessionCookie.httpOnly === true);
  check("session cookie is sameSite=Lax", sessionCookie.sameSite === "Lax", sessionCookie.sameSite);
}

await goto(`${BASE}/`);
check("session survives navigation", (await evaluate("document.querySelector('header nav').textContent")).includes(user));

await evaluate("document.querySelector('form[action=\"/logout\"]').submit()");
await sleep(2000);
const afterLogout = await evaluate("document.querySelector('header nav').textContent");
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
await sleep(2500);
check("login with correct password works", (await evaluate("document.querySelector('header nav').textContent")).includes(user));

await evaluate("document.querySelector('form[action=\"/logout\"]').submit()");
await sleep(2000);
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
await sleep(2500);
const wrongUrl = await evaluate("location.search");
check("wrong password is rejected", wrongUrl.includes("error=invalid"), wrongUrl);

check("no console errors", errors.length === 0, errors.join(" | "));

console.log("");
console.log(failed === 0 ? "All auth checks passed." : `${failed} auth check(s) failed.`);
browser.kill();
await rm(profile, { recursive: true, force: true }).catch(() => {});
process.exitCode = failed === 0 ? 0 : 1;
