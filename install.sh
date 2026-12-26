#!/bin/bash
# EMILIE · macOS installer. Jardim Sonoro, 2026.
set -eu
DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PLUGINS="${HOME:?}/Library/Audio/Plug-Ins"
PRESETS="${HOME:?}/Library/Audio/Presets/Jardim Sonoro/EMILIE"
echo "EMILIE: warming the vactrols and threading the tape…"
put() {
  local name="${1:?}" dest="$PLUGINS/${2:?}"
  if [ -e "$DIR/$name" ]; then
    mkdir -p "$dest"
    rm -rf "${dest:?}/${name:?}"
    cp -R "$DIR/$name" "$dest/"
    xattr -cr "$dest/$name" 2>/dev/null || true
    echo "  -> $dest/$name"
  fi
}
put "EMILIE.component" Components
put "EMILIE.vst3" VST3
put "EMILIE.clap" CLAP
if [ -d "$DIR/Presets" ]; then
  mkdir -p "$PRESETS"
  cp -R "$DIR/Presets/." "$PRESETS/"
  echo "  -> $PRESETS"
fi
killall -9 AudioComponentRegistrar 2>/dev/null || true
for other in "Components/EMILIE.component" "VST3/EMILIE.vst3" "CLAP/EMILIE.clap"; do
  if [ -e "/Library/Audio/Plug-Ins/$other" ]; then
    echo "  !! There is another copy in /Library/Audio/Plug-Ins/$other. Two organisms in one rack: remove that one."
  fi
done
echo "Done. Restart your DAW. Give it a whisper, a chord, or nothing at all."
