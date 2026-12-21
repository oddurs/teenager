# Contributing

## Setup

Run `./scripts/setup` once after cloning. That script configures `.githooks` and verifies the pinned Rust toolchain.

## Workflow

The default branch advances only through a merged pull request. Direct commits and pushes to the default branch are blocked by local hooks and server branch protection.

1. Verify your checkout: `./scripts/agent doctor`.
2. Start an isolated worktree and branch: `./scripts/agent start <type>/<slug>`, where `<type>` is one of `feat`, `fix`, `chore`, `docs`, `perf`, `refactor`, or `test`.
3. Move into the printed `../.worktrees/teenager/<type>/<slug>` path and make your change.
4. Run the verification seam: `./scripts/task check` (`fmt:check`, `lint` with `-D warnings`, `test`, `build`).
5. Commit with Conventional Commits (`<= 72` character imperative subject, no trailing period): `./scripts/agent commit "fix: handle empty range bounds"`.
6. Open a pull request: `./scripts/agent pr`.
7. After squash-merge, clean up the worktree and branch: `./scripts/agent done`.

While `teenager` has a single maintainer, branch protection sets required pull request approvals to `0` so the maintainer is not deadlocked; the `required` CI status check and conversation resolution remain mandatory.

See [docs/conventions.md](docs/conventions.md) for code, UI, and prose rules.
