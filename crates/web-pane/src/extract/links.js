// Every visible link of the page to a web address, in page order, each
// address once (with the first text it had). Links to a place in this same
// page are left out.

const here = (() => {
  try {
    const url = new URL(location.href);
    url.hash = '';
    return url.href;
  } catch (e) {
    return '';
  }
})();
const links = [];
const seen = new Map();
for (const a of document.querySelectorAll('a[href]')) {
  const href = address(a);
  if (!href) continue;
  const bare = href.split('#')[0];
  if (bare === here && href !== bare) continue;
  if (!a.getClientRects().length || hidden(a)) continue;
  const text = linkText(a);
  const known = seen.get(href);
  if (known !== undefined) {
    if (!links[known][0] && text) links[known][0] = text;
    continue;
  }
  const link = [text, href];
  if (!fits(link)) break;
  seen.set(href, links.length);
  links.push(link);
}
return { k: KIND, l: links, cut: cut };
