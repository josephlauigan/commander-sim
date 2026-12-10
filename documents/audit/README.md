# documents/audit/

Old paths -> current paths: `data/` -> `code/data/`, `rust/` -> `code/rust/`, `scripts/` -> `code/scripts/`, `tests/` -> `code/tests/`, `ios-shell/` -> `code/ios-shell/`, `audit/` -> `documents/audit/` (the restructure of 2026-12-09).

One folder per deck or study. What is committed here is the record, not the run output.

- `<deck>/FINDINGS.md`: the deck's living list of strengths, weaknesses and what was tested, with date, command,
  result against its noise band and why.
- Design, report and handoff `.md` files of a study, and the inputs a command rereads (a fitted knobs file, a plan).
- Not committed: raw run output (`analyze-*.txt`, `pkg-*.txt`, `*.rc`, `*.err`, `nohup*.txt`, logs, `*.tsv.gz`, `*.jsonl`).
  Write it under the main checkout's `code/data/saves/<date>-<deck>/` (gitignored). Rule: `AGENTS.md`, "Commit results, not run output".

On 2026-12-08 2,977 files (raw run output, the retired decks' run folders and the finished agent briefs in
`rust/agents/`) were removed from the tree. A path that an old FINDINGS or CHANGELOG line points to may be gone; it is
in history: `git log --diff-filter=D -- <path>` finds the removing commit, `git show <commit>^:<path>` prints the file.
