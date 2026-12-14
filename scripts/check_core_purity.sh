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
#      case, any identifier found in `scenarios/*.json` or in the former
#      baseline `tests/golden/scenarios/tabboz_1997.json`: `id` values,
#      references (`stat`, `item`, `acquires`), and keys of id-keyed maps
#      (`effects`, `per_step_effects`, `passive_effects`, `price`,
#      `stat_weights`).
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
# `--target all` includes `[target.'cfg(...)'.dependencies]` (e.g. wasm-only).
tree="$(cargo tree --manifest-path "$root/Cargo.toml" -p tabboz-core \
    --edges normal --depth 1 --target all --prefix none --format '{p}')"
while read -r name _; do
    case "$name" in
        serde | serde_json) ;;
        *) fail "forbidden dependency of tabboz-core: $name" ;;
    esac
done < <(tail -n +2 <<<"$tree" | sort -u)

# 2. Forbidden APIs -----------------------------------------------------------
# Comments are stripped first (string literals are tracked, so `"http://x"`
# is code, not a comment), so comments may explain the rules. Then:
#   - every line is matched against the path, macro, and `unsafe` patterns;
#   - every `use std::{...}` statement is matched as a whole, across lines and
#     nested braces, for an `fs` / `net` / `time` / `thread` segment.
# `[^A-Za-z0-9_]` stands in for a word boundary because POSIX awk has no `\b`.
# Known limitations: raw strings containing `\"` and aliases such as
# `use std as s;` are not understood. The check guards against accidents;
# review remains the authority.
mapfile -d '' rust_files < <(find "$core_src" -name '*.rs' -print0 | sort -z)
# shellcheck disable=SC2016 # `$0` and friends are awk variables, not shell ones.
forbidden_api_awk='
function strip(line,    out, i, c, n) {
    out = ""
    n = length(line)
    for (i = 1; i <= n; i++) {
        c = substr(line, i, 1)
        if (in_str) {
            out = out c
            if (c == "\\") { out = out substr(line, i + 1, 1); i++ }
            else if (c == "\"") in_str = 0
        } else if (c == "/" && substr(line, i + 1, 1) == "/") {
            break
        } else if (substr(line, i, 3) == "'"'"'\"'"'"'") {
            out = out substr(line, i, 3); i += 2
        } else {
            out = out c
            if (c == "\"") in_str = 1
        }
    }
    return out
}
function flush_uses(    n, parts, i, stmt) {
    n = split(buf, parts, ";")
    for (i = 1; i <= n; i++) {
        if (match(parts[i], "(^|" nw ")use[ \t\n]+(::)?std::[{]")) {
            stmt = substr(parts[i], RSTART)
            if (stmt ~ ("(^|" nw ")(fs|net|time|thread)(" nw "|$)")) {
                gsub(/[ \t\n]+/, " ", stmt)
                printf "%s: %s;  [use std::{fs|net|time|thread}]\n", file, stmt
            }
        }
    }
    buf = ""
}
BEGIN { nw = "[^A-Za-z0-9_]" }
FNR == 1 { if (NR > 1) flush_uses(); file = FILENAME; in_str = 0 }
{
    code = strip($0)
    buf = buf code "\n"
    if (code ~ ("(^|" nw ")(::)?std::(fs|net|time|thread)(" nw "|$)"))
        printf "%s:%d: %s  [std::{fs|net|time|thread}]\n", FILENAME, FNR, $0
    if (code ~ ("(^|" nw ")(print|println|eprint|eprintln|dbg)!"))
        printf "%s:%d: %s  [printing macro]\n", FILENAME, FNR, $0
    if (code ~ ("(^|" nw ")unsafe(" nw "|$)"))
        printf "%s:%d: %s  [unsafe]\n", FILENAME, FNR, $0
}
END { flush_uses() }
'
hits="$(awk "$forbidden_api_awk" "${rust_files[@]}")"
if [[ -n "$hits" ]]; then
    fail "forbidden API:"$'\n'"$hits"
fi
if ! grep -qF '#![forbid(unsafe_code)]' "$core_src/lib.rs"; then
    fail "$core_src/lib.rs must declare #![forbid(unsafe_code)]"
fi

# 3. Scenario identifiers -----------------------------------------------------
shopt -s nullglob
scenarios=("$root"/scenarios/*.json)
shopt -u nullglob
# The former baseline scenario now lives with the golden fixtures, but its
# words (`zarria`, `cash`, `study`, ...) are game content all the same.
baseline="$root/tests/golden/scenarios/tabboz_1997.json"
if [[ -f "$baseline" ]]; then
    scenarios+=("$baseline")
fi
if ((${#scenarios[@]} == 0)); then
    printf 'core-purity: no scenarios/*.json found; identifier check has nothing to match\n'
else
    if ! command -v jq >/dev/null; then
        printf 'core-purity: FAIL: jq is required to read scenarios/*.json\n' >&2
        exit 1
    fi
    # Declared ids, references to them (condition `stat` / `item`, action
    # `acquires`), and the keys of every map keyed by an id. The loader makes
    # references resolve, but this check may run on a file it rejects.
    ids="$(jq -r '
        .. | objects
        | (.id?, .stat?, .item?, .acquires? | strings),
          (.effects?, .per_step_effects?, .passive_effects?, .price?, .stat_weights?
           | objects | keys[])
    ' "${scenarios[@]}" | sort -u)"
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
