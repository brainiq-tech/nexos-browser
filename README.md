# NexOS Browser

Produced by [BrainIQ](https://brainiq.tech). Designed and developed by Aqedion.

*Browse Freely. Stay Private. Think Smarter.*

A standalone, privacy-first browser for Windows 10/11, macOS and Linux, and the default browser on NexOS.

**NexOS Browser is open source**, under the BSD 3-Clause License (see [LICENSE](LICENSE)), like CEF and Chromium. You're welcome to read, build, change and share it. Issues and pull requests are welcome; report security problems as described in [SECURITY.md](SECURITY.md).

- **Engine:** Chromium, through CEF (Chromium Embedded Framework), behind our own engine adapter (`core/src/engine.rs`). Pages render off-screen, and the browser draws its own UI around them, the same on every system.
- **Ours:** the UI, privacy engine, security layer, password vault, downloads, profiles and the local AI assistant.
- **No telemetry, no ads, no sale of data.** Chromium's Google services are off: no metrics, crash upload, sync, background networking or component updates.

## Layout

| Crate | What |
|---|---|
| `core` (`nexb-core`) | tabs, the address bar (address or search), the engine adapter interface; pure, tested |
| `ui` (`nexb-ui`) | the title bar, tabs, toolbar and status line, drawn with NexOS's `nexos-paint`; tested |
| `app` (`nexos-browser`) | the desktop program: window (winit + softbuffer), input, the CEF adapter |
| `shared/paint` (`nexos-paint`) | 2D drawing: pixels, shapes, shadows, anti-aliased text, themes |
| `shared/infer`, `shared/gguf` | the local AI: GGUF model parser and a small Llama-family inference engine |
| `shared/vault` | the password vault's encryption (Argon2id + XChaCha20-Poly1305, RustCrypto) |
| `shared/weather` | the start page's weather (Open-Meteo) |
| `shared/fonts` | Inter and Noto Sans (SIL Open Font License) |

## Install on Linux

```
packaging/linux/package.sh          # build (release) and stage, as you
sudo packaging/linux/install.sh     # /opt/nexos-browser, menu entry, AppArmor profile
sudo packaging/linux/uninstall.sh   # remove (your profile stays)
```

## Privacy, as enforced today

Every protection is reported only when it's really in effect: the privacy strip, the dashboard and the welcome tour read the live state.

- **Ads and trackers:** blocked before they load, by Brave's open-source engine (`adblock`, MPL-2.0) with EasyList and EasyPrivacy (about 134,000 rules).
  - Counts are kept per site and per company, for the dashboard.
  - The lists ship in the package and are refreshed weekly from easylist.to.
  - "Turn protection off for <site>" is kept in the profile.
- **Third-party cookies:** refused by the browser's own cookie filter. A cookie is third-party when the request's site differs from the page's site, using the public suffix list.
- **HTTPS-First:** `http://` addresses load as `https://`. If a site has no HTTPS, the page loads unencrypted and the browser says so. This computer's own addresses and the local network aren't upgraded.
- **Fingerprinting:** a script runs in every frame before the page's own scripts (`app/src/farble.js`).
  - Canvas and audio readings get tiny variations: stable for one site in one session, different across sites and sessions.
  - The WebGL graphics card name, CPU count and memory size are generic, and the Battery API is removed.
  - WebRTC can't reveal the local address.
  - **Limits:** background workers aren't covered yet, and Brave goes further by patching Chromium itself.
- **Secure DNS:** site names are looked up over HTTPS with Quad9, in secure mode (no fallback to plain DNS). It's read back from Chromium before being claimed.
  - A captive portal (a hotel login page) can't be reached until it's turned off; Settings will offer that in B-4.
- **Google:** Chromium's own Google services are switched off.
  - That covers metrics, crash upload, sync, autofill crowdsourcing, optimization hints, "AI Mode" checks, the media router and ad-targeting APIs.
  - Google's service-only hosts (updates, autofill, safe browsing, client services) don't resolve inside the browser, so nothing in Chromium can reach them.
  - `tools/net-audit.py` checks this from Chromium's network log, and runs in `ci.sh`. Idle on the start page, only Quad9 answers.
- **Kept on this computer:** history, bookmarks, the reading list, site icons, and your name and email if you give them. They're stored in the profile folder (`~/.local/share/NexOS Browser` on Linux), and nothing is sent anywhere.
- **Weather:** only fetched once you name a city, from Open-Meteo, which needs no account or key.
- **The welcome tour** says all this on first start, including who gets what.

## Features (B-4)

- **The browser's own pages:**
  - Settings: privacy switches, search engine, vertical tabs, startup, profiles, clear data, About.
  - History (by day, searchable), Bookmarks and the reading list, Passwords, Downloads.
- **Private tabs** (Ctrl+Shift+N): an in-memory session, never in history.
- **Split view** (Ctrl+Shift+S).
- **Passwords:** encrypted with your master password (Argon2id and XChaCha20-Poly1305, the NexOS Vault's code).
  - Saved when you sign in; filled on HTTPS pages.
  - A strong-password generator.
  - Ctrl+Shift+P unlocks.
- **Downloads** go to your Downloads folder. Program files get a plain warning; no outside reputation service is used.
- **Profiles** each have their own folder, and open in their own window.
- **What's not there yet:**
  - Tab groups, extensions, translation and picture-in-picture.
  - Reading mode, which comes with the assistant (B-5).

## Tabs (B-6.1)

- **Right-click a tab** for these:
  - new tab to the right, reload, duplicate;
  - pin, mute, put to sleep;
  - groups;
  - close, close others, close tabs to the right;
  - reopen closed tab, search tabs.
- **Tab groups:** named and coloured, folded with a click on the group's name, and kept with the session. Right-click the group's name to rename it, change its colour, ungroup it or close it.
- **Recently closed tabs:** Ctrl+Shift+T reopens the last one where it was. The last 25 are kept in memory only, never private tabs. They are forgotten when history is cleared.
- **Tab search** (Ctrl+Shift+A) covers open and recently closed tabs.
- **Drag tabs** to reorder them, in the strip or the column. Dropped inside a group, a tab joins it.
- **Sound:** a speaker on tabs playing sound. Click it to mute the tab; Chromium mutes the whole page. Only "playing" or "not playing" is reported, nothing about the media.
- **Sleeping tabs:**
  - Tabs unused for 30 minutes close their page to free memory, and reload when opened. Pinned tabs, tabs playing sound, private tabs and split view stay awake.
  - Restored sessions load only the shown tab.
  - It can be switched off in Settings.
  - A woken tab starts a fresh page, so its back and forward history is gone.
- **Shortcuts:**
  - Ctrl+1 to Ctrl+8 open those tabs, and Ctrl+9 the last.
  - Ctrl+PgUp, Ctrl+PgDn and Ctrl+Tab move between tabs.
  - Middle-click closes a tab.
- **The privacy bar, the status bar and the NexOS AI panel** start hidden, so the page gets their room. The shield button shows the protections, the AI Assistant button opens the panel (it stays as you leave it), and Settings → Tabs and startup shows the bars.

## Page tools (B-6.2)

- **Right-click a page** for links, images and videos (open, save, copy), editing (undo, cut, copy, paste), searching the selection, find, print, Save as PDF, and the page source.
- **Find in page** (Ctrl+F): a match count, next and previous (Enter, Shift+Enter, F3, Ctrl+G).
- **Zoom:** Ctrl + and Ctrl − zoom, Ctrl 0 resets. Zoom is remembered per site, but not for private tabs, and the badge in the address bar resets it.
- **Typing with an input method** (Marathi, Hindi, Japanese…): works in pages and in the browser's own fields. The browser's own interface draws Devanagari with joined letters; other non-Latin scripts show only in pages so far.
- **Full screen:** F11 for the browser, and videos going full screen. Esc leaves.
- **Print** (Ctrl+P) makes a PDF and opens it in the system's PDF viewer, which prints. **Save as PDF** puts it in Downloads. PDFs open in the browser's own viewer.
- **Page dialogs** (alert, confirm, prompt, "leave this page?") are drawn by the browser, one at a time, for that tab only. Pages can't write their own "leave" text.
- **File uploads** use the system's file chooser (the desktop portal on Linux).
- **Not yet:**
  - **Developer tools.** CEF doesn't draw them off-screen, and a debugging port would let any local program control the browser.
  - **Printing straight to a printer.** It goes through the PDF viewer instead.

## Owner's requests (after B-6.7)

- **No title bar:** the tabs share the top row with the window's buttons, so pages get 40 more pixels.
- **Dragging tabs:**
  - The tab follows the pointer, and its old place shows as an outline.
  - Past the middle of another tab, it moves there.
  - Held over a tab's middle, that tab lights up violet; drop to make a group of the two (you're asked for its name, or it joins that tab's group).
  - Passing over a group doesn't put the tab in it; where it's dropped decides.
- **New window:** drag a tab out of the strip and drop it to open it in a new window. Windows share history, bookmarks, settings, passwords and downloads. The moved page loads fresh, so it has no back history; a private tab gets a new private session. Only the first window's tabs are restored after a restart.
- **VPN or proxy** (Settings): a VPN provider's proxy, or Tor (`socks5://127.0.0.1:9050`). Every page, private tabs too, goes through it, and so do the browser's own downloads (lists, weather, the leak check). It was checked with a logging proxy. The Privacy and data page shows what the proxy sees.
- **Extensions:** see "Extensions" below.

## Installers (B-7)

- **Linux:** `packaging/linux/package.sh`, then `install.sh`. The download (a .tar.gz) includes `install.sh`.
- **Windows:** `packaging/windows/package.ps1` makes `NexOS-Browser-Setup-<version>.exe` (Inno Setup).
  - It installs for the current user with no administrator rights, adds a Start menu entry, and can delete your data on uninstall.
  - It runs inside Chromium's sandbox through CEF's `bootstrap.exe`, which loads the browser built as `nexos-browser.dll`.
- **macOS:** `packaging/macos/package.sh` makes `NexOS-Browser-<version>-<arch>.dmg`.
  - The app bundle includes CEF's framework and its five Helper apps.
  - It's signed locally only, until there's an Apple Developer account.
- **On GitHub:** `.github/workflows/browser-release.yml` builds all four (Linux; Windows; macOS on Apple Silicon and Intel) on a `browser-v*` tag and publishes a beta pre-release with SHA-256 sums.
- **Status:** the Windows and macOS builds haven't been run yet (they need those systems). Expect a few rounds of fixes on the first GitHub runs.

## Roadmap

Upcoming features (see `docs/roadmap.md`; also listed on the Extensions page):
- **Free:** developer tools, an extensions page with free and paid extensions, and the NexOS store.
- **Premium:** AI Premium, a search API for developers, encrypted multi-device sync, backup and recovery, and NexOS VPN.

## Local AI model (B-6.10)

- **The NexOS AI page** (Settings menu): this computer's hardware, the suggested model, and three models to download, use or remove.
  - SmolLM2 by Hugging Face, Apache-2.0, run by NexOS's own engine (`nexos-infer`).
  - Each download goes through the proxy if one is set, is checked against the published SHA-256, and is kept only if it matches. It's shown in Network Transparency.
- **How answers are made:**
  1. NexOS AI picks the page's own sentences, shown as quotes, as before.
  2. With a model in use, it then writes a short answer ("In short", "Answer") from those quotes only, on this computer, word by word.
  3. The quotes stay under it, so every answer can be checked.
- **What the models are like on this machine** (12 threads, measured 2026-11-11):

  | Model | Size | Speed | Quality |
  |---|---|---|---|
  | 135M | 145 MB | a second or so | often wrong (it invented dates in a test) |
  | 360M (suggested) | 386 MB | 2–8 s | mostly right; it mixed up who did what once on a long Wikipedia page |
  | 1.7B | 1.8 GB | 30 s to 2 min | most detailed |

- **Private tabs:** NexOS AI reads them only when you ask in that tab. Nothing is kept: the conversation lives in memory only.
- **Not yet:**
  - **Translation:** these models are too small to translate reliably.
  - Answers comparing several tabs with a model; comparisons still use quotes.
  - Choosing the model per question.

## Performance and media (B-6.9)

- **Task manager** (Settings menu):
  - the whole browser's memory (every process, Linux);
  - each tab's script memory, and whether it's awake, asleep, or playing sound;
  - "Sleep" and close buttons.
- **Memory and battery saver** (Settings): tabs sleep after 5 minutes instead of 30, and pages draw at 30 frames a second instead of 60. It's off by default.
- **Media:**
  - "Play / pause its media" on the tab menu;
  - right-click a video for speed (0.5×–2×) and picture-in-picture.
  - Picture-in-picture is untested here, and Chromium may not show it with off-screen pages.
- **Screenshots:** right-click a page → "Take a screenshot" saves what's on screen as a PNG in Downloads. Full pages: use Save as PDF.
- **Speed with AdShield** (`tools/bench.sh`; 5 sites, 2 loads each, fresh profiles, release build, 2026-11-11):
  - on average 2.5 s with AdShield on and 5.7 s with it off;
  - blocking makes pages load faster, because there's less to fetch.
  - Network timing varies from run to run, so treat these as rough.

## Settings and shortcuts (B-6.8)

- **Search settings:** the box at the top of Settings shows only the settings that mention what you type, shortcuts included.
- **Keyboard shortcuts:**
  - 27 actions; click one in Settings and press the new keys (Esc keeps the old ones, Backspace brings back the default).
  - Keys already used elsewhere are refused.
  - Your choices are kept in the profile.
  - Listed but fixed: Ctrl+1–9, Ctrl+Tab, F3, F5, F6, Esc.
- **Keyboard moving:** F6 moves between the page, the address bar and NexOS AI's box.
- **On a Mac:** a menu bar (File, Edit, View…) shows the shortcuts, with Cmd for Ctrl. Back and Forward are Cmd+[ and Cmd+], History is Cmd+Y, full screen is Cmd+Shift+F.
- **New default shortcuts:** Ctrl+H (History), Ctrl+J (Downloads), Ctrl+, (Settings).
- **Not yet:** moving with Tab through every control of the browser's own pages.

## Extensions page and stricter private tabs

- **Extensions page:** the toolbar's extensions button, or Settings → Extensions. It lists the browser's own add-ons with on/off switches:
  - AdShield, clean links, YouTube ad protection;
  - dangerous-site warnings, adult-site warning, fingerprinting protection;
  - password manager, reader view, NexOS AI;
  - sleeping tabs, VPN/proxy.
  - Coming soon: dark mode for websites, a page translator, screenshots, a colour picker.
  - Switching off Reader view or NexOS AI removes their buttons.
- **Private tabs show no history:** no recent or frequent sites on the start page, no History page, no address-bar suggestions from history, and no recently closed tabs in tab search. Nothing they do is saved.
- **Adult-site warning:** before an 18+ site opens in a normal tab, which would save it in history, the browser offers to open it in a private tab instead.
  - It uses the Block List Project's adult list (public domain, about 950,000 domains), checked on this computer.
  - Private tabs aren't asked.
  - It can be switched off on the Extensions page.
- **The NexOS extension store** is planned, not built: see `docs/extension-store-plan.md`.

## Extensions

- Chrome extensions need CEF's "Chrome style" browser windows. Those are drawn by Chromium's own interface, not ours.
- NexOS Browser draws its own interface around off-screen pages ("Alloy style"), and in that mode CEF 156 doesn't run Chrome extensions.
- So far, the most-wanted extension features are built in: ad blocking, password manager, reader view, VPN/proxy.
- Real extension support is a separate project, decided by the owner.

## Passwords (B-6.7)

- **Import** from any browser's or password manager's CSV export. **Export** to CSV in Downloads (plain text, owner-only file, two clicks).
- **Weak and reused** passwords are flagged on the Passwords page.
- **Check for leaks:** on request (two clicks). Have I Been Pwned's range search gets the first 5 characters of each password's SHA-1, never the password.
- **Auto-lock** after 15 minutes unused (Settings).
- **Fill my name / email** from the right-click menu in a form field, if you gave them in the tour.
- **Not yet:** OS keychain unlock, payment cards, passkeys (untested).

## Privacy and data (B-6.6)

The **Privacy and data** page (Settings menu) shows:
- **Who gets what:** what the sites, your search engine, Quad9, the list downloads, NexOS AI and NexOS itself receive, read from the live settings.
- **Network Transparency:** every connection the browser makes on its own (list downloads, the weather), with the time and whether it worked. Kept for the session.
- **What a site contacted:** each host the last site's pages reached, with the number of requests and how many were blocked, and whether it's the site itself, another company, or this computer or network.
- **Clear one site's data:** cookies and storage of a site you visited.
- **Export my data:** bookmarks (HTML), history, reading list and settings, into Downloads.
- **Delete everything:** history, bookmarks, reading list, cookies, cache, site permissions, zoom levels and AdShield's totals and reports. Saved passwords stay; remove them on the Passwords page. Both delete buttons ask for a second click.

## AdShield (B-6.5)

- **Modes** (Settings → AdShield):
  - **Standard:** EasyList and EasyPrivacy, for the fewest broken sites.
  - **Maximum** (the default): adds uBlock Origin's filters, privacy and badware lists, for first-party ads, more trackers and scam pages.
  - **Custom:** the lists you choose, plus your own rules.
- **Your own rules** use EasyList / uBlock syntax and live in a file in the profile ("Edit my rules", then "Reload my rules").
- **Clean links:** tracking parameters (`utm_*`, `fbclid`, `gclid`, `msclkid`…) are removed before a page loads, and click-tracking redirects (Google, Facebook, Instagram, Reddit, YouTube) go straight to their target. Turned off for excepted sites.
- **Totals** are kept in the profile: requests blocked, first-party versus third-party, and links cleaned. The page also shows the rules in use, when the lists were last updated ("Update lists now"), and which sites have protection off.
- **Diagnostics:** the last blocks, with the type, the page, and the rule that matched.
- **Reports:** the shield panel's "Ad got through" and "Site broken" write a line to a file on this computer. Nothing is sent.
- **No paid exceptions:** no ads of ours, no advertiser allow-list, no sponsored placements.
- **Not yet:** uBlock "scriptlets" (`+js(...)` rules) and procedural cosmetic filters need resources this build doesn't load, so those rules are skipped. Network rules and plain element hiding work. YouTube has its own script (above).

## Address bar, bookmarks, history (B-6.4)

- **Suggestions while typing:** the search itself, open tabs ("Switch to tab"), bookmarks, then history. Use ↑ ↓ and Enter. Nothing is sent while you type; the search engine sees only what you search for. Private tabs don't suggest from history.
- **Your own search engine:** Settings → an address with `%s` (for example `https://search.example/?q=%s`). Otherwise DuckDuckGo, Brave Search, Startpage or Google.
- **Home button:** opens the start page, or an address you set in Settings.
- **Bookmarks:**
  - folders, kept when you import;
  - search;
  - right-click a bookmark to move it to a folder or a new one;
  - **import** from any browser's exported HTML file (Chrome, Edge, Firefox, Safari all export it);
  - **export** to Downloads in the same format.
- **History:** search, and forget the last hour, today, or the last 7 days, besides single pages and all of it.
- **Not yet:** reading another browser's profile directly (export to HTML first). Passwords import comes in B-6.7.

## Security (B-6.3)

- **Permissions:** camera, microphone, screen, location, clipboard and other requests are asked under the address bar. The answer is kept per site and can be forgotten in Settings → Site permissions. Private tabs ask every time. Notification requests are blocked unless you turn that off.
- **Dangerous sites:** pages on the open URLhaus malware list or the Phishing.Database list are stopped with a warning; "Continue anyway" allows that site for the session. Requests to malware hosts from inside pages are cancelled. The lists are checked on this computer and refreshed twice a day, and only the download itself goes out. See the welcome tour.
- **Certificate errors** show a warning page (what's wrong, in plain words) instead of the site. Going on is your choice.
- **Crashed tabs** show "This tab stopped working" with Reload; the rest of the browser carries on.
- **Pop-ups without a click** are blocked by Chromium before they reach the browser. There's no "allow" button for them yet.
- **Downloads** can be paused, resumed and cancelled on the Downloads page.
- **Reporting vulnerabilities:** see [SECURITY.md](SECURITY.md).

## NexOS AI (B-5)

- **What it does:** the panel (Ctrl+Shift+J) summarises a page, explains it (topics, key points, reading time), compares open tabs, and answers questions or finds information on the page.
- **How it answers:** by quoting the page's own sentences. They're scored on this computer (`assist/`: extractive summary, BM25 passage ranking), so nothing is made up.
  - A small local language model would sound fluent but invent facts, so it isn't used for answers.
- **Limits:**
  - Questions are matched by their words. A passage that answers in other words can rank lower, so the best three passages are shown.
  - Translation says it needs a translation model on this computer; pages are never sent to an online translator.
- **What it reads:** the page you ask about, in its own process, once you ask. Never passwords or cookies. A private tab only when you ask in that tab. Nothing is kept.
- **Reader view** (Ctrl+Shift+R, or the page button in the address bar) shows the article alone, in a serif column, with its reading time.

## YouTube

YouTube serves its video ads from its own servers, so blocking addresses can't stop them. NexOS Browser's own script (`app/src/ytshield.js`, BSD) runs in YouTube pages before YouTube's scripts:
- it removes the ad entries from the player data (parsed data, fetched answers, and the data written into the page);
- it hides ad boxes;
- if an ad still starts, it skips to the end.

Tested on a popular music video: with protection off, a pre-roll ad and a sponsored card showed; with it on, the video played straight away. YouTube changes this often, so it's checked, not promised.

## Building

```
./ci.sh                       # format, lints, tests, and a smoke run if there is a display
cargo run -p nexos-browser -- https://example.com
```

The first build downloads CEF, a few hundred MB from the official CEF build server, into `~/.cache/nexos/cef`.

**Linux sandbox:** Ubuntu 23.10 and later restrict the user namespaces that Chromium's sandbox needs. Chrome and Brave install an AppArmor profile for this, and so do we:

```
sudo cp packaging/linux/nexos-browser-dev.apparmor /etc/apparmor.d/nexos-browser-dev
sudo apparmor_parser -r /etc/apparmor.d/nexos-browser-dev
```

The browser never runs without its sandbox.

## Steps

| Step | What | State |
|---|---|---|
| B-1 | Chromium under our own frame on Linux: tabs, navigation, address bar, input | done |
| B-2 | The UI to the owner's design: start page, privacy strip, AI panel, status bar, scaling; history, bookmarks, reading list, favicons; third-party cookie blocking and HTTPS-First; Linux install | done |
| B-3 | Welcome tour; privacy engine: ad and tracker blocking, fingerprinting protection, secure DNS, Google services blocked (network-audited), the privacy dashboard | done |
| B-4 | Settings, History, Bookmarks, Downloads; private tabs; split view; the password manager (encrypted) and generator; vertical tabs; continue where you left off; profiles | done |
| B-5 | NexOS AI (summaries, answers, comparisons quoted from the page, on this computer) and reader view | done |
| B-6 | The missing features from the owner's full list, in ten steps (`docs/b6-plan.md`) | B-6.1 to B-6.10 done |
| B-7 | Installers for Windows, macOS, Android and iPhone | after B-6 |

## License

BSD 3-Clause License, Copyright (c) 2026, BrainIQ. See [LICENSE](LICENSE).
The bundled fonts are under the SIL Open Font License 1.1 (`shared/fonts/OFL.txt`, `shared/fonts/Inter-LICENSE.txt`, `ui/fonts/OFL-SourceSerif4.txt`).
