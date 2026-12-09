# Archived documents

Documents from the Python-to-Rust port and the first builds. They describe how the code was planned and built, not
always how it works now: for that, read the main documents in [`documents/`](..) and the top-level
[`README.md`](../../README.md). Git history has each file's earlier path and the
files removed from here (`git log --diff-filter=D -- documents/archive`).

| File | What it was | Written / last changed |
| --- | --- | --- |
| [architecture.md](architecture.md) | The full description of the Rust simulator after the port: engine, stack, combat, both AIs, card model, pools, statistics, seeding, guards, tests and simplifications. Many details still hold; deck lists, tier counts and test counts are from 10 October. | 2026-09-26 / 2026-10-10 |
| [rust-design.md](rust-design.md) | The port's data-model design (milestone M1): ids instead of pointers, arenas, interruptions as values. | 2026-10-10 / 2026-10-10 |
| [rust-rewrite-scope.md](rust-rewrite-scope.md) | The scope and milestones of the rewrite from Python to Rust, with the status of each phase. | 2026-10-10 / 2026-10-18 |
| [PORTING_CARDS.md](PORTING_CARDS.md) | Was `rust/PORTING_CARDS.md`: how Python card code became Rust hook slots in `sim-core/src/impls/`. The hook-slot pattern still applies. | 2026-10-10 / 2026-10-10 |
