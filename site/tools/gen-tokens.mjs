// Writes site/tokens.css from crates/app/src/ui.rs, so the page's copy of the
// app's window uses the app's own sizes and colours. Run it again whenever
// ui.rs changes:
//
//   node site/tools/gen-tokens.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const source = readFileSync(join(here, "../../crates/app/src/ui.rs"), "utf8");

// `pub const NAME: f32 = 8.;` and the few that are named after another.
const numbers = new Map();
const aliases = [];
for (const m of source.matchAll(/^pub const ([A-Z0-9_]+): (?:f32|u64|u32|usize) = ([^;]+);/gm)) {
  const value = m[2].trim();
  if (/^-?[0-9.]+$/.test(value)) numbers.set(m[1], Number(value));
  else if (/^[A-Z0-9_]+$/.test(value)) aliases.push([m[1], value]);
}
for (const [name, other] of aliases) if (numbers.has(other)) numbers.set(name, numbers.get(other));

// Not lengths: shares, alphas, counts and times keep their bare number.
const bare = /(_ALPHA|_OPACITY|_END|_START|_MARGIN|_FROM|_UP_TO|_LINKS|_CONTRAST|_GROWTH)$|^GRAPH_LABEL_FLIP/;
const unit = (name) => (name.endsWith("_MS") ? "ms" : bare.test(name) ? "" : "px");

// `pub const DARK_SURFACES: Surfaces = Surfaces { canvas: "#110803", ... };`
function colours(constant) {
  const block = source.match(new RegExp(`pub const ${constant}: \\w+ = \\w+ \\{([\\s\\S]*?)\\n\\};`));
  if (!block) throw new Error(`${constant} is not in ui.rs`);
  const out = [];
  for (const m of block[1].matchAll(/^\s*([a-z_]+): "(#[0-9A-Fa-f]{6,8})",/gm)) out.push([m[1], m[2]]);
  return out;
}
const css = (name) => name.toLowerCase().replaceAll("_", "-");
const theme = (mode) =>
  [...colours(`${mode}_SURFACES`), ...colours(`${mode}_ACCENT`)]
    .map(([key, value]) => `  --${css(key)}: ${value};`)
    .join("\n");

const lines = [
  "/* Generated from crates/app/src/ui.rs by site/tools/gen-tokens.mjs. Do not edit. */",
  ":root {",
  ...[...numbers].map(([name, value]) => `  --${css(name)}: ${value}${unit(name)};`),
  "}",
  ':root, :root[data-theme="light"], .theme-light {',
  theme("LIGHT"),
  "}",
  ':root[data-theme="dark"], .theme-dark {',
  theme("DARK"),
  "}",
  "",
];
writeFileSync(join(here, "../tokens.css"), lines.join("\n"));
console.log(`tokens.css: ${numbers.size} numbers, 2 themes`);
