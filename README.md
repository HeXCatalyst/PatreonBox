# PatreonBOX

**[English](README.md) | [中文](README.zh.md)**

A local-first desktop app for archiving, browsing, and reading your [Patreon](https://www.patreon.com) content — privately, offline, forever.

![Workbench layout: icon rail, reading canvas, and filmstrip dock](screenshots/workbench.jpg)

<sub>Screens throughout this README use the built-in **Demo Mode** with sample content — no real account required.</sub>

---

## Features

**Reading & browsing**

- **Two layouts** — classic three panes (sidebar / post list / reading view), or **Workbench** (icon rail + reading canvas + filmstrip dock)
- **Zen reading mode** — hide the surrounding chrome and keep just the text
- **Timeline** — open All activity in Workbench to browse the 300 most recent synced posts across creators
- **Command palette** — press ⌘K or Ctrl+K to jump to a creator, switch views, or run common actions
- **Media wall** — browse a creator’s downloaded images, videos, and audio, filter by type, and load more as you scroll
- **Time scrubber** — jump to any month in the media wall
- **Post comments** — fetched and cached locally, with nested replies, an author badge, and links to commenters' profiles
- **Favourites** — view starred posts and media together and filter favourite media by creator
- **Full-text search** — SQLite FTS5 search over post titles and content across creators

**Syncing & downloads**

- **Subscriptions and posts** — refresh your subscriptions, then sync posts for individual creators
- **Sync modes** — Normal saves post content and attachment details. Full also queues eligible files for download
- **Incremental sync** — with **New posts only** enabled, syncing stops early when a whole page is already in your library
- **Pause and resume** — pause a post sync in Classic and pick up from the saved checkpoint
- **Global download queue** — one place to pause, resume, cancel, and retry every download
- **Resumable downloads** — resume a paused transfer in the same session when the server supports partial downloads
- **Throughput monitor** — live network and disk-write chart, plus per-file speed and ETA
- **Concurrency and retries** — set separate limits for downloads and comment fetching (1–10 each) and choose how often to retry temporary download failures
- **Sync history** — review the outcome of each sync
- **Notifications** — click the bell to review sync, comment, and download errors and jump to the relevant creator or the downloads page

**Library management**

- **Library backup and restore** — save posts, comments, favourites, preferences, and original media in a separate folder, with a preview and file verification before restoring
- **Rollback** — keep your previous library and media available so you can switch back
- **Storage migration** — move media to an empty folder and remove the original files after verification

**Appearance & other**

- **Colour themes** — choose Default or Nightwolf, or enable Developer Mode for Reading Room, Dhole, and Azure Fox
- **Dark/light/system theme** — respects your OS preference
- **Bilingual UI** — switch between 中文 and English
- **Pinned creators** — drag-to-reorder your most-visited creators
- **Proxy support** — auto-detect the system proxy, set one manually, or turn it off
- **Demo mode** — explore the interface with bundled sample content, no login required
- **Fully local** — no cloud, no tracking, no credentials stored

---

## User Guide

### First Launch

On first launch, the app opens **Settings → Account**. If you already have a backup, you can restore it from **Settings → Backup and restore** before signing in.

1. **Log in to Patreon** — click **Log in to Patreon** in Settings → Account. A window opens where you sign in to Patreon; the app detects a successful login automatically and closes it.

2. **Sync your subscriptions** — click **Sync Subscriptions** at the top left to fetch your list of creators.

3. **Select a creator** — choose a creator on the left or press ⌘K / Ctrl+K to search by name.

4. **Sync posts** — in Workbench, choose a mode in the toolbar and click **Sync**. In Classic, use ▾ to pick a mode, then click the mode name to start syncing.
   - **Normal** saves the post text and attachment details. Click **Download** later to fetch the files.
   - **Full** also queues eligible images, audio, videos, and other attachments for download.

   For routine updates, select **New posts only**. If a page contains both new and previously synced posts, the app keeps going until it reaches a page of previously synced posts, the post limit, or the end of the feed.

5. **Read a post** — choose a post from the filmstrip at the bottom of Workbench or from the post list in Classic.

> A small scraper window appears while syncing, parked in the corner of your screen and nearly transparent. It has to stay visible: macOS suspends rendering for a fully hidden window, so Patreon's page would never fire the requests the scraper reads. If a sync stalls — Patreon asking you to log in again, say — the window grows and comes forward so you can deal with it.

---

### Sync Controls

| Control | Description |
|---------|-------------|
| **Max posts** | Limit how many posts to sync. With a limit of 10, both automatic and manual downloads cover only the creator’s 10 newest posts in your library |
| **New posts only** | Stop paging early when every post on a page has already been synced |
| **Mode** | Switch between Normal and Full |
| **Pause / Resume** (Classic) | Pause a post sync and resume from the saved checkpoint |
| **Resync / Cancel** (Classic) | Resync discards the checkpoint and starts over. Cancel stops the sync and clears the checkpoint |
| **Download** (**Assets** in Classic) | Queue pending files of the types selected in **Settings → Sync**. Videos count as attachments |

**Comment backfill** — After a sync, the app checks the creator’s posts for comments. It skips posts it has already checked, including those with no comments. Click **Refresh** below a post to update its comments. Press ⌘K / Ctrl+K for two batch options.

- **Fetch all comments for this creator** — select a creator first, then refresh comments on all their posts, including cached comments.
- **Fetch comments for all posts (missing only)** — fetch comments for unchecked posts across the library.

---

### Layouts: Classic and Workbench

Switch layouts in **Settings → Appearance**.

- **Classic 3-pane** — sidebar (creators), post list, reading view.
- **Workbench** — a slim icon rail, a large reading canvas, and a filmstrip dock along the bottom for paging through posts (scroll it horizontally with the mouse wheel, or use ← →).

In Workbench, click **Zen** at the top right of the reading view or press F to hide the surrounding controls.

![Appearance settings: theme, colour theme, and layout](screenshots/appearance.jpg)

---

### Downloads

Open the downloads page from the sidebar to manage everything in one place.

- **Throughput monitor** — expand or collapse the chart at the top to compare download and disk write speeds.
- **Per file** — live speed, bytes done / total, and estimated time left.
- **Pause / Resume** — pausing keeps the partial file. Resume before closing the app to continue from where you left off. If the server doesn’t support partial downloads, the transfer starts over.
- **Cancel** — discard the partial file for that download.
- **Retry** — retry failed tasks individually or in bulk, even after restarting the app. If you see “File saved, library registration failed”, retrying only registers the existing file in your library.

> If an expired download link causes a 403 error, the app won’t retry automatically. Clear **New posts only**, raise the post limit to include the affected post, then sync again before retrying the download.

---

### Favourites

- **Star a post** — click the star in the reading view or the **☆** next to a post in Classic.
- **Favourite media** — hover over an image, video, or audio item on the media wall and click the star in the top right corner.
- **Favourites page** — open it from the sidebar and switch between Media and Posts. In Media, filter by creator, sort by date favourited, publication date, name, or size, and adjust thumbnail size.

---

### Creators Sidebar (Classic)

| Feature | How |
|---------|-----|
| **Filter tabs** | All / Free / Paid / Unsub'd — filter by subscription type |
| **Search creators** | Type in the search box to filter by name |
| **Pin a creator** | Right-click → Pin; pinned creators appear at the top with a drag handle |
| **Reorder pinned** | Drag the ⠿ grip handle to reorder pinned creators |
| **Unpin** | Right-click a pinned creator → Unpin |
| **All Creators** | Select to show posts from every creator |

---

### Reading View

- **Images** — downloaded images render inline in a justified gallery. Use the small/large slider to change density, and click any image to open the lightbox.
- **Lightbox** — zoom (the wheel zooms toward the cursor), pan, and navigate with arrow keys or on-screen buttons; save to your Downloads folder with the save button. Videos play inline and can go full-screen.
- **Comments** — shown below the post, with nested replies and an **Author** badge on the creator's own. Commenter names link to their Patreon profile. **Refresh** re-fetches that post's comments.
- **Original link** — click to open the original Patreon post in your browser.
- **Star** — the ★ button in the metadata row toggles the star from the Reading View.

![Full-screen image lightbox](screenshots/lightbox.jpg)

---

### Media View

Switch to **Media** on a creator’s page to browse downloaded images, videos, and audio. The wall loads items as you scroll or jump to a month.

- **Kind filter** — All / Images / Video / Audio.
- **Sort** — toggle Newest / Oldest first.
- **Density** — use the small/large slider to resize thumbnails.
- **Time scrubber** — drag the date pill or use the month wheel to jump through the archive; there are also jump-to-top and jump-to-bottom buttons.
- **Lightbox** — click anything to open it full-screen and page through the creator's entire media set; videos play in place.
- **Bulk management** — enter selection mode, click individual items or drag across several, then delete the selected local files.

![Media wall with kind filter, sorting, and density control](screenshots/media-wall.jpg)

By default, the media wall moves files to Trash. Files that can’t be moved stay in place. For permanent deletion, choose **Delete directly** in **Settings → Storage → Delete mode**.

---

### Library Backup and Restore

Open **Settings → Backup and restore**. Each backup creates a separate **unencrypted** folder. Keep it secure and copy the entire folder when moving it.

A backup includes creators, posts, tags, comments, favourites, read status, pinned creator order, sync history, preferences, and downloaded originals and attachments. It excludes account details, login credentials, proxy settings, temporary download links, partial downloads, and thumbnails.

- **Create backup** — choose a location and click **Check and preview**. Review file counts, missing originals, and available space, then click **Create backup**. Syncs, comment fetching, and downloads pause during backup. You can still browse in read-only mode.
- **Restore library** — select the backup folder and a separate empty folder for the restored media. **Restore preferences** is selected by default. Clear it to keep your local preferences. Click **Check and preview**, review the details, then click **Confirm and prepare switch**. Once verification finishes, click **Restart and switch now**.
- **Return to previous library** — the app keeps the original library and media. Changes in the two libraries are never merged. To switch back, select the previous library by date, preview it, confirm, and restart.

The preview lists originals already missing at backup time. Those attachments appear as undownloaded after restore. The backup preserves unregistered files without linking them to posts. If a file saved in the backup later goes missing or becomes corrupt, verification blocks the switch and leaves your current library intact.

You can browse offline immediately after restoring. Start online tasks manually. Sign in again and sync the relevant posts before downloading more files.

> To move your media to a different location, finish or cancel queued downloads, then choose an empty folder in **Settings → Storage**. Migration removes the original files after verification. Use **Create backup** to keep a separate copy.

---

### Settings

Open **Settings** at the bottom of the sidebar.

| Section | What it covers |
|---------|----------------|
| **Account** | Sign in to Patreon, view your connected account, or sign out. |
| **Sync** | Set the default post limit, sync mode, file types, download timeout, retries, delay, and jitter. Adjust concurrency separately for downloads and comment fetching. |
| **Sync History** | Review or clear sync history and rebuild the full-text search index. |
| **Network / Proxy** | Proxy mode — **Auto** (use the system proxy), **Manual** (enter a proxy URL), or **Off**. |
| **Storage** | Check disk usage, open or move the media folder, and set how the media wall deletes files. |
| **Backup and restore** | Back up your library, restore a backup, or switch back to a previous library. |
| **Migration Log** | Review migration dates, source and destination folders, file counts, total size, verification methods, and results. |
| **Appearance** | Theme (Light / Dark / System), colour theme, and layout (Classic / Workbench). |
| **Language** | Switch the interface between 中文 and English. |
| **About** | Check the app version and turn Developer Mode on or off. |
| **Developer Mode** | Appears when enabled in About. Includes Demo Mode, the performance HUD, debug output, and Self-Check. |

> The app defaults to Dark with the **Nightwolf** colour theme, the **Workbench** layout, and English. Developer Mode and Demo Mode are off by default.

![Settings — Sync preferences](screenshots/settings-sync.jpg)

---

### Developer Mode

Enable Developer Mode in **Settings → About**. Scraper windows then appear at full size and opacity. Open **Settings → Developer Mode** for the following controls.

- **Performance HUD** — a draggable overlay showing frame rate, CPU, and memory for this process and its children.
- **Demo Mode** — browse bundled sample content and trigger sample notifications.
- **Debug Output** — choose Standalone Terminal, Current Terminal, or No Output.
- **Self-Check** — check folders, the database, the proxy, and network connectivity.

---

### Clearing Data

In Classic, click the 🗑 icon in the post list toolbar and confirm to **permanently delete** the creator’s synced posts, comments, attachments, and downloaded files. This also clears the sync checkpoint. The media wall’s delete mode does not apply here. The creator stays in the sidebar so you can sync again.

---

## Development Setup

### Prerequisites

- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/) (stable)
- [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

### Install dependencies

```bash
npm install
```

### Run in development

```bash
CC=clang npm run tauri dev
```

> **macOS note:** `CC=clang` is required — the default `gcc` toolchain fails to link on macOS.

### Checks and tests

```bash
npm run typecheck                     # frontend type check
npm test                              # Rust unit tests
cd src-tauri && CC=clang cargo check   # backend compile check
```

### Build for production

```bash
CC=clang npm run tauri build
```

---

## Architecture

| Layer | Technology |
|-------|-----------|
| Frontend | React + TypeScript + Vite |
| Styling | Tailwind CSS v4 + shadcn/ui |
| Desktop shell | Tauri v2 (pinned to 2.10.x) |
| Database | SQLite via `tauri-plugin-sql` |
| Backend commands | Rust (reqwest downloads, sha2 checksums, sysinfo sampling) |
| Scraping | Tauri WebView windows (no undocumented APIs) |

> Tauri is pinned to 2.10.x: 2.11 changed how remote pages call `invoke()`, which stops the scraper scripts from reporting back.

### Project structure

```
src/
  features/
    library/        # Classic 3-pane UI (Sidebar, PostList, ReadingView, MediaView)
    workbench/      # Workbench layout (icon rail, canvas, filmstrip, timeline)
    downloads/      # Download queue page and throughput monitor
    favorites/      # Favourites page (media + posts)
    search/         # Full-text search
    command/        # ⌘K command palette
    settings/       # Settings page and context
    dev/            # Developer performance HUD
  lib/              # DB, media classification, asset URLs, dates, i18n, theme
  types/            # TypeScript types (db.ts, settings.ts)
src-tauri/
  src/
    commands/       # Rust Tauri commands (scraping, downloads, comments, files, settings)
    lib.rs          # App setup, plugin registration, DB migrations
  capabilities/     # Tauri permission declarations
  migrations/       # SQL migration files
```

### How syncing works

1. **Subscription sync** — opens a sandboxed Tauri WebView window that navigates to Patreon. A content script captures creator data from the page DOM and sends it back via Tauri events. No credentials are accessed.
2. **Post sync** — a second scraper window visits each creator's Patreon page and pages through their post feed. Posts are streamed back in batches via `report_scraped_post_page` and written to SQLite.
3. **Comments** — fetched automatically for newly synced posts. Patreon's `/api/*` endpoints are bot-protected and reject ordinary HTTP requests, so comments go through the authenticated WebView too.
4. **Attachment downloads** — post sync only records asset metadata; the actual transfer runs through the global download queue (`start_downloads`), where a worker pool streams files into `$APPDATA/images/<creator_id>/` and updates each row's local path.

> Why scraping uses a WebView rather than plain HTTP: Patreon's endpoints are bot-protected, and a cookie'd request gets a 403. Only a real, logged-in browser gets through.

### Database

SQLite at `$APPDATA/com.hexcatalyst.patreonbox/patreonbox.db`. Schema migrations run automatically on startup from the versioned list declared in `src-tauri/src/lib.rs` — the single source of truth for the schema.

---

## Non-Goals

- No cloud sync
- No undocumented Patreon API calls
- No credential harvesting or cookie export
- No background scraping without user action
- Personal archival only — not for redistribution

---

## Disclaimer

This software is an independent, unofficial tool. It is **not** affiliated with, endorsed by, or connected to Patreon in any way.

It is intended **solely for personal, offline archival of content you have legitimately subscribed to and are authorised to access**. You are entirely responsible for how you use it, including compliance with the [Patreon Terms of Use](https://www.patreon.com/policy/legal) and the laws of your jurisdiction. Do **not** use it to redistribute, resell, or publicly share creators' paid content.

This is a hobby project built quickly with heavy AI assistance ("vibe coding"), and it has **not** been exhaustively tested or reviewed. It may contain bugs or behave unexpectedly, especially on platforms and configurations the author has never tried. Back up anything you care about and use it at your own risk.

The software is provided "as is", without warranty of any kind. The author accepts no liability for misuse, account penalties, data loss, or any other damages arising from its use.

## License

Released under the [MIT License](LICENSE).
