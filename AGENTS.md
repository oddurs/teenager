# Agent Contract

Follow these rules whenever working in this repository. Project-wide engineering conventions live in [docs/conventions.md](docs/conventions.md).

## Task seam

Use `./scripts/task` for every build, lint, format, and test action:

- `./scripts/task fmt` — format Rust sources in place
- `./scripts/task fmt:check` — verify formatting without modifying files
- `./scripts/task lint` — run Clippy across all targets with `-D warnings`
- `./scripts/task test` — run unit, integration, and snapshot tests
- `./scripts/task build` — compile all targets
- `./scripts/task check` — run `fmt:check`, `lint`, `test`, and `build` in sequence

When snapshot output intentionally changes, review diffs before updating `tests/snapshots/*.snap`.

## Workflow

- **IMPORTANT: never include model, vendor, or assistant attribution in commits, trailers, pull requests, issues, comments, or documentation.** No co-author trailers, no "generated with" footers, and no robot emoji.
- Never commit or push directly to the default branch. The default branch advances only through a merged pull request.
- One unit of work, one worktree, one branch, one pull request:
  - `./scripts/agent doctor`
  - `./scripts/agent start <type>/<slug>` (`type` in `feat fix chore docs perf refactor test`)
  - Do all edits inside the printed `../.worktrees/teenager/<type>/<slug>` directory.
  - `./scripts/agent check`
  - `./scripts/agent commit "<type>: <imperative summary>"`
  - `./scripts/agent pr`
  - `./scripts/agent done` after the pull request merges.
- Conventional Commits with an imperative subject of at most 72 characters and no trailing period. Explain *why* in the commit body when non-obvious.
- Never pass `--no-verify` or mask failures with `|| true`.
