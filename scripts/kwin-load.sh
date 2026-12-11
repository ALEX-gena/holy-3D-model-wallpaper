#!/bin/sh
# load the focus reporter into the running KWin session
set -e
dir=$(cd "$(dirname "$0")/.." && pwd)
name=holy-focus
qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.unloadScript $name >/dev/null 2>&1 || true
id=$(qdbus6 org.kde.KWin /Scripting org.kde.kwin.Scripting.loadScript "$dir/kwin/focus.js" $name)
qdbus6 org.kde.KWin /Scripting/Script$id org.kde.kwin.Script.run
echo "loaded as script $id"
