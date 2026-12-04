# Posting with Postiz

**English** | [日本語](postiz.ja.md)

How to connect your own Postiz and hand posts to it, written for someone who has never used Postiz. What this page says about Postiz itself comes from [Postiz's documentation](https://docs.postiz.com), read on 2026-12-04. Postiz changes; where this page and Postiz's documentation disagree, Postiz's documentation is right.

[Documentation home](../README.md) · [Usage](usage.md#posting-through-your-own-postiz) · [Folders and files](files.md#posts)

> **As of this version, nobody has run Marktr against a real Postiz.** It was built from Postiz's public API documentation and checked only against a small stand-in on one computer. Go through [Try it safely first](#try-it-safely-first) before you use it for a post that matters.

## What Postiz is, and what the app does with it

[Postiz](https://postiz.com) is a service for scheduling social media posts. In its own words, it "manages all your social media accounts from one place". You connect your accounts (X, Threads, Bluesky, LinkedIn and many more) to Postiz once, and Postiz posts for you, now or at the time you set.

The app works with it like this:

1. You write the post here, in Post Draft, as always.
2. You press **Post now** or **Schedule...** and confirm what goes where and when. Only then does the app hand the post to your Postiz.
3. Postiz holds your accounts and posts it, at once or at the time you set. The app does not need to be open then.

The app never sees the passwords of your platforms; they stay with Postiz. It knows only the address of your Postiz and a key Postiz gives you, and it keeps both in Windows' Credential Manager. It never posts on its own: nothing goes to Postiz until you press one of those buttons and confirm.

## Getting a Postiz

There are two ways. Either way, you end up with the two things the app needs: the **address** of your Postiz's API and an **API key**.

### Postiz Cloud

Postiz runs it for you, at platform.postiz.com.

- There is no free plan. A new account is normally offered a 7-day trial, which asks for a payment method ([Postiz Cloud trial](https://docs.postiz.com/cloud/trial)).
- The public API, which the app uses, comes with the Standard plan and above, and works during the trial too ([Developers settings](https://docs.postiz.com/general/settings/developers)).
- The address to type in the app: `https://api.postiz.com/public/v1`

### Your own Postiz

You run Postiz yourself, on a computer or a server of yours.

- Postiz's documentation describes an official Docker Compose setup. For light use it needs at least 2 CPU cores, 2 GB of memory and 20 GB of disk; the documentation recommends 4 cores, 8 GB and 50 GB. The steps are in [Docker Compose](https://docs.postiz.com/self-host/installation/docker-compose) and [System requirements](https://docs.postiz.com/self-host/installation/system-requirements); this page does not repeat them.
- With that setup, Postiz opens in your browser at `http://localhost:4007`.
- To connect most platforms, your own Postiz needs a developer app of your own on each platform, with its keys set on your Postiz. X, for one, needs your own X developer app. See [Providers](https://docs.postiz.com/self-host/providers/overview).
- The address to type in the app: Postiz's API reference writes it as `https://<your domain>/api/public/v1`, where `<your domain>` is your Postiz's own. On the Docker Compose setup above, on this computer, the official compose file gives Postiz's backend the address `http://localhost:4007/api`, so try `http://localhost:4007/api/public/v1`. On another setup, start from the backend address your Postiz was given (`NEXT_PUBLIC_BACKEND_URL`, see the [configuration reference](https://docs.postiz.com/self-host/configuration/reference)) and add `/public/v1`. Either way, connect and press **Test connection**: it tells you at once whether the address answers. Nobody has checked these addresses against a real Postiz yet.

### Your API key

In Postiz, open **Settings**, then **Developers**: the key is under **Your API key** ([Developers settings](https://docs.postiz.com/general/settings/developers)).

- Keep the key like a password. With it, anyone can post to your accounts through your Postiz.
- Keys do not expire. If one leaks, rotate it in Postiz (its documentation calls this the only fix) and give the app the new one.

### Your channels

Postiz calls a connected account a **channel**. Connect yours in Postiz before you connect the app: in Postiz, **Calendar**, then **Add Channel** in the left sidebar ([Connecting channels](https://docs.postiz.com/general/channels/connect)).

## Connecting the app

1. Open **Settings** (the gear in the title bar, or <kbd>Ctrl</kbd>+<kbd>,</kbd>) and find the **Posting** group.
2. **Postiz address**: the address from above. The app takes `https://` for any Postiz, and `http://` only for one on this computer (`localhost`).
3. **API key**: paste the key. The field does not show it.
4. Press **Connect...**. The first time, the app says what connecting means ("Connect to Postiz?"); press **Connect** to go on. The key's status becomes `Set`, and the app says "Saved. Test the connection to list your channels."
5. Press **Test connection**. It should say "Connected. 2 channels found:" (or however many you have) and list them, such as `X: Your Name (@you)`.

The address and the key are kept in Windows' Credential Manager, as a credential named `Marktr Postiz`, and nowhere else: not in a file, not in the saved layout, not in the Log. A run started with `--fresh` keeps them in memory only, for that run.

Once connected, the button is **Save**: type a new address, and a new key if it changed, and press it. With the key field left empty, the saved key stays and only the address changes.

## Try it safely first

Do this once, in this order, before you send anything that matters. Use a post that does no harm if it does go out.

1. Connect, and press **Test connection** (above). Your channels should be listed.
2. Take a post for **one** platform only (X, for example). Press **Schedule...**, choose a day far in the future (next month) and confirm. Then open Postiz's own calendar and check that the post is there, at that time, with that text, on that account.
3. Back in the app, press **Refresh** in the post's Postiz row. It should say `waiting for its time`.
4. Press **Unschedule** and confirm. Check in Postiz that the post is gone.
5. Only then use **Post now**.

## Using it

### The Postiz row of a post

While the app is connected, each post in Post Draft has a row headed **Postiz**, above the buttons for posting by hand. Without a connection the row is not there, and Post Draft works as before.

- At first the row says "Your channels are not listed yet." Press **Load channels**, or Test connection in Settings. The app asks Postiz nothing at start-up or in the background.
- Then it shows a chip for each of the post's platforms, with the channel it goes to (`X: Your Name (@you)`), and the buttons **Post now** and **Schedule...**.
- A post with no title and no text yet says "Give the post a title or a text; then it can go to Postiz."

### Which channel each platform uses

- **X, Instagram, TikTok, Threads, YouTube** (the platforms switched on in the post): the first channel of that platform in Postiz, by name. With several accounts on one platform, click its chip to step to the next.
- **A platform with no channel in Postiz**: nothing goes there; its chip says `no channel in Postiz`.
- **Bluesky, LinkedIn, Mastodon and the other platforms the app does not know**: their channels show as extra chips. Click one to send this post there too; click again to leave it out.
- **A channel switched off in Postiz** is never used.

### Post now

Press **Post now**. A confirmation lists what will happen, and its button says what it does ("Post to 2 channels now"). Press it, and the post goes to Postiz, which posts it. The row then lists each channel: `X: sent`, or why Postiz refused it.

### Schedule...

Press **Schedule...**, choose the day, type the time on your own clock (`10:00`, `21:30`) and press **Continue**. A time already past is refused ("That time has passed. Choose a later one."). The same confirmation follows, with a button such as "Schedule for Dec 15, 12:00". Postiz posts it at that time; the app does not need to be open.

If Settings → Posts → "Posts need approval before they go out" is on, Post now and Schedule... ask first unless the post is Ready.

### What the confirmation lists

- Each channel, with the length of its text against the platform's limit (`123 / 280 characters`), and what the app set for it. For X that is `Replies: everyone`, which Postiz requires.
- "Things to look at before it goes out", when Before it goes out found something in the post.
- **When**: now, or the time on your clock.
- **Not included**: what does not go, and why (see [What does not go yet](#what-does-not-go-yet)).

Nothing is sent until you press the button. Cancel, or <kbd>Esc</kbd>, changes nothing.

### After it went

Only what Postiz accepted is written into the post's file: its status becomes `posted` or `scheduled`, and `scheduled:` (when) and `postiz:` (the ids Postiz gave it) are added ([Folders and files](files.md#posts)). The row then says "Scheduled for Dec 15, 12:00 on 1 channel", or "Went to Postiz for ...".

- **Refresh** asks Postiz how it went, channel by channel: `out`, `waiting for its time`, `refused by the platform` with the platform's reason, or `not in Postiz any more (deleted there?)`. When every channel is out, the post becomes posted.
- **Unschedule**, on a scheduled post, asks first, then deletes the post in Postiz. The post here is Ready again.
- A post that went out before asks "Send this post again?" before it goes again. A scheduled post is not sent again: unschedule it, or move it.

### The clock on the Calendar

In Content Calendar, a post scheduled in Postiz has a small clock on its chip. To move it, drag the chip to another day: the app asks "Move it in Postiz too?", then moves it both in Postiz and here (the same time of day, on the new day), or moves nothing. To take its day away, unschedule it first.

## What does not go yet

In this version:

- **A post's files.** Pictures and videos do not go through Postiz. The confirmation lists them under **Not included**: "Files: 1 file is not sent through Postiz yet; add them there, or post this one by hand".
- **First replies.** "First reply on X: not sent through Postiz yet; copy it under the post once it is up".
- **Platforms that need a picture or a video.** Instagram, TikTok and YouTube take no post without one, and no file goes yet, so they are not sent to; their chips say `needs a picture or a video`.
- **Platforms that need options set in Postiz** are not sent to; their chips say `needs options set in Postiz`. Instagram (post or story), TikTok (who can watch, and duets, stitches and comments) and YouTube (who can see it) need them too, and so do Reddit and Lemmy (the community and a title), Pinterest (the board), Discord and Slack (the channel) and some others.
- **The post's own date field does not move a scheduled post in Postiz.** Change the day there and the post shows the new day, while Postiz still posts it at the old time. Move a scheduled post on the Calendar instead.

## When something fails

What the app says, and what to check. The Log (<kbd>Ctrl</kbd>+<kbd>J</kbd>, the Log tab) keeps each of these with the post's name.

- **"The address starts with https:// (or http:// for a Postiz on this computer)."** or **"Use https:// for a Postiz on another computer. Only localhost may use http://."** Write the address in full, starting with `https://` (`http://` only for `localhost`).
- **"Could not reach Postiz: … Check the address and your connection."** The address is wrong, or Postiz is not running (your own: does it open in the browser?), or this computer is offline.
- **"Postiz has no such thing here (404). Check that the address ends where the API is …"** The address must end with `/public/v1` on the cloud and with `/api/public/v1` on your own Postiz.
- **"Postiz answered with a redirect to …, which the app does not follow."** Use the address it names, if it is yours (often `https://` where you typed `http://`, or another host name).
- **"Postiz's answer could not be read: … Check the address."** The address leads to a web page, not to Postiz's API.
- **"Postiz did not accept the key (401)."** Copy the key again from Postiz (Settings → Developers) and save it. After a rotation, only the new key works.
- **"Postiz refused: this key may not do that (403)."** On Postiz Cloud, the public API needs the Standard plan or above.
- **"Connected, but Postiz has no channels. Connect your accounts in Postiz first."** In Postiz, Calendar → Add Channel. A channel switched off in Postiz is listed as `(disabled in Postiz)` and never used.
- **"Nothing to send: no channel takes this post."** The lines under it say why for each platform: no channel in Postiz, a picture or a video needed, options needed.
- **"Postiz allows 30 requests an hour; next one at 14:05."** Wait until then (see below).
- **"This needs 34 requests and Postiz allows 30 an hour. Send to fewer channels at a time."** Leave some channels out, and send the post again later to the rest.
- **"Postiz says too many requests this hour (429). Try again later."** Postiz counted more than the app did; another tool may be using the same key. Wait an hour.
- **"X: Your Name refused. …"** and **"Postiz refused X; the rest went. The post says why."** Postiz turned that channel down; the reason in the row is Postiz's own. The other channels went.
- **"X: Your Name: refused by the platform. …"** (after Refresh) Postiz took the post, but the platform did not. Read the reason, and put it right in Postiz or on the platform.
- **"Postiz had a problem (500). Try again in a while."** A fault on Postiz's side.

### The hourly limit, and why the app counts 30

Postiz limits how many requests it takes in an hour. Its documentation gives two figures: 90 an hour for creating posts (100 on the cloud), on the API's overview page, and "30 requests per hour" on the pages of each request; the official Docker Compose setup sets the limit to 30. The app counts every request it makes against 30 an hour, the lowest figure, so it never sends one that Postiz would turn away:

- Test connection, Load channels, Refresh: 1 each.
- Post now and Schedule...: 1 for each channel.
- Unschedule: 1 for each channel the post went to.
- Moving a scheduled post on the Calendar: 2 for each channel, and 1 or 2 more to read it first.

When the 30 are used, the app says when the next request can go and sends nothing until then. The count starts again when the app starts.

## Removing the connection

- **In the app**: Settings → Posting → **Remove**, beside the key's status. The address and the key are deleted from Windows' Credential Manager, and the Postiz rows leave the posts.
- **In Windows**: Credential Manager → Windows Credentials → the generic credential `Marktr Postiz`. Removing it there does the same.
- **In Postiz**: rotate the key (Settings → Developers), so the old key works nowhere any more.

Posts that went through Postiz keep `scheduled:` and `postiz:` in their files. A post still scheduled in Postiz goes out all the same: if it should not, unschedule it before you remove the connection.
