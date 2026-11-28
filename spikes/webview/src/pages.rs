//! Local test pages served through the `spike://` custom protocol.

use std::borrow::Cow;

use wry::http::{Request, Response};

pub const PROTOCOL: &str = "spike";

pub fn url(id: &str) -> String {
    format!("{PROTOCOL}://localhost/probe?id={id}")
}

/// Serve the probe page. It reports resize / visibility events through `window.ipc`
/// and exposes `window.__probe()` for counter reads from the app.
pub fn handle(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let id = req
        .uri()
        .query()
        .and_then(|q| q.split('&').find_map(|kv| kv.strip_prefix("id=")))
        .unwrap_or("probe")
        .to_string();
    let html = PROBE.replace("__ID__", &id);
    Response::builder()
        .header("Content-Type", "text/html; charset=utf-8")
        .body(Cow::Owned(html.into_bytes()))
        .unwrap()
}

const PROBE: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><title>probe __ID__</title>
<style>
html,body{margin:0;height:100%;background:#204060;color:#fff;font:14px/1.5 Segoe UI,system-ui;overflow:hidden}
#b{position:fixed;inset:0;border:4px solid #ff00ff;box-sizing:border-box;pointer-events:none}
#t{position:absolute;left:18px;top:14px;white-space:pre}
</style></head>
<body><div id="b"></div><div id="t"></div>
<script>
const id = "__ID__";
let raf = 0, ticks = 0;
const visLog = [];
function post(o) { try { window.ipc.postMessage(JSON.stringify(o)); } catch (e) {} }
function draw() {
  document.getElementById('t').textContent =
    `probe ${id}\nviewport ${innerWidth} x ${innerHeight} @ dpr ${devicePixelRatio}\nraf ${raf}  ticks ${ticks}\nvisibility ${document.visibilityState}`;
}
function loop() { raf++; if (raf % 15 === 0) draw(); requestAnimationFrame(loop); }
requestAnimationFrame(loop);
setInterval(() => { ticks++; }, 100);
addEventListener('resize', () => {
  draw();
  post({k: 'resize', id, w: innerWidth, h: innerHeight, t: Date.now()});
  requestAnimationFrame(() => post({k: 'resize_raf', id, w: innerWidth, h: innerHeight, t: Date.now()}));
});
document.addEventListener('visibilitychange', () => {
  visLog.push([document.visibilityState, Date.now()]);
  post({k: 'vis', id, v: document.visibilityState, t: Date.now()});
});
window.__probe = () => JSON.stringify({id, raf, ticks, vis: document.visibilityState, visLog, w: innerWidth, h: innerHeight, t: Date.now()});
post({k: 'ready', id, w: innerWidth, h: innerHeight, t: Date.now()});
draw();
</script></body></html>"#;
