// Builds the sample folder the app is photographed with (and that a newcomer can try the app on).
//   node make-ws.mjs <out dir> [--force]
// A folder that already has something in it is left alone, unless --force is given: then everything
// in it is removed first. Never point --force at a folder of your own.
import { existsSync, mkdirSync, readdirSync, writeFileSync, rmSync } from "node:fs";
import { join } from "node:path";

const args = process.argv.slice(2), force = args.includes("--force"), out = args.find((a) => !a.startsWith("--"));
if (!out) { console.error("usage: node make-ws.mjs <out dir> [--force]"); process.exit(2); }
if (existsSync(out) && readdirSync(out).length) {
  if (!force) { console.error(`${out} is not empty. Give an empty or a new folder, or add --force to replace what is in it.`); process.exit(1); }
  rmSync(out, { recursive: true, force: true });
}
const w = (rel, text) => {
  const p = join(out, rel);
  mkdirSync(join(p, ".."), { recursive: true });
  writeFileSync(p, text.replace(/\r?\n/g, "\n"), "utf8");
};

w("README.md", `# Sample-project

ローンチ週の投稿を作るためのフォルダ。

- \`clips/\`: ページから取ったもの
- \`notes/\`: メモ。[[Hooks]] から読む
- \`posts/\`: 投稿の下書き
- \`boards/\`: 絵コンテ
`);

w("notes/Hooks.md", `# Hooks

最初の 1 文で何を約束するか。

- 1 文目は短く、具体的に。数字か、問いか、意外な事実のどれか 1 つ
- 2 文目で約束を果たす。果たさないと人は離れる
- 動画は最初の 3 秒。完成品を先に見せて、手順はそのあと

## 使える型

1. 数字: 「3 秒で決まる」
2. 問い: 「なぜ 2 枚目で離れるのか」
3. 逆: 「説明から始めない」

出どころは [[2026-12-01 フックは最初の3秒で決まる]]。形は [[Formats]]、出す時間は [[Timing]]、撮る順は [[Shot list]]。
`);
w("notes/Formats.md", `# Formats

同じ話を、形を変えて出す。

- スレッド: 1 投稿に 1 つの話。[[Thread]]
- カルーセル: 1 枚に 1 つの話。[[Carousel]]
- 短い動画: [[Hooks]] の 3 秒から始める

どれも [[Audience]] に合わせて言葉を選ぶ。
`);
w("notes/Timing.md", `# Timing

いつ出すかより、何を先に見せるか。

- 平日の朝 7 時台と夜 21 時台を試す
- 1 週間は同じ時間に出して比べる

段取りは [[Launch plan]]。
`);
w("notes/Launch plan.md", `# Launch plan

公開までの段取り。

- [x] フックを 3 本書く（[[Hooks]]）
- [x] 絵コンテを 6 コマに割る（[[Shot list]]）
- [ ] スレッドの下書き（[[Thread]]）
- [ ] カルーセル 5 枚（[[Carousel]]）
- [ ] 出す時間を決める（[[Timing]]）
`);
w("notes/Thread.md", `# Thread

1 投稿に 1 つの話。1 本目は [[Hooks]] の型から選ぶ。

下書きは \`posts/2026-12-05 launch thread.md\`。
`);
w("notes/Carousel.md", `# Carousel

1 枚に 1 つの話。1 枚目は完成品。

出どころは [[2026-11-30 カルーセルは1枚に1つの話]]。[[Formats]] の 1 つ。
`);
w("notes/Shot list.md", `# Shot list

撮る順。絵コンテ（\`boards/storyboard.json\`）の 6 コマと同じ番号。

1. 完成品の寄り
2. 手元
3. 画面の録画
4. 比べる
5. 結果の数字
6. 名前

フックは 2 回撮る（[[Hooks]]）。
`);
w("notes/Audience.md", `# Audience

1 人で SNS の仕事をしている人。調べたものがタブとスクショに散らばっている。

[[Formats]] と [[Timing]] は、この人の 1 日に合わせる。
`);

