/* Every word on the page that is not part of the app's own window. The window
   speaks English, as the app does. Plain statements of what exists; no slogans. */
window.I18N = {
  ja: {
    title: '{name} — SNS の仕事をするためのデスクトップアプリ',
    descriptor: 'SNS の仕事をするためのデスクトップアプリ。Windows 版のベータを準備しています。',
    cue: 'スクロール',
    problem: '調べたものが、タブと、スクショと、どこかのメモに散らばる。',
    end: {
      words: ['並べる', 'クリップする', 'つなぐ', '手元に残す'],
      fixed: 'ここで、',
      slots: ['並べる。', 'クリップする。', 'つなぐ。', '手元に残す。'],
      status: 'Windows 版のベータを準備しています。'
    },
    gallery: {
      title: 'このアプリで作ったもの',
      lead: '実際の仕事で作った、投稿の下書き、リサーチのまとめ、台本、絵コンテ。',
      empty: '作例はこれから載せます',
      standIn: '仮の映像',
      items: [
        { key: 'post', tab: '投稿の下書き', cap: 'フィードで見たものをクリップして、そのメモから下書きを書く。' },
        { key: 'research', tab: 'リサーチ', cap: 'クリップとメモをリンクでつないで、1 つの調べものにまとめる。' },
        { key: 'script', tab: '台本', cap: 'クリップした引用を並べて、短い動画の台本にする。' },
        { key: 'storyboard', tab: '絵コンテ', cap: '台本をコマに割って、撮る順に並べる。' }
      ]
    },
    /* Small labels that land around each figure's copy. */
    tags: [['340px', 'タブ', '自分でログイン'], ['clips/', '.md', '上書きしない'], ['[[リンク]]', '逆リンク', 'グラフ'], ['Markdown', '手元のディスク'], ['白', '黒', '70MB']],
    closing: 'ここまでが、いま動いているものです。次は、列からのクリップと、脚本・絵コンテ。',
    footer: '{name} は仮の名前です。Instagram、X、TikTok、Threads、YouTube は各社の商標で、アプリが表示できるサイトを示すためだけに載せています。© 2026',
    figures: [
      { title: 'フィードを並べる', body: 'Instagram、X、TikTok、Threads、YouTube。1 列は 340px から。ペインの幅に入るだけ並び、入らない列はタブで切り替える。ログインも操作も自分でする。' },
      { title: '見たものをファイルにする', body: 'ブラウザの Clip を押すと、選んだ文章とページのリンクが clips/2026-12-01 タイトル.md になる。同じ名前があっても上書きしない。' },
      { title: 'メモはつながる', body: '[[メモ名]] でつなぐ。逆リンク、全文検索、グラフ。書き方は Obsidian と同じなので、同じフォルダを Obsidian でも開ける。' },
      { title: '下にあるのは、ただのフォルダ', body: 'メモもクリップも Markdown のファイル。アプリが無くなっても、フォルダは残る。' },
      { title: 'オレンジの白、オレンジの黒', body: 'View → Toggle Light or Dark Theme。アプリ本体は Rust と GPUI で、約 70MB（実測。開いた Web ページの分は別）。' }
    ],
    sample: {
      article: 'フックは最初の3秒で決まる',
      site: 'notes.example',
      lead: '短い動画の最初の 3 秒は、続きを見るかどうかを決める時間です。',
      quote: '最初の 1 文は約束。2 文目でその約束を果たさないと、人は離れる。',
      rest: 'だから 1 文目は短く、具体的に。数字か、問いか、意外な事実のどれか 1 つだけを置く。説明はそのあとでいい。',
      posts: [
        ['Studio Frame', '@frame.study', '1 枚目は完成品。手順はそのあと。'],
        ['Slow Cuts', '@slow.cuts', 'カルーセルは 1 枚に 1 つの話。'],
        ['Hook Desk', '@hookdesk', 'フックは約束です。2 文目で果たす。'],
        ['Format Lab', '@formatlab', '同じ話を、スレッド、動画、画像の 3 つで。'],
        ['Cut on Beat', '@cutonbeat', '最初の 3 秒は拍で切る。'],
        ['Two Takes', '@two.takes', 'フックは 2 回撮る。速い版と落ち着いた版。']
      ]
    }
  },
  en: {
    title: '{name} — a desktop app for doing social media work',
    descriptor: 'A desktop app for doing social media work. The Windows beta is being prepared.',
    cue: 'Scroll',
    problem: 'What you looked up ends up scattered across tabs, screenshots and a note somewhere.',
    end: {
      words: ['Line up', 'Clip', 'Link', 'Keep'],
      fixed: 'The place to ',
      slots: ['line up feeds.', 'clip what you saw.', 'link your notes.', 'keep your files.'],
      status: 'The Windows beta is being prepared.'
    },
    gallery: {
      title: 'Made with the app',
      lead: 'Drafts of posts, research write-ups, scripts and storyboards from real work.',
      empty: 'Examples will be added here',
      standIn: 'stand-in',
      items: [
        { key: 'post', tab: 'Post drafts', cap: 'Clip what you saw in a feed, then write the draft from that note.' },
        { key: 'research', tab: 'Research', cap: 'Clips and notes, linked into one piece of research.' },
        { key: 'script', tab: 'Scripts', cap: 'Line up the quotes you clipped into the script of a short video.' },
        { key: 'storyboard', tab: 'Storyboards', cap: 'Cut the script into panels and put them in shooting order.' }
      ]
    },
    tags: [['340px', 'tabs', 'your login'], ['clips/', '.md', 'never replaced'], ['[[link]]', 'backlinks', 'graph'], ['Markdown', 'your disk'], ['light', 'dark', '70 MB']],
    closing: 'That is what works today. Next: clipping straight from a column, then scripts and storyboards.',
    footer: '{name} is a provisional name. Instagram, X, TikTok, Threads and YouTube are trademarks of their owners, shown only to say which sites the app can display. © 2026',
    figures: [
      { title: 'Feeds, side by side', body: 'Instagram, X, TikTok, Threads, YouTube. A column is at least 340 px wide; as many show as fit, the rest wait in tabs. You log in and you act; the app does not post for you.' },
      { title: 'What you saw becomes a file', body: 'Clip in the browser writes the selected text and the page link to clips/2026-12-01 Title.md. An existing file is never replaced.' },
      { title: 'Notes link', body: '[[note name]] links them. Backlinks, full-text search, a graph. The syntax is Obsidian\'s, so the same folder opens there too.' },
      { title: 'Underneath, it is just a folder', body: 'Notes and clips are Markdown files. If the app goes, the folder stays.' },
      { title: 'Orange white, orange black', body: 'View → Toggle Light or Dark Theme. The app itself is Rust and GPUI and takes about 70 MB (measured; open web pages are extra).' }
    ],
    sample: {
      article: 'A hook is decided in the first 3 seconds',
      site: 'notes.example',
      lead: 'The first three seconds of a short video decide whether anyone watches the rest.',
      quote: 'The first sentence is a promise. If the second does not keep it, people leave.',
      rest: 'So keep the first sentence short and concrete: a number, a question or one surprising fact. Explain afterwards.',
      posts: [
        ['Studio Frame', '@frame.study', 'Show the finished piece first. Steps come after.'],
        ['Slow Cuts', '@slow.cuts', 'One idea per slide in a carousel.'],
        ['Hook Desk', '@hookdesk', 'A hook is a promise. Keep it in line two.'],
        ['Format Lab', '@formatlab', 'One story, three forms: thread, video, image.'],
        ['Cut on Beat', '@cutonbeat', 'Cut the first three seconds on the beat.'],
        ['Two Takes', '@two.takes', 'Shoot the hook twice: a fast take and a calm one.']
      ]
    }
  }
};
