#!/bin/bash
# Karn, Legacy Reforged paired tests on the final tip of karn-amulet-2026-11-29. The NEW list is the BASELINE and the OLD cards are the VARIANT,
# so a printed negative delta reads as the NEW list being better. Loose profile (default), the deck's own tiers (t4, t5; --pool all), 3,000 games
# per list per tier, default seed 500000, explain on.
#   test 1 (Amulet): variant puts Hammer of Nazahn back for Quicksilver Amulet; everything else is the new list.
#   test 2 (Weaponry package): variant puts Sword of War and Peace, Sword of Truth and Justice and Mazemind Tome back for Voltaic Key, Galvanic Key and
#   Thran Weaponry (the Amulet stays in both lists).
cd /home/joseph/projects/commander-sim-wt-amulet || exit 1
OUT=/tmp/handoff/kr-sims
S=$OUT/status.txt
until grep -q "AMULET TESTS ALL DONE" /tmp/handoff/amulet-tests-status.txt 2>/dev/null; do sleep 20; done
{ echo "disk: $(df -BG --output=avail / | tail -1)"; echo "commit: $(git rev-parse HEAD)"; echo "start: $(date -Is)"; } > $S
CAP="systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0"
(cd rust && $CAP cargo build --release > $OUT/build.log 2>&1; echo "build exit $?" >> $S)
cp rust/target/release/commander-sim rust/target/release/commander-sim-kr
BIN=./rust/target/release/commander-sim-kr
$CAP $BIN --deck karn_reforged --pool all --games 3000 --swap "Quicksilver Amulet=>Hammer of Nazahn" --quiet > $OUT/amulet-old-vs-new.txt 2>&1
echo "run1 (Amulet) done: $(date -Is) exit=$?" >> $S
$CAP $BIN --deck karn_reforged --pool all --games 3000 --swap "Voltaic Key=>Sword of War and Peace" --swap "Galvanic Key=>Sword of Truth and Justice" --swap "Thran Weaponry=>Mazemind Tome" --quiet > $OUT/weaponry-old-vs-new.txt 2>&1
echo "run2 (Weaponry package) done: $(date -Is) exit=$?" >> $S
echo "ALL SIMS DONE" >> $S
