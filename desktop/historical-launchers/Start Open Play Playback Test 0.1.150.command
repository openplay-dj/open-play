#!/bin/zsh
set -eu
OPEN_PLAY_PLAYBACK_ROOT=${0:A:h:h:h}
target="$OPEN_PLAY_PLAYBACK_ROOT/local-evidence/desktop-builds/0.1.150/Open Play Playback Test-darwin-arm64/Open Play Playback Test.app"
if [[ ! -d "$target" ]]; then
  echo "This archived build is absent. Use Start Open Play Current Test.command in the project root for the current private build." >&2
  exit 1
fi
open -a "$target"
