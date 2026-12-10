#!/bin/bash
# Power Artifact paired test on the final plan rows. The NEW list (Power Artifact in, The Mightstone and Weakstone out) is the baseline and the
# OLD list is the variant, so a printed negative delta reads as the NEW list being better. Loose profile (default), the deck's own tiers
# (t5, t6 are placeholders; --pool all), 3,000 games per list per tier, seed 500000 (default), explain on.
# The simulator treats Power Artifact as a combo piece (no Aura attachment, no cost reduction, no Staff + Elder line): the result is biased
# both ways and its sign is not a measurement of the card (audit/tymna_thrasios/FINDINGS.md, 2026-11-29 (later, second)).
cd /home/joseph/projects/commander-sim-wt-lists-1127 || exit 1
OUT=/tmp/handoff/pa-sims
S=$OUT/status3.txt
{ echo "disk: $(df -BG --output=avail / | tail -1)"; echo "commit: $(git rev-parse HEAD)"; echo "start: $(date -Is)"; } > $S
CAP="systemd-run --user --scope -q -p MemoryMax=24G -p MemorySwapMax=0"
(cd rust && $CAP cargo build --release > $OUT/build3.log 2>&1; echo "build exit $?" >> $S)
cp rust/target/release/commander-sim rust/target/release/commander-sim-pa3
$CAP ./rust/target/release/commander-sim-pa3 --deck tymna_thrasios --pool all --games 3000 --swap "Power Artifact=>The Mightstone and Weakstone" --quiet > $OUT/old-vs-new.txt 2>&1
echo "run done: $(date -Is) exit=$?" >> $S
echo "ALL SIMS DONE" >> $S
