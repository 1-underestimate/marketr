// Opens a page in a headless Edge of its own, runs a few steps and saves
// pictures. Nothing shows on screen and the user's browser is not touched.
//
//   node site-shot.mjs <file or url> <out prefix> [--width 1280] [--height 800]
//        [--theme dark] [--lang en] [--reduced] steps...
//
// Steps: "wait:ms", "y:pixels" (scroll to), "f:0.4" (scroll to that share of
// the page), "shot:name", "click:x,y" (viewport pixels), "move:x,y",
// "eval:javascript". Errors the page logs are printed at the end.
//
// For a script that runs in an isolated world of its own (web-pane's post
// buttons), without the network:
//   --serve <url>=<file>   answer requests for <url> with <file>; every other
//                          request fails, so nothing reaches the network
//   --isolated a.js,b.js --world <name> --binding <name>
//                          join the files in one function and add it to every
//                          new document in that world; each call of the binding
//                          prints "binding: <payload>"
//   --bare                 enable the Page domain only (not Runtime or Log), as
//                          the app runs pages; page errors are then not printed
// Step "bind" exposes the binding to that world of the page now (as the app does
// when a document has loaded); "answer:javascript" runs in that world.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, writeFileSync, rmSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { pathToFileURL } from "node:url";

const EDGE = [
  "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  "C:/Program Files/Microsoft/Edge/Application/msedge.exe",
].find(existsSync);

const args = process.argv.slice(2);
const opt = { width: 1280, height: 800, theme: null, lang: null, reduced: false,
  serve: new Map(), isolated: [], world: null, binding: null, runtime: true };
const rest = [];
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  if (a === "--serve") {
    const [from, file] = args[++i].split(/=(.*)/s);
    opt.serve.set(from, file);
  } else if (a === "--isolated") opt.isolated = args[++i].split(",");
  else if (a === "--world") opt.world = args[++i];
  else if (a === "--binding") opt.binding = args[++i];
  else if (a === "--bare") opt.runtime = false;
  else if (a === "--width") opt.width = Number(args[++i]);
  else if (a === "--height") opt.height = Number(args[++i]);
  else if (a === "--theme") opt.theme = args[++i];
  else if (a === "--lang") opt.lang = args[++i];
  else if (a === "--reduced") opt.reduced = true;
  else rest.push(a);
}
const [target, prefix, ...steps] = rest;
if (!EDGE || !target || !prefix) {
  console.error("usage: node site-shot.mjs <file or url> <out prefix> [options] steps...");
  process.exit(2);
}
const url = /^https?:|^file:/.test(target) ? target : pathToFileURL(resolve(target)).href;
const port = 9300 + Math.floor(Math.random() * 500);
const profile = mkdtempSync(join(tmpdir(), "site-shot-"));
const edge = spawn(EDGE, [
  "--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`,
  `--window-size=${opt.width},${opt.height}`, "--hide-scrollbars", "--no-first-run",
  "--disable-extensions", "about:blank",
], { stdio: "ignore" });

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
async function pageSocket() {
  for (let i = 0; i < 60; i++) {
    try {
      const list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json();
      const page = list.find((t) => t.type === "page");
      if (page) return page.webSocketDebuggerUrl;
    } catch {}
    await sleep(250);
  }
  throw new Error("the browser did not start");
}

const problems = [];
// The context of the last call of the binding, for "answer:".
let bindingContext = null;
let ws, nextId = 1;
const pending = new Map();
function send(method, params = {}) {
  const id = nextId++;
  ws.send(JSON.stringify({ id, method, params }));
  return new Promise((ok, fail) => pending.set(id, { ok, fail }));
}

