#!/bin/sh
# Sorts the fake bags left to right, then right to left, in the addon harness.
H="${HARNESS:-$(cd "$(dirname "$0")/../../../.." && pwd)/benilla/target/play/examples/addon_harness}"
T=""; for i in $(seq 20); do T="$T --tick 0.05"; done
"$H" "$(dirname "$0")" --probe ZZSort --eval 'C_Container.SortBags()' $T \
  --eval 'return ZZDump().." running="..tostring(C_Container.IsSortRunning())' \
  --eval 'SetCVar("sortBagsRightToLeft","1"); C_Container.SortBags()' $T \
  --eval 'return ZZDump().." running="..tostring(C_Container.IsSortRunning())' 2>&1 | grep "= [0-9]"
