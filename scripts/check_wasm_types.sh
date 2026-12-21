#!/usr/bin/env bash
# Checks the TypeScript declarations that `wasm-pack` generates for
# `tabboz-wasm` (ADR-0002, *Boundary contract*).
#
# Usage: scripts/check_wasm_types.sh [DTS_FILE]
#
# DTS_FILE defaults to crates/tabboz-wasm/pkg/tabboz_wasm.d.ts. The check
# fails (exit status 1) when:
#   1. a boundary type is not declared (`export interface` or `export type`);
#   2. a declaration uses `any`, so a value would reach the web game untyped.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
dts="${1:-$root/crates/tabboz-wasm/pkg/tabboz_wasm.d.ts}"
if [[ ! -f "$dts" ]]; then
  echo "error: $dts not found; run: wasm-pack build crates/tabboz-wasm --target web --profile wasm-release" >&2
  exit 1
fi

status=0
for name in WasmEngine StepResult Outcome StatChange ChangeSource FiredEvent \
  Blockers Blocker Subject Op GameState RngState Status ActionMask \
  EngineError ErrorKind ScenarioView StatView ValueLabelView ActionView OutcomeView ItemView \
  ImageView PortraitView \
  StatusView FeedView CardView EventView; do
  if ! grep -Eq "^export (interface|type|class) ${name}\b" "$dts"; then
    echo "error: $dts does not declare ${name}" >&2
    status=1
  fi
done

# The wasm-bindgen init helpers below `export type InitInput` are generic
# glue; check only the declarations above them, without their doc comments.
if sed '/^export type InitInput/,$d' "$dts" | grep -vE '^[[:space:]]*(/\*|\*)' |
  grep -E '\bany\b' >&2; then
  echo "error: $dts uses \`any\` in a boundary declaration (lines above)" >&2
  status=1
fi

if ((status == 0)); then
  echo "ok: $dts declares every boundary type, without any"
fi
exit "$status"