try {
  ws = new WebSocket(await pageSocket());
  await new Promise((ok, fail) => { ws.onopen = ok; ws.onerror = fail; });
  let loaded = () => {};
  ws.onmessage = (event) => {
    const msg = JSON.parse(event.data);
    if (msg.id && pending.has(msg.id)) {
      const { ok, fail } = pending.get(msg.id);
      pending.delete(msg.id);
      msg.error ? fail(new Error(msg.error.message)) : ok(msg.result);
    } else if (msg.method === "Page.loadEventFired") loaded();
    else if (msg.method === "Runtime.exceptionThrown") {
      const d = msg.params.exceptionDetails;
      problems.push(`exception: ${d.exception?.description || d.text} (${d.url || ""}:${d.lineNumber})`);
    } else if (msg.method === "Log.entryAdded" && msg.params.entry.level === "error") {
      problems.push(`log: ${msg.params.entry.text} (${msg.params.entry.url || ""})`);
    } else if (msg.method === "Runtime.consoleAPICalled" && msg.params.type === "error") {
      problems.push(`console.error: ${msg.params.args.map((a) => a.value ?? a.description).join(" ")}`);
    } else if (msg.method === "Runtime.bindingCalled" && msg.params.name === opt.binding) {
      bindingContext = msg.params.executionContextId;
      console.log("binding:", msg.params.payload);
    } else if (msg.method === "Fetch.requestPaused") {
      const { requestId, request } = msg.params;
      const file = opt.serve.get(request.url.split("#")[0]);
      if (file) {
        const type = file.endsWith(".html") ? "text/html; charset=utf-8" : "application/octet-stream";
        send("Fetch.fulfillRequest", { requestId, responseCode: 200,
          responseHeaders: [{ name: "Content-Type", value: type }],
          body: readFileSync(file).toString("base64") }).catch(() => {});
      } else {
        send("Fetch.failRequest", { requestId, errorReason: "BlockedByClient" }).catch(() => {});
      }
    }
  };
  // The Page domain is what lets scripts be added to new documents.
  await send("Page.enable");
  if (opt.runtime) {
    await send("Runtime.enable");
    await send("Log.enable");
  }
  if (opt.serve.size) await send("Fetch.enable", { patterns: [{ urlPattern: "*" }] });
  if (opt.isolated.length) {
    const joined = opt.isolated.map((file) => readFileSync(file, "utf8")).join("\n");
    const source = `(() => {\n'use strict';\n${joined}\n})();`;
    await send("Page.addScriptToEvaluateOnNewDocument", { source, worldName: opt.world });
  }
  await send("Emulation.setDeviceMetricsOverride", {
    width: opt.width, height: opt.height, deviceScaleFactor: 1, mobile: opt.width < 600,
  });
  if (opt.reduced) {
    await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-reduced-motion", value: "reduce" }] });
  }
  // Choices the page remembers are set before it loads.
  const preset = [];
  if (opt.theme) preset.push(`try{localStorage.setItem('site-theme','${opt.theme}')}catch(e){}`);
  if (opt.lang) preset.push(`try{localStorage.setItem('site-lang','${opt.lang}')}catch(e){}`);
  if (preset.length) await send("Page.addScriptToEvaluateOnNewDocument", { source: preset.join(";") });
  const done = new Promise((r) => (loaded = r));
  await send("Page.navigate", { url });
  // The time limit must not hold the script open after the page has loaded
  // (it used to: every run ended fifteen seconds late).
  await Promise.race([done, new Promise((r) => setTimeout(r, 15000).unref())]);
  await sleep(600);

  const evaluate = (expression) => send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
  for (const step of steps) {
    const at = step.indexOf(":");
    const kind = at < 0 ? step : step.slice(0, at);
    const arg = at < 0 ? "" : step.slice(at + 1);
    if (kind === "wait") await sleep(Number(arg));
    else if (kind === "y") await evaluate(`window.scrollTo({top:${Number(arg)},behavior:'instant'})`);
    else if (kind === "f") {
      await evaluate(`window.scrollTo({top:(document.documentElement.scrollHeight-innerHeight)*${Number(arg)},behavior:'instant'})`);
    } else if (kind === "eval") {
      const r = await evaluate(arg);
      console.log("eval:", JSON.stringify(r.result?.value ?? r.exceptionDetails?.text ?? null));
    } else if (kind === "bind") {
      const { frameTree } = await send("Page.getFrameTree");
      const world = await send("Page.createIsolatedWorld", { frameId: frameTree.frame.id, worldName: opt.world });
      bindingContext = world.executionContextId;
      await send("Runtime.addBinding", { name: opt.binding, executionContextId: bindingContext });
      console.log("bound in context", bindingContext);
    } else if (kind === "answer") {
      const r = await send("Runtime.evaluate", { expression: arg, contextId: bindingContext, returnByValue: true });
      console.log("answer:", JSON.stringify(r.result?.value ?? r.exceptionDetails?.text ?? null));
    } else if (kind === "click" || kind === "move") {
      const [x, y] = arg.split(",").map(Number);
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
      if (kind === "click") {
        await send("Input.dispatchMouseEvent", { type: "mousePressed", x, y, button: "left", clickCount: 1 });
        await send("Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button: "left", clickCount: 1 });
      }
    } else if (kind === "shot") {
      const { data } = await send("Page.captureScreenshot", { format: "png" });
      const file = `${prefix}-${arg}.png`;
      writeFileSync(file, Buffer.from(data, "base64"));
      console.log("shot", file);
    } else console.log("unknown step", step);
  }
  const size = await evaluate("JSON.stringify({h:document.documentElement.scrollHeight,w:document.documentElement.scrollWidth,vw:innerWidth})");
  console.log("page", size.result.value);
} catch (error) {
  console.error("failed:", error.message);
  process.exitCode = 1;
} finally {
  console.log(problems.length ? `problems (${problems.length}):\n` + [...new Set(problems)].join("\n") : "no errors logged by the page");
  try { ws?.close(); } catch {}
  await closeBrowser();
}

// Edge hands the work to a second process and the one started here exits at
// once, so killing our child stops nothing: every run used to leave a whole
// browser behind (ten processes, half a gigabyte). Ask the browser itself to
// close, then stop whatever still runs on this run's profile, then remove it.
async function closeBrowser() {
  const version = `http://127.0.0.1:${port}/json/version`;
  try {
    const info = await (await fetch(version)).json();
    const browser = new WebSocket(info.webSocketDebuggerUrl);
    await new Promise((ok, fail) => { browser.onopen = ok; browser.onerror = fail; });
    browser.send(JSON.stringify({ id: 1, method: "Browser.close" }));
  } catch {}
  for (let i = 0; i < 20; i++) {
    try { await fetch(version); } catch { break; }
    await sleep(150);
  }
  try { edge.kill(); } catch {}
  // The profile's folder name is random and only letters, digits and dashes,
  // so it names this run's processes and nobody else's.
  spawnSync("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
    `Get-CimInstance Win32_Process -Filter "Name='msedge.exe'" | ` +
    `Where-Object { $_.CommandLine -like '*${basename(profile)}*' } | ` +
    `ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }`,
  ], { stdio: "ignore" });
  for (let i = 0; i < 10; i++) {
    try { rmSync(profile, { recursive: true, force: true }); } catch {}
    if (!existsSync(profile)) break;
    await sleep(200);
  }
  if (existsSync(profile)) console.error("left behind:", profile);
}