const clip = (date, time, title, site, path, quote) => w(`clips/${date} ${title}.md`, `---
type: clip
url: "https://${site}/${path}"
title: "${title}"
clipped: ${date}T${time}+10:30
---

# ${title}

> ${quote}

[${title}](https://${site}/${path})
`);
clip("2026-12-01", "10:24:00", "フックは最初の3秒で決まる", "notes.example", "hooks", "最初の 1 文は約束。2 文目でその約束を果たさないと、人は離れる。");
clip("2026-11-30", "21:05:00", "カルーセルは1枚に1つの話", "slides.example", "one-idea", "1 枚に 2 つ入れると、どちらも読まれない。");
clip("2026-11-30", "08:41:00", "完成品を先に見せる", "frame.example", "finished-first", "1 枚目は完成品。手順はそのあと。");
clip("2026-11-29", "19:12:00", "同じ話を3つの形で", "format.example", "three-forms", "スレッド、動画、画像。話は 1 つ、形は 3 つ。");
clip("2026-11-28", "07:30:00", "最初の3秒は拍で切る", "beat.example", "cut-on-beat", "音の拍に合わせて切ると、最初の 3 秒が短く感じる。");
clip("2026-11-27", "22:18:00", "フックは2回撮る", "takes.example", "two-takes", "速い版と落ち着いた版。編集で選ぶ。");

w("posts/2026-12-05 launch thread.md", `---
type: post
status: draft
---

# Launch thread

1/ 調べたものが、タブと、スクショと、どこかのメモに散らばる。

2/ フィードを並べて、見たものをファイルにして、メモにつなぐ。1 つの画面で。

3/ 下にあるのは、ただのフォルダ。
`);

