#!/usr/bin/env bash
# Checks that every field of the scenario JSON Schema is documented and exemplified.
#
# Usage: scripts/check_schema_coverage.sh [ROOT]
#
# ROOT defaults to the repository containing this script. Every property name
# declared under a `properties` keyword anywhere in
# `schemas/scenario.schema.json` must:
#   1. have a field-table row in `docs/scenario-format.md`, i.e. a line
#      starting with "| `<name>` |";
#   2. appear as an object key somewhere in `schemas/examples/full.json`,
#      `schemas/examples/v2/full.json`, or `schemas/examples/v3/full.json`
#      (each format version forbids the fields of the later ones, so those
#      are exemplified only in the example of their own version).
# Map keys (stat ids in `effects`, ...) also count for rule 2, so a property
# that shares its name with a stat id of an example would slip through. So
# would a v2 or v3 property sharing its name with a property at another level
# (`tags`, `conditions`, `text`, `weight`); review remains the authority. Every gap is reported before exiting with
# status 1. Requires `jq`.
set -euo pipefail

root="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)}"
schema="$root/schemas/scenario.schema.json"
doc="$root/docs/scenario-format.md"
full="$root/schemas/examples/full.json"
full_v2="$root/schemas/examples/v2/full.json"
full_v3="$root/schemas/examples/v3/full.json"
status=0

fail() {
    printf 'schema-coverage: FAIL: %s\n' "$*" >&2
    status=1
}

for file in "$schema" "$doc" "$full" "$full_v2" "$full_v3"; do
    if [[ ! -f "$file" ]]; then
        printf 'schema-coverage: FAIL: %s does not exist\n' "$file" >&2
        exit 1
    fi
done
if ! command -v jq >/dev/null; then
    printf 'schema-coverage: FAIL: jq is required\n' >&2
    exit 1
fi

properties="$(jq -r '[.. | objects | .properties? | objects | keys[]] | unique[]' "$schema")"
example_keys="$(jq -rs '[.[] | .. | objects | keys[]] | unique[]' "$full" "$full_v2" "$full_v3")"

while IFS= read -r name; do
    [[ -z "$name" ]] && continue
    if ! grep -qF -- "| \`$name\` |" "$doc"; then
        fail "property \"$name\" is not documented in a field table of docs/scenario-format.md"
    fi
    if ! grep -qxF -- "$name" <<<"$example_keys"; then
        fail "property \"$name\" is missing from" \
            "schemas/examples/full.json, schemas/examples/v2/full.json," \
            "and schemas/examples/v3/full.json"
    fi
done <<<"$properties"

if ((status == 0)); then
    printf 'schema-coverage: OK (%d properties)\n' "$(grep -c . <<<"$properties")"
fi
exit "$status"
