#!/bin/bash
# Compiles each example by itself and says whether the compiler takes it, then runs some under Miri.
set -uo pipefail
rustc -V
table=""
for file in examples/*.rs; do
  name=$(basename "$file" .rs)
  if output=$(cargo check --quiet --example "$name" 2>&1); then
    result="compiles"
  else
    result="refused: $(grep -oE 'error(\[E[0-9]+\])?: .*' <<<"$output" | grep -v 'could not compile' | head -2 | paste -sd'|' -)"
  fi
  echo "== $name: $result"
  head -45 <<<"$output"
  table+="$name: $result"$'\n'
done
for name in get_takes miri_static miri_two_lifetimes miri_itself exact_takes; do
  if output=$(cargo +nightly miri run --quiet --example "$name" 2>&1); then
    result="Miri has nothing to say"
  else
    result="$(grep -E '^error|panicked' <<<"$output" | head -1)"
  fi
  echo "== Miri, $name: $result"
  tail -25 <<<"$output"
  table+="Miri, $name: $result"$'\n'
done
echo "==================== TABLE"
echo "$table"
