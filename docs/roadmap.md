# NexOS Browser roadmap

Produced by BrainIQ (https://brainiq.tech). Designed and developed by Aqedion.

The owner's list of upcoming features (2026-11-11). None of these is built yet. The Extensions page lists them under "Coming to NexOS Browser".

## Free

- **Developer tools** (parked): inspect pages, the console, network and the debugger.
  - Option 1: a Developer mode switch opening a local debugging port. It's quick to build, but any local program can control the browser while it's on.
  - Option 2: the tools in their own tab, bridged through the browser, with no open port. It's the better result and a bigger job.
- **Extensions page:** free and paid extensions from NexOS and other developers, on top of today's built-in add-ons.
- **NexOS store:** find, download and add free and paid extensions. See `extension-store-plan.md`.

## Premium (paid)

- **AI Premium:** larger and faster AI models and more ways to use them. Local by default; cloud only with consent.
- **Search API for developers:** search infrastructure developers can build on.
- **Encrypted multi-device sync:** bookmarks, history, passwords and tabs on all your devices, end-to-end encrypted.
- **Backup and recovery:** encrypted backups of browser data, and recovery.
- **NexOS VPN:** a VPN by NexOS, built in. Today's VPN/proxy setting works with other providers.

## Rules for paid features

They follow the browser's own rules:
- no ads;
- no selling data;
- no hidden telemetry;
- no account needed to browse;
- privacy features never move behind a paywall.

## Parked (2026-11-12): what's left when we come back

Work stopped here to return to NexOS (the OS). Open items, most urgent first:

1. **Mac:** build our own Chromium (H.264/AAC) on the MacBook:
   `packaging/cef-build/build-cef.sh` (never run on a Mac yet), then
   `packaging/macos/package.sh`. Until then the Mac build can't play H.264.
2. **Windows:** first build and test (`packaging/windows/package.ps1`,
   `packaging/cef-build/build-cef.ps1`); both untested. Needs a Windows PC.
3. **Widevine (Netflix, Prime, Disney+, Spotify) for everyone:** waiting on
   Google's reply to the agreement request (the company isn't registered
   yet). Then: the Brave-style "Download Widevine?" prompt. Mac and Windows
   also need the app signed through Google's VMP programme.
4. **Licences before a public release:** H.264 and AAC (Via LA pools); ask a
   lawyer. Later: decode with the system on Windows/macOS (as Opera does).
5. **Release workflow** (`.github/workflows/browser-release.yml`): never run.
6. **Beta testers:** the plan page is ready; not started.
7. **Monthly Chromium security updates:** bump the CEF branch/commit to the
   cef-rs version, rebuild with `build-cef.sh` (the source in ~/cef-build is
   kept, so it's faster).
8. **Mobile:** B-7 Android and iPhone browsers, not started.
9. **Open owner decisions:** rewrite the old commits that name AI tools
   (needs a backup first); what goes in the public GitHub repository.
10. **Free, planned:** developer tools (parked), the extensions page for
    third-party extensions, the NexOS store (`extension-store-plan.md`).

Done most recently: H.264/AAC in our own Chromium build (Linux), the Gmail
permission crash, selecting part of the address and its right-click menu,
opening typed file paths, the default-browser option.

## Also next

B-7: installers for Windows, macOS, Android and iPhone.
