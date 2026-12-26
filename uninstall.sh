#!/bin/bash
# EMILIE · macOS uninstaller. Jardim Sonoro, 2026.
rm -rf "$HOME/Library/Audio/Plug-Ins/Components/EMILIE.component" \
       "$HOME/Library/Audio/Plug-Ins/VST3/EMILIE.vst3" \
       "$HOME/Library/Audio/Plug-Ins/CLAP/EMILIE.clap" \
       "$HOME/Library/Audio/Presets/Jardim Sonoro/EMILIE"
killall -9 AudioComponentRegistrar 2>/dev/null || true
echo "EMILIE has gone quiet. The resonator is still."