/* ---- the storyboard: six panels drawn by hand ---- */
let seed = 7;
const rnd = () => { seed = (seed * 16807) % 2147483647; return seed / 2147483647 - 0.5; };
const items = [];
let id = 1;
const stroke = (pts, color = "ink", width = 2) => items.push({ id: id++, type: "stroke", color, width, points: pts.map(([x, y]) => [Math.round((x + rnd() * 2.4) * 10) / 10, Math.round((y + rnd() * 2.4) * 10) / 10]) });
const text = (x, y, t, color = "ink", size = 16) => items.push({ id: id++, type: "text", color, size, at: [x, y], text: t });
const line = (x1, y1, x2, y2, n = 10) => Array.from({ length: n + 1 }, (_, i) => [x1 + (x2 - x1) * i / n, y1 + (y2 - y1) * i / n]);
const rect = (x, y, wd, h) => [...line(x, y, x + wd, y), ...line(x + wd, y, x + wd, y + h), ...line(x + wd, y + h, x, y + h), ...line(x, y + h, x, y)];
const circle = (cx, cy, r, n = 28) => Array.from({ length: n + 2 }, (_, i) => [cx + Math.cos(i / n * Math.PI * 2) * r, cy + Math.sin(i / n * Math.PI * 2) * r]);
const ORANGE = "#F97316", RED = "#E5484D", BLUE = "#3B82F6";
const PW = 300, PH = 170, GX = 44, GY = 92, X0 = 40, Y0 = 60;
const labels = [["1  Hook", "0–3s"], ["2  手元", "3–6s"], ["3  画面", "6–12s"], ["4  比べる", "12–16s"], ["5  数字", "16–19s"], ["6  名前", "19–22s"]];
for (let n = 0; n < 6; n++) {
  const x = X0 + (n % 3) * (PW + GX), y = Y0 + Math.floor(n / 3) * (PH + GY);
  stroke(rect(x, y, PW, PH), "ink", 2.5);
  text(x + 2, y + PH + 10, labels[n][0], "ink", 18);
  text(x + PW - 62, y + PH + 12, labels[n][1], ORANGE, 14);
  const cx = x + PW / 2, cy = y + PH / 2;
  if (n === 0) {            // the finished piece, close up: a phone with a play mark
    stroke(rect(cx - 38, cy - 62, 76, 124), "ink", 2);
    stroke([[cx - 12, cy - 18], [cx + 18, cy], [cx - 12, cy + 18], [cx - 12, cy - 18]], ORANGE, 3);
    stroke(line(x + 26, cy + 40, x + 82, cy + 12, 6), RED, 2); stroke([[x + 70, cy + 10], [x + 82, cy + 12], [x + 76, cy + 23]], RED, 2);
  } else if (n === 1) {     // hands on a desk
    stroke(line(x + 20, cy + 46, x + PW - 20, cy + 46, 14), "ink", 2);
    stroke([[cx - 70, cy + 46], [cx - 58, cy + 4], [cx - 40, cy - 8], [cx - 24, cy + 6], [cx - 14, cy + 46]], "ink", 2);
    stroke([[cx + 14, cy + 46], [cx + 24, cy + 6], [cx + 42, cy - 8], [cx + 58, cy + 4], [cx + 70, cy + 46]], "ink", 2);
    stroke(rect(cx - 22, cy + 14, 44, 26), BLUE, 2);
  } else if (n === 2) {     // a screen recording: a window with panes
    stroke(rect(cx - 104, cy - 58, 208, 116), "ink", 2);
    stroke(line(cx - 104, cy - 40, cx + 104, cy - 40, 12), "ink", 1.5);
    stroke(line(cx - 50, cy - 40, cx - 50, cy + 58, 8), "ink", 1.5);
    stroke(line(cx + 30, cy - 40, cx + 30, cy + 58, 8), "ink", 1.5);
    stroke(rect(cx - 40, cy - 28, 60, 30), ORANGE, 2.5);
  } else if (n === 3) {     // before and after, side by side
    stroke(line(cx, y + 16, cx, y + PH - 16, 10), "ink", 1.5);
    stroke(circle(cx - 74, cy, 30), "ink", 2); stroke(circle(cx + 74, cy, 30), ORANGE, 3);
    stroke(line(cx - 30, cy, cx + 30, cy, 6), RED, 2); stroke([[cx + 20, cy - 8], [cx + 30, cy], [cx + 20, cy + 8]], RED, 2);
  } else if (n === 4) {     // the number: bars going up
    [0, 1, 2, 3].forEach((b) => stroke(rect(cx - 86 + b * 46, cy + 50 - (22 + b * 24), 30, 22 + b * 24), b === 3 ? ORANGE : "ink", b === 3 ? 3 : 2));
    stroke(line(cx - 100, cy + 52, cx + 104, cy + 52, 12), "ink", 2);
  } else {                  // the name: a rounded mark and a line of type
    stroke(rect(cx - 96, cy - 26, 52, 52), ORANGE, 3);
    stroke(line(cx - 30, cy - 8, cx + 96, cy - 8, 10), "ink", 4);
    stroke(line(cx - 30, cy + 14, cx + 50, cy + 14, 8), "ink", 2);
  }
}
text(X0, 14, "Launch reel — 22s, 6 cuts", "ink", 24);
stroke([[X0 + PW + 6, Y0 + PH / 2], [X0 + PW + GX - 6, Y0 + PH / 2]], RED, 2);
stroke([[X0 + 2 * PW + GX + 6, Y0 + PH / 2], [X0 + 2 * PW + 2 * GX - 6, Y0 + PH / 2]], RED, 2);
w("boards/storyboard.json", `{\n  "version": 1,\n  "items": [\n    ${items.map((i) => JSON.stringify(i)).join(",\n    ")}\n  ]\n}\n`);
w("boards/storyboard.md", `# Launch reel

22 秒、6 カット。

1. Hook: 完成品の寄り。「調べたものが散らばる」
2. 手元: キーボードとマウス
3. 画面: フィードを並べて Clip を押す
4. 比べる: タブの山と、1 つの画面
5. 数字: clips/ のファイルが増える
6. 名前
`);
console.log("wrote", out, "items", items.length);
