#!/usr/bin/env bash
# Regenerates out/*.json for every engine and prints the comparison lines (release build, 30 iterations for timing).
set -eu
cd "$(dirname "$0")"
for e in takumi blitz own; do
  for s in s1 s2 s3; do
    ./target/release/$e-probe slides/$s.html 30 > out/$e-$s.json 2> out/$e-$s.err
    printf '%s %s ' "$e" "$(tail -1 out/$e-$s.err | sed 's/.*median ms //')ms "
    python3 compare.py $s out/$e-$s.json
  done
done
