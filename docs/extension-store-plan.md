# NexOS extension store: the plan (not built yet)

The owner's direction (2026-11-11):
- Keep NexOS Browser's own design.
- Start with our own built-in versions of the most-used extensions; the Extensions page shows them.
- Later, open a NexOS store where other developers contribute extensions.

This file is the plan only.

## Why not Chrome's extensions

- Chrome extensions need CEF's Chrome-style windows. Those replace our drawn interface: tabs, toolbar, AdShield, AI panel.
- So NexOS extensions have their own format, made for this browser, and they can be stricter about privacy than Chrome's.

## Phase 1: built in, by us (now)

On the Extensions page:
- **Have:**
  - AdShield;
  - clean links;
  - YouTube ad protection;
  - dangerous-site and adult-site warnings;
  - fingerprinting protection;
  - password manager;
  - reader view;
  - NexOS AI;
  - sleeping tabs;
  - VPN/proxy.
- **Next, in order of how often people install them elsewhere:**
  - dark mode for websites;
  - page translator (on the computer);
  - screenshots (visible area and full page);
  - colour picker;
  - grammar and spelling help (local);
  - cookie-banner dismissal;
  - user styles (custom CSS per site);
  - tab manager tools;
  - video speed control;
  - picture-in-picture button.

Each of these is built and reviewed like the rest of the browser, and can be switched off.

## Phase 2: the NexOS extension format

- **A package:** a signed archive with a manifest (name, version, author, permissions, entry points) and its files.
- **What an extension can do** is narrow, and each item has to be declared:
  - **Content scripts:** run in pages the person allows, in an isolated world (CEF's V8 isolated contexts), never in the browser process.
  - **Styles:** CSS for chosen sites.
  - **A panel:** its own page shown in the side panel, drawn off-screen like a tab.
  - **Browser actions** through a small, permission-checked API: read the current page's text, open a tab, add a bookmark, show a notice.
- **What no extension can do:**
  - see passwords, cookies of other sites, or private tabs (unless the person allows that extension in private tabs);
  - change AdShield's or the sandbox's rules;
  - reach the network except through declared hosts, which are shown on the Privacy and data page.
- **Permissions** are shown in plain words at install, can be changed per site, and are logged in Network Transparency.
- **Isolation:** each extension's panel runs in its own request context (its own storage).

## Phase 3: the store

- **Developers:** an account, an extension upload, and automatic checks:
  - manifest and permissions;
  - known-bad code patterns;
  - network hosts against their declaration;
  - size.
- **Human review** for every new extension and every permission increase. Updates that keep the same permissions get a lighter, automatic review plus spot checks.
- **Signing:** the store signs reviewed packages. The browser installs only store-signed packages, or developer-mode local ones with a clear warning.
- **Store rules** follow the browser's own:
  - no ads injected;
  - no selling data;
  - no hidden telemetry;
  - no obfuscated code;
  - open source preferred, and shown with a badge.
- **Reporting:** "Report this extension" in the browser and the store. Bad extensions are removed and disabled remotely through the signed blocklist, which is the only thing the browser fetches from the store unasked.
- **Hosting:** the store needs a server, a review team and a signing key kept offline. That's a business decision for the owner (cost, who reviews), to be taken before Phase 3 starts.

## Order

1. Finish Phase 1's list alongside B-6.8 to B-6.10.
2. Phase 2: build our own built-ins on the extension format, to prove the API, before any outside developer uses it.
3. Phase 3: the store, once the owner decides on hosting and review.
