#!/usr/bin/env bash
# Builds the `tabboz` CLI and plays a scenario in the terminal.
#
# Usage: scripts/play.sh [SCENARIO] [OPTIONS...]
#
# SCENARIO is a path to a scenario file or the name of one in `scenarios/`
# (with or without `.json`). Without one, it asks which scenario to play (or
# uses `small_town_1997` when input is not a terminal). OPTIONS are passed
# to `tabboz play` unchanged, e.g. `--seed 42` or `--record game.json`.
#
# Examples:
#   scripts/play.sh
#   scripts/play.sh outrage_bubble --seed 7
#   scripts/play.sh --list
#
# Honors CARGO_TARGET_DIR like any cargo build.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [[ "${1:-}" == "--list" ]]; then
  for f in scenarios/*.json; do basename "$f" .json; done
  exit 0
fi

if [[ "${1:-}" == "-h" || "${1:-}" == "--help" ]]; then
  sed -n '2,/^set /p' "${BASH_SOURCE[0]}" | sed '$d; s/^# \{0,1\}//'
  exit 0
fi

scenario=""
if [[ $# -gt 0 && "$1" != -* ]]; then
  scenario="$1"
  shift
elif [[ -t 0 ]]; then
  names=()
  for f in scenarios/*.json; do names+=("$(basename "$f" .json)"); done
  echo "Scenarios:"
  for i in "${!names[@]}"; do echo "  $((i + 1)). ${names[$i]}"; done
  read -rp "Choose a scenario [1-${#names[@]}]: " pick
  if [[ "$pick" =~ ^[0-9]+$ && "$pick" -ge 1 && "$pick" -le ${#names[@]} ]]; then
    scenario="${names[$((pick - 1))]}"
  else
    echo "play.sh: invalid choice: $pick" >&2
    exit 2
  fi
else
  scenario="small_town_1997"
fi

if [[ -f "$scenario" ]]; then
  file="$scenario"
elif [[ -f "scenarios/${scenario%.json}.json" ]]; then
  file="scenarios/${scenario%.json}.json"
else
  echo "play.sh: scenario not found: $scenario" >&2
  echo "available:" >&2
  for f in scenarios/*.json; do echo "  $(basename "$f" .json)" >&2; done
  exit 2
fi

cargo build --quiet -p tabboz-cli
exec cargo run --quiet -p tabboz-cli -- play "$file" "$@"
