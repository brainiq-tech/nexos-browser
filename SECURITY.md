# Security of NexOS Browser

## Reporting a vulnerability

Please report security problems privately, not in a public issue:

- Use GitHub's "Report a vulnerability" (private security advisory) on the
  repository.
- Include what you found, how to reproduce it, and the version (Settings →
  About).
- You'll get an answer within 7 days. Fixes for serious problems ship as
  soon as they're ready.
- Please give us 90 days, or until a fix ships, before you publish.

Problems in Chromium itself go to the Chromium project
(https://www.chromium.org/Home/chromium-security/reporting-security-bugs/);
NexOS Browser then takes the fixed CEF release.

## What the browser enforces

- **Sandbox:** Chromium's sandbox always runs. The browser never starts
  without it; on Linux an AppArmor profile lets it use user namespaces.
- **Site isolation:** Chromium's default site isolation is kept; the
  browser adds no switch that weakens it.
- **Messages from pages:** page processes send the browser only these
  messages:
  - `nexb-login` (a login to save, or "this page has a login form"): taken
    only from main frames. The site is read from the frame in the browser
    process, never from the page, and values are capped at 512 characters.
  - `nexb-text` (readable text, after the browser asked): main frame only,
    capped at 320,000 characters.
  - `nexb-audio` (a frame started or stopped playing sound): only "1" or
    "0" is used.
  - `nexb-memv` (the page's script memory, after the browser asked):
    main frame only, read as a number.
  Anything else is ignored.
- **Passwords:** encrypted with Argon2id and XChaCha20-Poly1305 under a
  master password, filled only into HTTPS pages (or this computer's own).
- **Dangerous sites:** open malware and phishing lists, checked on the
  computer. Nothing is sent to be checked.
- **Certificates:** a bad certificate stops the page with a warning. Going
  on is the person's choice, for that page only.
- **Permissions:** camera, microphone, location, clipboard and others are
  asked for, and the answers are kept per site (Settings → Site
  permissions). Notification requests are blocked by default.
- **Developer tools** are not built in. A remote-debugging port would let
  any local program control the browser.

## Updates

Security fixes come from new CEF / Chromium releases. Each release of
NexOS Browser says which Chromium version it's built on (Settings →
About).
