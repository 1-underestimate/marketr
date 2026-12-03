// The tables of the page. With text selected: only the table the selection
// is in, else the one nearest it. Without: every table that holds data
// (not one laid out around other tables, not one marked as layout).

function isData(table) {
  const role = table.getAttribute('role');
  if (role === 'presentation' || role === 'none' || table.querySelector('table')) return false;
  if (table.querySelector('th, thead, caption')) return true;
  let widest = 0;
  for (const row of table.rows) widest = Math.max(widest, row.cells.length);
  return table.rows.length >= 2 && widest >= 2;
}

let found = [...document.querySelectorAll('table')].filter(
  (table) => table.rows.length && table.getClientRects().length && !hidden(table),
);
const selection = window.getSelection();
if (selection && selection.rangeCount && !selection.isCollapsed) {
  const range = selection.getRangeAt(0);
  const node = range.commonAncestorContainer;
  const el = node.nodeType === 1 ? node : node.parentElement;
  const inside = el && el.closest('table');
  if (inside) {
    found = [inside];
  } else if (found.length) {
    const at = range.getBoundingClientRect();
    let nearest = found[0];
    let gap = Infinity;
    for (const table of found) {
      const box = table.getBoundingClientRect();
      const d = Math.max(0, box.top - at.bottom, at.top - box.bottom);
      if (d < gap) {
        gap = d;
        nearest = table;
      }
    }
    found = [nearest];
  }
} else {
  found = found.filter(isData);
}
const tables = [];
for (const table of found) {
  if (cut) break;
  const rows = rowsOf(table);
  if (rows.length) tables.push({ cap: captionOf(table), r: rows });
}
return { k: KIND, t: tables, cut: cut };
