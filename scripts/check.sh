#!/usr/bin/env bash
# Full local gate: formatting, lints, dependency policy, file size, tests.
set -euo pipefail
cd "$(dirname "$0")/.."

MAX_LINES=300
export CARGO_INCREMENTAL="${CARGO_INCREMENTAL:-0}"

step() { printf '\n== %s\n' "$1"; }

step "format"
cargo fmt --all --check

step "clippy"
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings

step "native dependency graph"
graph=$(cargo tree --workspace --all-features --locked --prefix none --edges all)
if grep -Eq '^rhai([-_ ]|$)' <<< "$graph"; then
  echo "Unexpected script engine dependency" >&2
  exit 1
fi

step "dependency policy"
cargo deny --all-features check

step "file size (max ${MAX_LINES} lines)"
oversized=$(find crates -type f -name '*.rs' \
  -exec awk -v max="$MAX_LINES" 'END { if (NR > max) print FILENAME ": " NR }' {} \; 2>/dev/null || true)
if [[ -n "$oversized" ]]; then
  echo "$oversized"
  exit 1
fi

step "tests"
cargo nextest run --workspace --all-features --locked
cargo test --workspace --all-features --doc --locked
# Bit-exact reference suites also with optimisations: the compiler may
# rewrite float math (e.g. pow(x, 0.5) into sqrt).
cargo nextest run --release --locked -p decyra-models

printf '\nall checks passed\n'
