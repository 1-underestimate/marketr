// The parity table of the engagement score: what the X Score extension's
// own score.js gives for each input below, kept in parity.json beside this
// file. app-core's clips/score.rs (the Rust port) is tested against that
// file; this script also checks the page script's JavaScript port
// (crates/web-pane/src/post_clip/core.js) against it.
//
//   node parity.mjs [--extension <folder of the X Score extension>] [--write]
//   (or set X_SCORE_EXTENSION to that folder)
//
// --write  run the original score.js and write parity.json from it
// (none)   check parity.json against the original (when its folder is
//          there) and against core.js's port; exit 1 on any difference
//
// The extension's files are only read, in a sandbox of their own; nothing
// of them is copied. Counts written as text ("1.2K", "3.4M", "1.2万") are
// read as the page script reads a count it shows (shownNumber in core.js).
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import vm from "node:vm";

const here = dirname(fileURLToPath(import.meta.url));
const args = process.argv.slice(2);
const at = args.indexOf("--extension");
// The folder of the extension (where its score.js is): --extension, else
// the environment variable X_SCORE_EXTENSION.
const extension = (at >= 0 ? args[at + 1] : process.env.X_SCORE_EXTENSION) || "";
const write = args.includes("--write");
const table = join(here, "parity.json");
const core = join(here, "../../../../web-pane/src/post_clip/core.js");

const long = "The quick brown fox jumps over the lazy dog. ".repeat(12).trim();
const japanese = "今日はマーケティングの話をします。広告を減らして、自分の手で作ることが大事です。";
const INPUTS = [
  ["empty, nothing", { text: "" }],
  ["empty with a picture", { text: "", hasMedia: true, likes: 10, views: 500 }],
  ["empty with a video", { text: "", hasVideo: true, likes: 10, views: 5000 }],
  ["short, no counts", { text: "hi" }],
  ["short, likes only", { text: "hello world", likes: 3 }],
  ["short, no views", { text: "hello world", likes: 25, replies: 4, reposts: 2 }],
  ["short, under the baseline", { text: "hello", likes: 5, replies: 1, reposts: 1, views: 400 }],
  ["short, many views", { text: "hello", likes: 50, replies: 10, reposts: 5, views: 20000 }],
  ["long text", { text: long, likes: 120, replies: 30, reposts: 15, views: 9000 }],
  ["long text, verified", { text: long, likes: 120, replies: 30, reposts: 15, views: 9000, isVerified: true }],
  ["Japanese", { text: japanese, likes: 44643, replies: 120, reposts: 3000, views: 1200000 }],
  ["Japanese, verified, video", { text: japanese, likes: 800, replies: 40, reposts: 90, views: 60000, hasVideo: true, isVerified: true }],
  ["emoji outside the basic plane", { text: "🌸🎉 party 🚀", likes: 12, replies: 2, reposts: 1, views: 900 }],
  ["line breaks", { text: "first\nsecond\n\nthird", likes: 7, replies: 1, views: 1500 }],
  ["k counts", { text: "counts in k", likes: "1.2K", replies: "34", reposts: "5.6K", views: "120K" }],
  ["M counts", { text: "counts in M", likes: "1.5M", replies: "12K", reposts: "300K", views: "45M" }],
  ["lower-case k and m", { text: "lower case", likes: "2.5k", replies: "1k", reposts: "3", views: "1.1m" }],
  ["万 counts", { text: "万の単位", likes: "4.4万", replies: "1200", reposts: "3.2万", views: "120万" }],
  ["億 views", { text: "億", likes: "50万", replies: "2万", reposts: "10万", views: "1.2億" }],
  ["counts with commas", { text: "commas", likes: "1,234", replies: "56", reposts: "789", views: "12,345" }],
  ["replies cap", { text: "a question?", replies: 5000, views: 1000 }],
  ["everything at its cap", { text: long, likes: 100000, replies: 100000, reposts: 100000, views: 100000, hasVideo: true }],
  ["everything at its cap, verified", { text: long, likes: 100000, replies: 100000, reposts: 100000, views: 100000, hasVideo: true, isVerified: true }],
  ["dwell at its cap", { text: long, likes: 500, replies: 100, reposts: 100, views: 2000 }],
  ["video, no views", { text: "watch this", hasVideo: true, likes: 40 }],
  ["video, many views", { text: "watch this", hasVideo: true, likes: 40, views: 3000000 }],
  ["picture and text", { text: "look", hasMedia: true, likes: 9, replies: 0, reposts: 1, views: 2500 }],
  ["verified, no counts", { text: "verified", isVerified: true }],
  ["one view", { text: "x", likes: 1, views: 1 }],
  ["zero likes, many views", { text: "quiet post", views: 50000 }],
  ["bookmarks do not count", { text: "saved a lot", bookmarks: 9000, likes: 10, views: 3000 }],
  ["rounding to hundredths", { text: "round me", likes: 333, replies: 7, reposts: 11, views: 77777 }],
  ["hashtags and mentions", { text: "#tag #タグ @alice https://example.com/a?b=c", likes: 21, replies: 3, reposts: 4, views: 6100 }],
  ["huge counts", { text: "viral", likes: 9876543, replies: 123456, reposts: 654321, views: 987654321 }],
];

