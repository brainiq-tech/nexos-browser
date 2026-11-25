#!/usr/bin/env bash
# Installs the staged NexOS Browser (packaging/linux/package.sh) for every
# account on this computer:
#   /opt/nexos-browser                         the program and CEF's files
#   /etc/apparmor.d/nexos-browser              lets its sandbox use user namespaces
#   /usr/share/applications/nexos-browser.desktop  the menu entry
#   /usr/share/icons/hicolor/256x256/apps/nexos-browser.png
#   /usr/local/bin/nexos-browser               a command
# Run as root (sudo). Uninstall with packaging/linux/uninstall.sh.
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
here="$(cd "$(dirname "$0")" && pwd)"
# From a download (install.sh beside the program), or from the source tree.
if [[ -x "$here/nexos-browser" ]]; then
  src="$here"
else
  src="$(cd "$here/../.." && pwd)/target/package/nexos-browser"
fi
[[ -x "$src/nexos-browser" ]] || { echo "nothing staged: run packaging/linux/package.sh first (without sudo)" >&2; exit 1; }
rm -rf /opt/nexos-browser
mkdir -p /opt/nexos-browser
cp -a "$src/." /opt/nexos-browser/
chown -R root:root /opt/nexos-browser
chmod -R u=rwX,go=rX /opt/nexos-browser
if [[ -d /etc/apparmor.d ]]; then
  install -m 0644 "$src/nexos-browser.apparmor" /etc/apparmor.d/nexos-browser
  if command -v apparmor_parser >/dev/null; then apparmor_parser -r /etc/apparmor.d/nexos-browser; fi
fi
install -Dm 0644 "$src/nexos-browser.desktop" /usr/share/applications/nexos-browser.desktop
install -Dm 0644 "$src/nexos-browser.png" /usr/share/icons/hicolor/256x256/apps/nexos-browser.png
ln -sf /opt/nexos-browser/nexos-browser /usr/local/bin/nexos-browser
command -v update-desktop-database >/dev/null && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q /usr/share/icons/hicolor || true
echo "NexOS Browser installed: find it in your applications, or run nexos-browser"
