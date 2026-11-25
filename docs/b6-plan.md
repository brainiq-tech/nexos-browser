# B-6: the missing features

The owner's full feature list (2026-11-11), checked against the code at
fd9df26 (B-5). Installers move to **B-7** (Windows, macOS, Android, iPhone).

Each step below is built, tested, run in CI and committed on its own. "Have"
means it is in the code and was tested. Nothing here is claimed until it is.

## What we already have

- Tabs, pinned tabs (model only; there is no UI to pin), private tabs,
  vertical tabs, split view, session restore, profiles (separate processes).
- Back, forward, reload, home, the address bar (URL or search; no
  suggestions), the start page.
- History (search, forget one, clear all), bookmarks (flat list), reading list,
  downloads (list, open, folder).
- Reader view. NexOS AI: extractive, quoting the page (no model).
- AdShield basics: EasyList and EasyPrivacy through adblock-rust, cosmetic
  hiding, a per-site switch, the dashboard (per-site counts), YouTube ad
  pruning.
- Third-party cookies blocked, HTTPS-First, fingerprinting noise (canvas,
  audio, CPU count), Quad9 DNS over HTTPS, WebRTC IP protection, Google
  services blocked, net audit (developer tool).
- Password manager (Argon2id and XChaCha20; save, fill, generate, master
  password).
- Sandbox on, Chromium site isolation on (default), first-run tour.

## B-6 steps, in order (Release 1 first)

### B-6.1 Tabs: done

