#!/usr/bin/env bash
# Enforces the `tabboz-core` purity rules of AGENTS.md §2.
#
# Usage: scripts/check_core_purity.sh [WORKSPACE_ROOT]
#
# WORKSPACE_ROOT defaults to the repository containing this script. The check
# fails (exit status 1) when:
#   1. `tabboz-core` has a normal dependency other than `serde` / `serde_json`;
#   2. its sources use `std::fs`, `std::net`, `std::time`, `std::thread`,
#      a printing macro (`print!`, `println!`, `eprint!`, `eprintln!`, `dbg!`),
#      or `unsafe`, or drop `#![forbid(unsafe_code)]` (comments are ignored);
#   3. its sources (comments included) mention, as a whole word and ignoring
#      case, any `id` value found in `scenarios/*.json`.
# Every violation is reported before exiting. Requires `cargo` and `jq`.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
core_src="$root/crates/tabboz-core/src"
status=0

fail() {
    printf 'core-purity: FAIL: %s\n' "$*" >&2
    status=1
}

if [[ ! -d "$core_src" ]]; then
    printf 'core-purity: FAIL: %s does not exist\n' "$core_src" >&2
    exit 1
fi

# 1. Dependencies -------------------------------------------------------------
# `cargo tree` prints the crate itself first, then its direct dependencies.
tree="$(cargo tree --manifest-path "$root/Cargo.toml" -p tabboz-core \
    --edges normal --depth 1 --prefix none --format '{p}')"
while read -r name _; do
    case "$name" in
        serde | serde_json) ;;
        *) fail "forbidden dependency of tabboz-core: $name" ;;
    esac
done < <(tail -n +2 <<<"$tree" | sort -u)

# 2. Forbidden APIs -----------------------------------------------------------
# A match counts only in the code part of a line (before any `//`), so
# comments may explain the rules. `[^A-Za-z0-9_]` stands in for a word
# boundary because POSIX awk has no `\b`.
not_word='[^A-Za-z0-9_]'
forbidden_patterns=(
    "std::(fs|net|time|thread)($not_word|\$)"
    "std::[{][^}]*(^|$not_word)(fs|net|time|thread)($not_word|\$)"
    "(^|$not_word)(print|println|eprint|eprintln|dbg)!"
    "(^|$not_word)unsafe($not_word|\$)"
)
mapfile -d '' rust_files < <(find "$core_src" -name '*.rs' -print0 | sort -z)
for pattern in "${forbidden_patterns[@]}"; do
    hits="$(awk -v re="$pattern" '{
        code = $0
        sub(/\/\/.*/, "", code)
        if (code ~ re) printf "%s:%d: %s\n", FILENAME, FNR, $0
    }' "${rust_files[@]}")"
    if [[ -n "$hits" ]]; then
        fail "forbidden API (/$pattern/):"$'\n'"$hits"
    fi
done
if ! grep -qF '#![forbid(unsafe_code)]' "$core_src/lib.rs"; then
    fail "$core_src/lib.rs must declare #![forbid(unsafe_code)]"
fi

# 3. Scenario identifiers -----------------------------------------------------
shopt -s nullglob
scenarios=("$root"/scenarios/*.json)
shopt -u nullglob
if ((${#scenarios[@]} == 0)); then
    printf 'core-purity: no scenarios/*.json found; identifier check has nothing to match\n'
else
    ids="$(jq -r '.. | objects | .id? | strings' "${scenarios[@]}" | sort -u)"
    while IFS= read -r id; do
        [[ -z "$id" ]] && continue
        if hits="$(grep -rnwiF --include='*.rs' -- "$id" "$core_src")"; then
            fail "scenario identifier \"$id\" appears in tabboz-core:"$'\n'"$hits"
        fi
    done <<<"$ids"
fi

if ((status == 0)); then
    printf 'core-purity: OK\n'
fi
exit "$status"
