# Our own Chromium build (H.264 and AAC)

The public CEF builds leave out H.264 video and AAC sound (patented
formats). Without them many sites don't play video: Twitch, X, Instagram,
Facebook, Reddit, news sites, and parts of streaming services. YouTube is
fine either way (VP9/AV1 and Opus).

These scripts build CEF at exactly the version NexOS Browser uses
(branch 8078, commit cf671c0, Chromium 156.0.8078.80) with
`proprietary_codecs=true ffmpeg_branding=Chrome`, and lay it out for cargo:

| System  | Script          | Where                           | Status       |
|---------|-----------------|---------------------------------|--------------|
| Linux   | `build-cef.sh`  | any Linux PC, 200 GB free       | first run    |
| macOS   | `build-cef.sh`  | a Mac with Xcode, 200 GB free   | not yet run  |
| Windows | `build-cef.ps1` | Windows with VS 2022            | not yet run  |

Then build as usual with `CEF_PATH` pointing at the result
(`~/.cache/nexos/cef-codecs`; on Windows `%LOCALAPPDATA%\nexos\cef-codecs`).
A build takes many hours; rerunning carries on where it stopped. Chromium
releases security fixes about every four weeks: bump the branch/commit to
match the cef-rs version and rebuild each time.

## Before shipping to the public

- **H.264**: patents are pooled by Via LA (AVC licence). Its terms have been
  free for the first 100,000 units a year, but a product needs the licence
  signed and reported. Ask a lawyer.
- **AAC**: also a Via LA pool (many AAC-LC patents have expired; HE-AAC
  ones may not have). Ask the same lawyer.
- A safer route on Windows and macOS (what Opera and Vivaldi do): decode
  with the system's own decoders (Media Foundation, VideoToolbox), which
  Microsoft and Apple have licensed. That needs a different build setup and
  is for later.
- **Widevine** (Netflix, Prime, Disney+, Spotify) is separate: it needs
  Google's Widevine agreement, and on Windows and macOS the app signed
  through Google's VMP programme.
