#!/bin/sh
# Installs the spell server for the current user (~/Library/Services) and
# tells macOS about it. `install.sh uninstall` removes it.
set -eu
cd "$(dirname "$0")"
DEST="$HOME/Library/Services/DhivehiSpeller.service"
PBS=/System/Library/CoreServices/pbs

pkill -x DhivehiSpeller 2>/dev/null || true
rm -rf "$DEST"
if [ "${1:-}" != uninstall ]; then
  mkdir -p "$HOME/Library/Services"
  cp -R build/DhivehiSpeller.service "$DEST"
  echo "installed $DEST"
fi
"$PBS" -flush 2>/dev/null || true
"$PBS" -update 2>/dev/null || true
echo "Restart apps (TextEdit, Pages...) to see the Dhivehi speller."
