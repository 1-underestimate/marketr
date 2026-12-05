// X (x.com, twitter.com). How X's pages are built comes from the owner's X
// Score extension (content.js, MIT): X serves two web clients; the older
// one marks a post with data-testid="tweet", the newer one (x-web) uses a
// plain article with data-engagement-action buttons, inside a row that
// carries the post's address in data-href. A post's own elements are told
// from a quoted post's by the nearest `div[role="link"]` or article around
// them; the permalink is the status link around the post's time. The newer
// client writes the time only as the text of that link, with no <time>
// (seen on x.com 2026-12-04): `time` is then '' and the app takes the time
// from the post's number.

const X_POST = 'article[data-testid="tweet"], article:has([data-engagement-action])';
const X_STATUS = /^\/([A-Za-z0-9_]{1,15})\/status\/(\d{1,20})\/?$/;

// Whether `el` belongs to `post` itself, not to a post quoted in it.
function xOwn(post, el) {
  const parent = el.parentElement;
  return !!parent && parent.closest('div[role="link"], article') === post;
}

function xOwnAll(post, selector) {
  return Array.from(post.querySelectorAll(selector)).filter((el) => xOwn(post, el));
}

// [handle, status] of a path such as `/alice/status/123`, or null.
function xStatus(path) {
  const found = X_STATUS.exec(path || '');
  return found ? [found[1], found[2]] : null;
}

function xPathOf(raw) {
  try {
    return new URL(raw, location.href).pathname;
  } catch (e) {
    return '';
  }
}

// The post's own status link: around its time (older client), the row's
// data-href (newer client), else its first own status link.
function xPermalink(post) {
  for (const time of post.querySelectorAll('a[href*="/status/"] time')) {
    const link = time.closest('a');
    if (!xOwn(post, link)) continue;
    const found = xStatus(link.pathname);
    if (found) return { found: found, time: time };
  }
  const row = post.parentElement;
  if (row && row.hasAttribute('data-href')) {
    const found = xStatus(xPathOf(row.getAttribute('data-href')));
    if (found) return { found: found, time: null };
  }
  for (const link of xOwnAll(post, 'a[href*="/status/"]')) {
    const found = xStatus(link.pathname);
    if (found) return { found: found, time: null };
  }
  return null;
}