Done and tested; see the README's Tabs section. Two notes: a tab woken from sleep loses its back and forward history, and hidden tabs don't start playing media until they're shown (Chromium's autoplay rule).
The privacy bar and the status bar can now be closed (owner's request). Pages without a background are white, not black.

- A right-click menu on tabs: new tab to the right, reload, duplicate, pin or
  unpin, mute or unmute, close, close others, close tabs to the right, add to
  a group, reopen closed tab.
- Reopen closed tabs (Ctrl+Shift+T) and a recently-closed list.
- Tab search (Ctrl+Shift+A): type to find an open or recently closed tab.
- Drag tabs to reorder them.
- An audio indicator on tabs that play sound; click it to mute.
- Tab groups: named, coloured, can be collapsed; restored with the session.
- Ctrl+1..9 and Ctrl+PgUp/PgDn.
- Tab sleeping: tabs unused for a while are put to sleep and reload when
  opened; pinned and audible tabs are kept awake.

### B-6.2 Page basics: done

Done and tested; see the README's Page tools section. Inspect (developer tools) is left out: CEF doesn't draw them off-screen. Printing goes through the system's PDF viewer.

- A right-click menu on pages: back, forward, reload, open link in a new tab
  or private tab, copy link, copy, paste, save image, search for the
  selection, and Inspect.
- Find in page (Ctrl+F): match count, next and previous.
- Zoom (Ctrl +, Ctrl −, Ctrl 0), remembered per site.
- Full screen: F11, and video full screen.
- Print and save as PDF (Ctrl+P). Check that the PDF viewer works.
- Page dialogs (alert, confirm, prompt, "leave site?") drawn by us.
- File upload (choose files) through the system's file dialog.
- A stop button while a page loads.

### B-6.3 Security: done

Done and tested; see the README's Security section. Pop-ups without a click are blocked by Chromium itself, which doesn't tell us, so there's no "allow" button for them yet.

- Permission prompts (camera, microphone, location, notifications, clipboard),
  plus a per-site permissions page. Deny by default for notifications, which
  are abused.
- Pop-up blocker: pop-ups without a click are blocked, with a "blocked"
  notice that lets you allow them for that site.
- Certificate error page: explains the problem. Proceeding is allowed only
  for errors Chromium allows.
- A crashed tab shows a "this tab crashed, reload" page; the browser stays up.
- Downloads: pause, resume, cancel, and warnings for dangerous file types.
- Phishing and malware list: needs a source without Google; see the decisions
  below.
- SECURITY.md (how to report vulnerabilities), and validation of every
  renderer message.

### B-6.4 Address bar, bookmarks, history: done

Done and tested; see the README. Importing goes through the HTML file every browser exports. Reading other browsers' profile folders directly is left for later; passwords are imported in B-6.7.

- Suggestions while typing: history, bookmarks, open tabs, and the search
  itself. Search-provider suggestions are off by default (they send each
  keystroke).
- Search engines: add, remove, and set the default.
- Custom home page and start-page options.
- Bookmark folders, bookmark search, and import and export (the standard
  HTML format every browser uses).
- History: filter by date, delete a range ("last hour", "today").
- Import from Chrome, Firefox and Edge: bookmarks, history, passwords (from
  their CSV export).

### B-6.5 AdShield: done

Done and tested; see the README. Scriptlets and procedural cosmetic filters are not loaded yet. Bounce-tracking protection is the redirect unwrapping for known click-trackers. The referrer is Chromium's default policy (strict-origin-when-cross-origin).

- Modes: Standard, Maximum (the default), and Custom.
- Custom filter rules, and adding more filter lists.
- Filter lists update in the background. The fetch already goes to
  easylist.to, which the tour discloses. Show the last update time.
- Scriptlets and resource replacement (the adblock-rust resources), and
  procedural cosmetic filters where it supports them.
- Removal of tracking parameters (utm_*, fbclid, gclid…), referrer trimming,
  and bounce-tracking protection.
- Dashboard totals that persist: ads, trackers, pop-ups, first-party versus
  third-party, active lists.
- "Report a broken site" and "an ad got through": both are saved locally and
  can be exported. Nothing is sent.
- A diagnostic view: the matched filter, request type, initiator, and the
  decision.
- Notification-prompt and redirect abuse blocking.

### B-6.6 Privacy and data: done

Done and tested; see the README. Network Transparency covers the browser's own downloads. The DNS lookups Chromium makes through Quad9 are reported as a setting, not one by one.

- Per-site data: see and clear cookies and storage for one site.
- Network Transparency: a live list of every connection the browser itself
  makes (DNS, filter updates, weather), separate from pages.
- Export all user data (bookmarks, history, settings) and delete
  everything.
- Sites contacted per page, and whether each is local or remote.

### B-6.7 Passwords and autofill: done

Done and tested (the leak check ran against the real service). OS keychain, payment cards and passkeys are left for later.

- Import and export (CSV), and finding weak and duplicate passwords.
- Vault lock timeout. OS keychain unlock (Secret Service, Keychain, Windows
  Credential Manager) as an option.
- Address and contact autofill. Payment cards come later, with stricter
  storage.
- Compromised-password check (k-anonymity range lookup) only with consent;
  it is a network request.
- Passkeys and WebAuthn: test what Chromium provides here.

### B-6.8 Settings and shortcuts: done

Search in Settings, changeable shortcuts and F6. The 18 categories are spread over the Settings menu's pages: Settings, Extensions, AdShield, Privacy and data, History, Bookmarks, Passwords, Downloads. Full Tab-key navigation of the browser's own pages is left for later.

- Settings in the 18 categories of the list, with search. A shield menu in
  the toolbar for the current site.
- A shortcut list, with shortcuts you can change.
- Keyboard-only use of the UI (Tab and arrows through our own controls).

### B-6.9 Performance and media: done

Task manager (script memory per tab, all processes on Linux), the saver, media controls, screenshots of the visible area, and tools/bench.sh. CPU per tab and full-page screenshots aren't done. Picture-in-picture is untested off-screen.

- Task manager: memory and CPU per tab, and an end-process button.
- Low-memory and battery-saver modes (sleep tabs sooner, lower frame rate).
- Per-tab volume or mute, media controls (play and pause from the tab), and
  playback speed.
- Picture-in-picture: check whether it works off-screen (see the limits
  below).
- Screenshot of the visible area or the full page.
- Benchmarks of startup and page load, with and without AdShield.

### B-6.10 Local AI model: done

The nexos-infer engine with SmolLM2 135M, 360M or 1.7B (Q8_0), downloaded and verified; answers grounded in the extractive quotes. Translation and multi-tab research with a model are left for later. The AI only reads (no actions), so no permission broker was needed yet.

- A real local model runtime with hardware detection, model download with
  checksum verification, and model switching and deletion.
- Summaries, explanations, translation and multi-tab research, done by the
  model, with the extractive quotes kept as citations.
- A permission broker for AI actions; the AI never submits, buys or sends
  anything itself.
- Conversations stored locally, which you can delete; private tabs excluded.

### Later (Release 2 and 3, from the list)
- Several windows, and dragging tabs between them.
- Workspaces (separate from profiles).
- Sync, extensions, the research workspace, collections, notes and
  annotations, website trust score, firewall, container tabs.

## Limits to know (honest)

- **Extensions.** We draw our own UI with CEF's off-screen ("Alloy style")
  browsers. In CEF 156, Chrome extensions need the "Chrome style" browser,
  which is drawn by Chromium's own UI, not ours. Real extension support means
  either moving to Chrome style windows (losing our drawn UI around the page)
  or building the built-in features ourselves. Recommendation: built-in
  features first, and test Chrome style separately before promising
  extensions.
- **Picture-in-picture and media casting** come from Chrome's UI and may not
  work in off-screen mode. To be tested; a fallback is our own floating video
  window.
- **Phishing and malware lists.** Google Safe Browsing sends data to Google.
  Options: a local list from open sources (for example URLhaus for malware
  and the Phishing.Database project), downloaded like the filter lists.
- **The local model** needs a runtime. Earlier, cloning llama.cpp was
  refused by this machine's safety check. It needs the owner's approval or a
  Rust crate (candle).
- **Translation** needs the local model or a local translation model (Bergamot,
  as Firefox uses).
- **Server-side inserted video ads** cannot always be separated from the
  video; we don't promise it.

## Decisions (owner, 2026-11-11)

1. **Extensions:** built-in features first. Extensions are tested separately
   later, before anything is promised.
2. **AI:** local by default. Cloud AI comes later, as a paid option, once
   NexOS has its own AI. Nothing goes to a cloud model until then.
3. **Sync (chosen by the development team, as asked):** optional and end-to-end encrypted,
   with no NexOS account and no NexOS server.
   - Data is encrypted on the device (nexos-vault: Argon2id and
     XChaCha20-Poly1305) with a sync passphrase only the user knows.
   - The encrypted files go to storage the user picks: a folder (for example
     one Syncthing or Dropbox already syncs), or a WebDAV server (Nextcloud
     and others; NexOS Files' WebDAV code is reused).
   - Why: nobody, NexOS included, can read the data. Nothing has to be run or
     paid for, and it works the same on every system. A hosted NexOS service
     can be added later on the same format.
   - Comes after Release 1's items (it's Release 2 in the owner's list).
4. **Phishing and malware:** open-source lists, downloaded and checked on the
   device. No addresses are sent anywhere to be checked.