// Our page script, in a sandbox: its score and the way it reads a count.
const ours = (() => {
  const context = vm.createContext({});
  const source = `(() => {\n'use strict';\nconst OPTIONS = { clip: true, ads: true, score: true };\n${readFileSync(core, "utf8")}\n` +
    `globalThis.__ours = { engagementScore, shownNumber, scoreLabel };\n})();`;
  vm.runInContext(source, context);
  return context.__ours;
})();

const count = (value) => {
  if (value === undefined) return 0;
  if (typeof value === "number") return value;
  const n = ours.shownNumber(value);
  if (n === null) throw new Error(`not a count: ${value}`);
  return n;
};

const rows = INPUTS.map(([name, raw]) => {
  const input = {
    text: raw.text,
    likes: count(raw.likes), replies: count(raw.replies), reposts: count(raw.reposts),
    views: count(raw.views), bookmarks: count(raw.bookmarks),
    hasMedia: !!raw.hasMedia, hasVideo: !!raw.hasVideo, isVerified: !!raw.isVerified,
  };
  const shown = Object.fromEntries(Object.entries(raw).filter(([, v]) => typeof v === "string" && v !== raw.text));
  return { name, input, shown, length: input.text.length };
});

// The original, read where it is, in a sandbox of its own.
function original() {
  const file = extension ? join(extension, "score.js") : "";
  if (!file || !existsSync(file)) return null;
  const context = vm.createContext({});
  vm.runInContext(readFileSync(file, "utf8"), context, { filename: "score.js" });
  const { hasContent, calculateScore } = context.XScore;
  return (input) => (hasContent(input) ? calculateScore(input).total : null);
}

const theirs = original();
let failed = 0;
const say = (ok, what) => {
  if (!ok) failed++;
  console.log(`${ok ? "  ok  " : "  FAIL"}  ${what}`);
};

if (write) {
  if (!theirs) {
    console.error(`score.js not found in ${extension}`);
    process.exit(2);
  }
  const out = {
    about: "Written by parity.mjs from the X Score extension's score.js (calculateScore(...).total; null where hasContent is false). Do not edit by hand.",
    rows: rows.map((row) => ({ ...row, total: theirs(row.input) })),
  };
  writeFileSync(table, JSON.stringify(out, null, 2) + "\n");
  console.log(`wrote ${out.rows.length} rows to ${table}`);
}

const kept = JSON.parse(readFileSync(table, "utf8")).rows;
say(kept.length === rows.length && kept.length >= 30, `the table holds ${kept.length} rows (at least 30)`);
const fixed = (total) => (total === null ? "none" : total.toFixed(2));
for (const row of kept) {
  if (theirs) say(fixed(theirs(row.input)) === fixed(row.total), `score.js: ${row.name} = ${fixed(row.total)}`);
  const input = { ...row.input, chars: row.input.text.length };
  const mine = ours.engagementScore(input);
  say(fixed(mine) === fixed(row.total), `core.js: ${row.name} = ${fixed(mine)}`);
  if (mine !== null) say(ours.scoreLabel(mine) === mine.toFixed(2), `core.js shows ${row.name} as ${ours.scoreLabel(mine)}`);
}
if (!theirs) console.log(`  (score.js not found in ${extension}: checked the table against core.js only)`);
console.log(failed ? `FAILED: ${failed}` : "all passed");
process.exit(failed ? 1 : 0);