// A link in a post's text: a shortened address (t.co) is written as the
// real address X puts in the link's text (partly hidden on screen, with
// `…` where the screen cuts it); a mention or a tag as its text.
function xLinkText(a) {
  const shown = clean(a.textContent || '');
  if (/^https?:\/\/t\.co\//i.test(a.href || '')) {
    const full = shown.replace(/…$/, '').trim();
    if (webAddress(full) && /^https?:\/\//i.test(full)) return full;
  }
  return shown;
}

// The name next to a profile link to `handle`: the first own link to the
// profile that has text and is not the `@handle` itself.
function xName(scope, own, handle) {
  const wanted = `/${handle}`.toLowerCase();
  const links = own ? xOwnAll(scope, 'a[href]') : Array.from(scope.querySelectorAll('a[href]'));
  for (const a of links) {
    if (xPathOf(a.getAttribute('href')).toLowerCase() !== wanted) continue;
    const name = oneLine(textOf(a, (inner) => inner.textContent || '').text, MAX_NAME);
    if (name && !name.startsWith('@')) return name;
  }
  return '';
}

const X_SHOW_MORE = /^(show more|さらに表示|もっと見る)$/i;

function xShowMore(elements) {
  return elements.some((el) =>
    el.matches('[data-testid="tweet-text-show-more-link"]') || X_SHOW_MORE.test(oneLine(el.textContent || '', 40)));
}

// The count of one action: the exact number in its label, else the number
// shown under it; null when the page shows none.
function xCount(post, selector) {
  const [el] = xOwnAll(post, selector);
  if (!el) return null;
  const labelled = el.matches('[aria-label]') ? el : el.querySelector('[aria-label]');
  const exact = labelled ? labelNumber(labelled.getAttribute('aria-label')) : null;
  if (exact !== null) return exact;
  const shown = el.querySelector('[data-testid="app-text-transition-container"], [dir="ltr"]');
  return shown ? shownNumber(shown.textContent) : null;
}

// The quoted post inside `post`, if there is one.
function xQuote(post) {
  const holder = Array.from(post.querySelectorAll('div[role="link"], article')).find(
    (el) => el !== post && xOwn(post, el) &&
      el.querySelector('[data-testid="tweetText"], div[dir="auto"][lang], [data-testid="User-Name"], time'));
  if (!holder) return null;
  let url = '';
  let handle = '';
  for (const link of holder.querySelectorAll('a[href*="/status/"]')) {
    const found = xStatus(link.pathname);
    if (found) {
      url = `${location.origin}/${found[0]}/status/${found[1]}`;
      handle = found[0];
      break;
    }
  }
  if (!handle) {
    for (const span of holder.querySelectorAll('[data-testid="User-Name"] span, span')) {
      const found = /^@([A-Za-z0-9_]{1,15})$/.exec((span.textContent || '').trim());
      if (found) {
        handle = found[1];
        break;
      }
    }
  }
  let name = handle ? xName(holder, false, handle) : '';
  if (!name) {
    const block = holder.querySelector('[data-testid="User-Name"]');
    const first = block && block.firstElementChild;
    if (first) name = oneLine(textOf(first, (a) => a.textContent || '').text, MAX_NAME).replace(/@\w+.*$/, '').trim();
  }
  const textEl = holder.querySelector('[data-testid="tweetText"], div[dir="auto"][lang]');
  const read = textEl ? textOf(textEl, xLinkText) : { text: '', cut: false };
  const more = Array.from(holder.querySelectorAll('[data-testid="tweet-text-show-more-link"], [role="button"], button'));
  return { url: url, name: name, handle: handle, text: read.text, cut: read.cut || xShowMore(more) };
}

// Who reposted the post into the timeline, when the timeline says so.
function xRepost(post) {
  const context = post.querySelector('[data-testid="socialContext"]');
  if (!context) return null;
  const text = oneLine(context.textContent || '', MAX_NAME);
  if (!/repost|retweet|リポスト|リツイート/i.test(text)) return null;
  const link = context.closest('a[href]') || context.querySelector('a[href]');
  const path = link ? xPathOf(link.getAttribute('href')) : '';
  const handle = (/^\/([A-Za-z0-9_]{1,15})$/.exec(path) || [])[1] || '';
  const name = text
    .replace(/\s*(reposted|retweeted)$/i, '')
    .replace(/(さん)?が(リポスト|リツイート)(しました)?$/, '')
    .trim();
  return { name: name === text ? '' : name, handle: handle };
}

// What the post's own row of actions counts; null where the page shows
// none.
function xCounts(post) {
  return {
    replies: xCount(post, '[data-testid="reply"], [data-engagement-action="reply"]'),
    reposts: xCount(post, '[data-testid="retweet"], [data-testid="unretweet"], [data-engagement-action="retweet"]'),
    likes: xCount(post, '[data-testid="like"], [data-testid="unlike"], [data-engagement-action="like"]'),
    bookmarks: xCount(post, '[data-testid="bookmark"], [data-testid="removeBookmark"], [data-engagement-action="bookmark"]'),
    views: xCount(post, 'a[href*="/analytics"], [data-engagement-action="generic"]'),
  };
}

// The post's own text element.
function xTextElement(post) {
  return xOwnAll(post, '[data-testid="tweetText"], div[dir="auto"][lang]')[0] || null;
}

// The author's verified mark, as X Score looks for it on both clients.
const X_VERIFIED = '[data-testid="icon-verified"], [aria-label*="Verified"], [aria-label*="認証済み"], svg[aria-label*="認証"]';

function xVerified(post) {
  return xOwnAll(post, X_VERIFIED).length > 0;
}

function xMedia(post) {
  return xOwnAll(post, '[data-testid="tweetPhoto"], img[src*="/media/"]').length > 0;
}

function xVideo(post) {
  return xOwnAll(post, '[data-testid="videoPlayer"], [data-testid="videoComponent"], video').length > 0;
}

// The words of the label X puts in the corner of a promoted post, in
// English and Japanese, as the whole text of one element.
const X_AD_LABEL = /^(Ad|Promoted|プロモーション|広告)$/;

// Whether `post` is promoted. The older client wraps a promoted post in an
// element marked data-testid="placementTracking" (a video inside an
// ordinary post carries one too, but inside the post: only one around the
// post counts). Else the label: an element of the post itself (not of a
// post it quotes) with no element inside, outside the post's text and
// outside any link (a name is a link), whose whole text is the word. A
// post that only says "Ad" in its text is not one.
function xAd(post) {
  const around = post.parentElement;
  if (around && around.closest('[data-testid="placementTracking"]')) return true;
  for (const el of xOwnAll(post, 'span, div')) {
    if (el.firstElementChild) continue;
    const inside = el.closest('a, [data-testid="tweetText"], div[lang], button, [role="button"]');
    if (inside && post.contains(inside)) continue;
    const text = el.textContent;
    if (text && text.length <= 12 && X_AD_LABEL.test(text.trim())) return true;
  }
  return false;
}

SITES.push({
  id: 'x',
  hosts: ['x.com', 'www.x.com', 'mobile.x.com', 'twitter.com', 'www.twitter.com', 'mobile.twitter.com'],
  post: X_POST,

  // The row of actions (reply, repost, like, ...), where the button goes
  // at the end.
  bar(post) {
    const [action] = xOwnAll(post,
      '[data-testid="reply"], [data-testid="like"], [data-testid="unlike"], [data-engagement-action]');
    const bar = action && action.closest('[role="group"]');
    return bar && post.contains(bar) ? bar : null;
  },

  // `handle/status` of the post, to know it again.
  status(post) {
    const link = xPermalink(post);
    return link ? `${link.found[0].toLowerCase()}/${link.found[1]}` : '';
  },

  // What a press takes, from the post element only.
  read(post) {
    const link = xPermalink(post);
    if (!link) return null;
    const [handle, status] = link.found;
    const time = link.time || xOwnAll(post, 'time[datetime]')[0] || null;
    const textEl = xTextElement(post);
    const read = textEl ? textOf(textEl, xLinkText) : { text: '', cut: false };
    const more = xOwnAll(post, '[data-testid="tweet-text-show-more-link"], [role="button"], button');
    const images = [];
    for (const img of xOwnAll(post, 'img[src*="/media/"]')) {
      const src = webAddress(img.getAttribute('src'));
      if (src && /^https:\/\/pbs\.twimg\.com\/media\//.test(src) && !images.includes(src)) images.push(src);
      if (images.length >= MAX_IMAGES) break;
    }
    const video = xVideo(post);
    return {
      url: `${location.origin}/${handle}/status/${status}`,
      name: xName(post, true, handle),
      handle: handle,
      text: read.text,
      cut: read.cut || xShowMore(more),
      time: time ? (time.getAttribute('datetime') || '').slice(0, 40) : '',
      images: images,
      video: video,
      quote: xQuote(post),
      repost: xRepost(post),
      counts: xCounts(post),
      // What the engagement score reads besides the counts: the text's
      // length as X Score measures it (its text element's textContent),
      // pictures and the verified mark.
      chars: textEl ? (textEl.textContent || '').length : 0,
      media: xMedia(post),
      verified: xVerified(post),
    };
  },

  // Whether the post is promoted (an ad).
  ad: xAd,

  // The element of the timeline that holds the post: its cell (older
  // client), else the row around it (newer client), else the post.
  cell(post) {
    const cell = post.closest('[data-testid="cellInnerDiv"]');
    if (cell) return cell;
    const row = post.parentElement;
    return row && row.hasAttribute('data-href') ? row : post;
  },

  // What the engagement score reads of the post (see engagementScore).
  scoreInput(post) {
    const textEl = xTextElement(post);
    const counts = xCounts(post);
    return {
      chars: textEl ? (textEl.textContent || '').length : 0,
      likes: counts.likes || 0,
      replies: counts.replies || 0,
      reposts: counts.reposts || 0,
      views: counts.views || 0,
      hasMedia: xMedia(post),
      hasVideo: xVideo(post),
      isVerified: xVerified(post),
    };
  },

  // The X Score extension already shows its score in the row (its badge),
  // so the app does not add a second number.
  scored(bar) {
    return !!bar.querySelector('.x-score-badge');
  },
});
