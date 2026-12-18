#!/bin/sh
# Pictures for README.md and docs/GUIDE.md from the demo data. Start the mock UI first (`npm run dev -- --port 1431`),
# then run this from the repository root. Needs Python with GTK 3 and WebKit2GTK 4.1 (the app's own system libraries).
# Everything is drawn offscreen; nothing shows on the screen.
set -e
d=$(dirname "$0"); out=docs/images
export WEBKIT_DISABLE_COMPOSITING_MODE=1 WEBKIT_DISABLE_DMABUF_RENDERER=1 GDK_BACKEND=x11 LANGUAGE=en LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
tmp=$(mktemp -d)
(echo "window.__PROFILE='mmo';"; cat "$d/pre.js") > "$tmp/mmo.js"
(echo "window.__PROFILE='local';"; cat "$d/pre.js") > "$tmp/local.js"
# The room view taller, so the selected factory's Room data fits.
SIZE=1346x1172 PRE="$tmp/mmo.js" python3 -I "$d/snap.py" "$out" "room-view=Control+$d/room.js"
PRE="$tmp/mmo.js" python3 -I "$d/snap.py" "$out" Empire "Power creeps" "World map" Stats Memory Market Rankings
PRE="$tmp/local.js" python3 -I "$d/snap.py" "$out" "scenarios=Tests/Scenarios" Bots Settings
URL='http://localhost:1431/?mock&wizard' PRE="$d/pre.js" python3 -I "$d/snap.py" "$out" Wizard
rm -r "$tmp"
