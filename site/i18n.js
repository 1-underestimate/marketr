/* All copy on the page, in Japanese (default) and English.
   {name} is replaced with BRAND.name from brand.js.
   Keys used with data-i18n-html may contain markup; everything else is plain text. */
window.I18N = {
  ja: {
    meta: {
      title: '{name}: SNS の仕事のための、ローカル優先のワークスペース',
      description: 'フィード、クリップ、メモをひとつのネイティブアプリに。ファイルはすべて、あなたのディスクに残ります。'
    },
    nav: {
      skip: '本文へ移動',
      home: '{name} のトップへ',
      demo: 'デモ',
      features: 'できること',
      principles: '考え方',
      showcase: '画面',
      roadmap: 'ロードマップ',
      beta: 'Windows ベータ準備中',
      theme: 'テーマを切り替える',
      lang: '言語を切り替える',
      menu: 'セクション'
    },
    hero: {
      eyebrow: 'LOCAL-FIRST · NATIVE · WINDOWS BETA',
      title: '見る。<wbr>残す。<wbr><span class="key">つくる。</span><br>ひとつの画面で。',
      sub: 'SNS の仕事のフィード、クリップ、メモを、ひとつのネイティブアプリに。絵コンテは次に。<br>ファイルはすべて、あなたのディスクに残ります。',
      ctaDemo: 'デモを試す',
      ctaFeatures: 'できること',
      sceneLabel: 'ボードの上に、フィードの列、クリップ、メモ、絵コンテ、グラフが並ぶ立体のイラスト',
      scroll: 'スクロール'
    },
    demo: {
      eyebrow: 'TRY IT',
      title: '触って確かめる。',
      note: 'データはすべてサンプルです。保存はこのページの中だけで、どこにも送りません。',
      auto: 'サンプルの操作を再生中。ウィンドウに触れると止まります。',
      sample: 'サンプル',
      files: 'Files',
      clip: 'Clip',
      clipped: '保存済み',
      saved: '保存しました',
      preview: 'Preview',
      source: 'Source',
      graph: 'Graph',
      linkedFrom: 'Linked from',
      panes: '{n} panes',
      emptyNotes: 'ファイルツリーでメモを開くと、ここに出ます。',
      storyNext: '次のバージョン',
      storyTitle: 'Storyboard',
      storySub: '絵コンテのビューは次のバージョンで作ります。いまは枠だけです。',
      browserTitle: 'Hook patterns',
      browserClipHint: 'Clip でこのページを clips/ に保存',
      mediaHint: 'アプリでは Preview のペインで再生します。',
      allClipped: 'サンプルの投稿はすべて保存しました。'
    },
    features: {
      eyebrow: 'WHAT IT DOES',
      title: '道具は、手の届くところに。',
      t1: { title: 'フィードを横に並べる', body: 'Instagram、X、TikTok、Threads、YouTube を列にして、ひとつのペインで同時に見ます。ログインも操作も自分の手で。' },
      t2: { title: '見たものが、ファイルになる', body: 'Clip で、選んだ文章とページへのリンクが clips/ に Markdown のメモとして残ります。' },
      t3: { title: 'メモがつながる', body: '[[リンク]]、逆リンク、全文検索、グラフ。Obsidian と同じ書き方です。' },
      t4: { title: '動画も音声も PDF も、その場で', body: 'ファイルツリーから開いて、ペインの中で再生・表示します。' },
      t5: { title: 'ネイティブで、軽い', caption: 'アプリ本体の実測値。Web ページの分は含みません。' },
      t6: { title: '投稿はしません', body: '投稿するのは人です。アプリは、その準備を速くします。' }
    },
    principles: {
      eyebrow: 'HOW WE THINK',
      line: '人の手でつくる。',
      p1: { title: 'ローカルファースト', body: 'ファイルはあなたのもの。ふつうの Markdown なので、同じフォルダを Obsidian でもそのまま開けます。' },
      p2: { title: '人が主役', body: 'AI が手伝うことはあっても、つくることの代わりはしません。自動で投稿されるものはありません。' },
      p3: { title: 'ファイルが正', body: '囲い込みはありません。アプリがなくなっても、仕事は残ります。' }
    },
    showcase: {
      eyebrow: 'THE REAL APP',
      title: 'いまの画面。',
      sub: 'Windows 版 v0.3 の実際の画面です。テーマはオレンジの白と、オレンジの黒。',
      light: 'オレンジの白',
      dark: 'オレンジの黒',
      alt: '{name} の画面。メモ、ブラウザ、ログのペインを開いたところ',
      phone: 'スマホの画面: 準備中',
      phoneAlt: '{name} のスマホの画面'
    },
    film: {
      eyebrow: 'FILM',
      title: '動いているところを。',
      coming: 'ローンチ映像: 準備中'
    },
    roadmap: {
      eyebrow: 'ROADMAP',
      title: 'いま、次、その先。',
      now: 'Now',
      next: 'Next',
      later: 'Later',
      nowItems: ['SNS のフィードの列', 'タブのあるブラウザ', 'メモとして保存するクリップ', '検索とグラフのある、つながるメモ', '動画・音声・PDF のプレビュー', 'オレンジの 2 つのテーマ'],
      nextItems: ['フィードの列から直接クリップ', '脚本と絵コンテ', 'ホーム画面'],
      laterItems: ['ホワイトボード', 'Mac 版']
    },
    closing: {
      title: '見る。<wbr>残す。<wbr><span class="key">つくる。</span><wbr>ひとつの画面で。',
      cta: 'デモをもう一度'
    },
    footer: {
      name: '{name} は仮の名前です。',
      marks: 'Instagram、X、TikTok、Threads、YouTube は各社の商標です。アプリが表示できるサイトを示すためだけに名前を挙げています。',
      copy: '© 2026 {name}'
    },
    data: {
      posts: [
        { id: 'p1', net: 'ig', name: 'Studio Frame', handle: '@frame.study', media: true, topic: 'Hooks', title: '完成品から見せる', text: '1 枚目は完成品。手順はそのあと。保存が増えたのは、最初のフレームを結果にした週からでした。' },
        { id: 'p2', net: 'ig', name: 'Slow Cuts', handle: '@slow.cuts', media: false, topic: 'Formats', title: 'カルーセルは 1 枚に 1 つ', text: 'カルーセルは 1 枚に 1 つの話。最後の 1 枚で、問いを 1 つだけ投げる。' },
        { id: 'p3', net: 'ig', name: 'Northlight', handle: '@northlight.co', media: false, topic: 'Formats', title: '字幕は 2 行まで', text: '字幕は焼き込みで 2 行まで。1 行は短く。音を消して見る人のほうが多い。' },
        { id: 'p4', net: 'x', name: 'Hook Desk', handle: '@hookdesk', media: false, topic: 'Hooks', title: 'フックは約束', text: 'フックは約束です。2 文目でその約束を果たさないと、人は離れます。' },
        { id: 'p5', net: 'x', name: 'Format Lab', handle: '@formatlab', media: false, topic: 'Formats', title: '同じ話を 3 つの形で', text: '同じ話を、スレッド、20 秒の動画、1 枚の画像の 3 つで。いちばん早く作れたものから出す。' },
        { id: 'p6', net: 'x', name: 'Dayparts', handle: '@dayparts', media: false, topic: 'Timing', title: '時間で変わるのは誰が見るか', text: '投稿を 9:00 から 7:40 に動かして 1 か月。返信は増え、届く数は同じ。時間で変わるのは、数より誰が見るか。' },
        { id: 'p7', net: 'tt', name: 'Cut on Beat', handle: '@cutonbeat', media: true, topic: 'Hooks', title: '最初の 3 秒は拍で切る', text: '最初の 3 秒は拍で切る。そのあとは、間を置く。' },
        { id: 'p8', net: 'tt', name: 'Two Takes', handle: '@two.takes', media: true, topic: 'Hooks', title: 'フックは 2 回撮る', text: 'フックは 2 回撮る。落ち着いた版と、速い版。出すのは落ち着いた版。' },
        { id: 'p9', net: 'tt', name: 'Late Post', handle: '@latepost', media: false, topic: 'Timing', title: '夜遅くの投稿', text: '夜遅くの投稿が効くのは、ひとりで見る前提の動画のとき。' }
      ],
      notes: {
        'Hooks': '最初の 1 秒で、何が得られるかを見せる。\n- 完成品から見せる\n- 約束は 2 文目で果たす\nつながり: [[Formats]]、[[Script draft]]',
        'Formats': '同じ話を、形を変えて出す。\n- カルーセル\n- 20 秒の縦動画\n- 1 枚の画像\nつながり: [[Hooks]]、[[Launch plan]]',
        'Timing': '時間を変えると、見る人が変わる。\n- 朝: 返信が多い\n- 夜: ひとりで見る動画\nつながり: [[Launch plan]]',
        'Script draft': '20 秒の縦動画の下書き。\n- 0–2 秒: 完成品のカット\n- 2–12 秒: 手順を 3 つ\n- 12–20 秒: 問いを 1 つ\nつながり: [[Hooks]]',
        'Launch plan': 'いつ、どの形で出すか。\n- 月曜の朝にスレッド\n- 水曜の夜に縦動画\nつながり: [[Timing]]、[[Formats]]'
      },
      page: {
        url: 'https://example.com/hook-patterns',
        title: 'Hook patterns',
        h: 'フックの型を 5 つ',
        p1: '最初の 1 秒で見せるのは、結果か、問いか、意外な数字のどれか。',
        quote: '結果を先に見せると、人は手順を最後まで見る。',
        p2: '型を決めてから撮ると、撮り直しが減ります。'
      },
      story: ['Panel 1', 'Panel 2', 'Panel 3', 'Panel 4', 'Panel 5', 'Panel 6']
    }
  },

  en: {
    meta: {
      title: '{name}: a local-first workspace for social media work',
      description: 'The feeds, the clips and the notes in one native app. Every file stays on your disk.'
    },
    nav: {
      skip: 'Skip to content',
      home: '{name} home',
      demo: 'Demo',
      features: 'Features',
      principles: 'Principles',
      showcase: 'Screens',
      roadmap: 'Roadmap',
      beta: 'Windows beta in preparation',
      theme: 'Switch theme',
      lang: 'Switch language',
      menu: 'Sections'
    },
    hero: {
      eyebrow: 'LOCAL-FIRST · NATIVE · WINDOWS BETA',
      title: 'See it. Keep it. <span class="key">Make it.</span><br>In one window.',
      sub: 'The feeds, the clips and the notes of social media work in one native app, with the storyboard next.<br>Every file stays on your disk.',
      ctaDemo: 'Try the demo',
      ctaFeatures: 'What it does',
      sceneLabel: 'A 3D illustration: feed columns, a clip, a note, a storyboard and a graph landing on a board',
      scroll: 'Scroll'
    },
    demo: {
      eyebrow: 'TRY IT',
      title: 'Try it.',
      note: 'All data here is sample data. It stays in this page and is sent nowhere.',
      auto: 'Playing a sample run. Touch the window to take over.',
      sample: 'Sample',
      files: 'Files',
      clip: 'Clip',
      clipped: 'Clipped',
      saved: 'Saved',
      preview: 'Preview',
      source: 'Source',
      graph: 'Graph',
      linkedFrom: 'Linked from',
      panes: '{n} panes',
      emptyNotes: 'Open a note from the file tree and it shows here.',
      storyNext: 'Next version',
      storyTitle: 'Storyboard',
      storySub: 'The storyboard view comes in the next version. For now it is a frame.',
      browserTitle: 'Hook patterns',
      browserClipHint: 'Clip saves this page to clips/',
      mediaHint: 'In the app this plays in a Preview pane.',
      allClipped: 'Every sample post is clipped.'
    },
    features: {
      eyebrow: 'WHAT IT DOES',
      title: 'The tools, within reach.',
      t1: { title: 'Feeds, side by side', body: 'Instagram, X, TikTok, Threads and YouTube as columns in one pane. You sign in and scroll yourself.' },
      t2: { title: 'What you see becomes a file', body: 'Clip saves the selected text and a link to the page as a Markdown note in clips/.' },
      t3: { title: 'Notes that link', body: '[[Links]], backlinks, full-text search and a graph, written the way Obsidian writes them.' },
      t4: { title: 'Video, audio and PDF, in place', body: 'Open them from the file tree and they play inside a pane.' },
      t5: { title: 'Native and light', caption: 'The app itself, measured. Web pages not counted.' },
      t6: { title: 'It does not post for you', body: 'People post. The app makes the preparation fast.' }
    },
    principles: {
      eyebrow: 'HOW WE THINK',
      line: 'Made by hand.',
      p1: { title: 'Local first', body: 'Your files, in plain Markdown. The same folder opens in Obsidian too.' },
      p2: { title: 'People lead', body: 'AI may help; it does not replace the making. Nothing is posted automatically.' },
      p3: { title: 'Files are the truth', body: 'No lock-in. The app can go and the work stays.' }
    },
    showcase: {
      eyebrow: 'THE REAL APP',
      title: 'As it looks today.',
      sub: 'Real screens from the Windows build, v0.3. Two themes: orange white and orange black.',
      light: 'Orange white',
      dark: 'Orange black',
      alt: 'The {name} window with notes, a browser and the log open',
      phone: 'Phone screens: coming',
      phoneAlt: '{name} on a phone'
    },
    film: {
      eyebrow: 'FILM',
      title: 'See it move.',
      coming: 'Launch film: coming'
    },
    roadmap: {
      eyebrow: 'ROADMAP',
      title: 'Now, next, later.',
      now: 'Now',
      next: 'Next',
      later: 'Later',
      nowItems: ['Feed columns for social sites', 'A browser with tabs', 'Clips saved as notes', 'Linked notes with search and a graph', 'Video, audio and PDF preview', 'Two orange themes'],
      nextItems: ['Clipping straight from a feed column', 'Scripts and storyboards', 'A home screen'],
      laterItems: ['Whiteboard', 'Mac']
    },
    closing: {
      title: 'See it. Keep it. <span class="key">Make it.</span> In one window.',
      cta: 'Try the demo again'
    },
    footer: {
      name: '{name} is a provisional name.',
      marks: 'Instagram, X, TikTok, Threads and YouTube are trademarks of their owners and are named only to say which sites the app can show.',
      copy: '© 2026 {name}'
    },
    data: {
      posts: [
        { id: 'p1', net: 'ig', name: 'Studio Frame', handle: '@frame.study', media: true, topic: 'Hooks', title: 'Open on the result', text: 'Open on the finished shot, then show the steps. Saves went up the week the first frame became the result.' },
        { id: 'p2', net: 'ig', name: 'Slow Cuts', handle: '@slow.cuts', media: false, topic: 'Formats', title: 'One idea per slide', text: 'Carousels: one idea per slide. The last slide asks exactly one question.' },
        { id: 'p3', net: 'ig', name: 'Northlight', handle: '@northlight.co', media: false, topic: 'Formats', title: 'Subtitles, two lines max', text: 'Burn the subtitles in, two lines at most. Most people watch with the sound off.' },
        { id: 'p4', net: 'x', name: 'Hook Desk', handle: '@hookdesk', media: false, topic: 'Hooks', title: 'A hook is a promise', text: 'A hook is a promise. If the second sentence does not keep it, people leave.' },
        { id: 'p5', net: 'x', name: 'Format Lab', handle: '@formatlab', media: false, topic: 'Formats', title: 'One idea, three formats', text: 'Same idea, three formats: a thread, a 20 s clip, one image. Post the one that was quickest to make first.' },
        { id: 'p6', net: 'x', name: 'Dayparts', handle: '@dayparts', media: false, topic: 'Timing', title: 'Timing changes who', text: 'We moved posts from 9:00 to 7:40 for a month. Replies went up, reach stayed flat. Timing changes who sees it more than how many.' },
        { id: 'p7', net: 'tt', name: 'Cut on Beat', handle: '@cutonbeat', media: true, topic: 'Hooks', title: 'Cut on the beat', text: 'Cut on the beat for the first three seconds. Then let it breathe.' },
        { id: 'p8', net: 'tt', name: 'Two Takes', handle: '@two.takes', media: true, topic: 'Hooks', title: 'Film the hook twice', text: 'Film the hook twice: once calm, once fast. Post the calm one.' },
        { id: 'p9', net: 'tt', name: 'Late Post', handle: '@latepost', media: false, topic: 'Timing', title: 'Late-night posts', text: 'Late-night posts work when the video is meant to be watched alone.' }
      ],
      notes: {
        'Hooks': 'Show what people get in the first second.\n- Open on the result\n- Keep the promise in sentence two\nLinks: [[Formats]], [[Script draft]]',
        'Formats': 'Say the same thing in different shapes.\n- Carousel\n- 20 s vertical clip\n- One image\nLinks: [[Hooks]], [[Launch plan]]',
        'Timing': 'Change the time and you change who watches.\n- Mornings: more replies\n- Nights: videos watched alone\nLinks: [[Launch plan]]',
        'Script draft': 'Draft for a 20 s vertical clip.\n- 0–2 s: the finished shot\n- 2–12 s: three steps\n- 12–20 s: one question\nLinks: [[Hooks]]',
        'Launch plan': 'When, and in which shape.\n- Monday morning: a thread\n- Wednesday night: a vertical clip\nLinks: [[Timing]], [[Formats]]'
      },
      page: {
        url: 'https://example.com/hook-patterns',
        title: 'Hook patterns',
        h: 'Five hook patterns',
        p1: 'In the first second, show a result, a question or a surprising number.',
        quote: 'Show the result first and people watch the steps to the end.',
        p2: 'Pick the pattern before you film and you film fewer retakes.'
      },
      story: ['Panel 1', 'Panel 2', 'Panel 3', 'Panel 4', 'Panel 5', 'Panel 6']
    }
  }
};
