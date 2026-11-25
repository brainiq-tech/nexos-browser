#!/usr/bin/env bash
# Removes NexOS Browser (not your profile in ~/.local/share/NexOS Browser).
set -euo pipefail
[[ $EUID -eq 0 ]] || { echo "run with sudo" >&2; exit 1; }
if [[ -f /etc/apparmor.d/nexos-browser ]] && command -v apparmor_parser >/dev/null; then
  apparmor_parser -R /etc/apparmor.d/nexos-browser || true
fi
rm -rf /opt/nexos-browser /etc/apparmor.d/nexos-browser /usr/share/applications/nexos-browser.desktop \
  /usr/share/icons/hicolor/256x256/apps/nexos-browser.png /usr/local/bin/nexos-browser
echo "NexOS Browser removed"
