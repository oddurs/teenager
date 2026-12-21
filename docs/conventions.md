# Project Conventions

## Rust

- `unwrap` and `expect` are permitted only in `tests` and `src/main.rs`. Every other module returns `Result<_, TeenagerError>` or `Result<_, StudioError>`.
- Library error types derive `thiserror::Error` (`src/error.rs`, `src/studio.rs`). `anyhow` is used only at the binary boundary in `src/main.rs`.
- Public functions accept borrowed slices (`&str`, `&[T]`, `impl AsRef<Path>`) and return owned values.
- Unit tests live in `#[cfg(test)] mod tests` inside each module. End-to-end and `insta` snapshot tests live in `tests/`.
- `cargo clippy --locked --all-targets -- -D warnings` must pass with zero warnings.

## Workbench interface (`src/studio.*`)

- No client-side framework or external asset CDN; `teenager studio` serves self-contained HTML, CSS, and ES module JavaScript so it works offline.
- Three typographic voices: serif for headings and the wordmark, sans with `tabular-nums` for interface controls and numeric readings, and monospace exclusively for code, `stdout`, diagnostics, and symbol identifiers.
- Single action colour (`--action: #b53312`) reserved for the primary `Run program` button. No gradients, blurs, nested cards, or decorative badges.
- Layout must work down to `390px` viewport width without horizontal overflow.

## Shell scripts and hooks

- Every script in `scripts/` and `.githooks/` uses POSIX `/bin/sh` with `set -eu` on line 2.
- All tool automation enters through `./scripts/task` (`fmt`, `fmt:check`, `lint`, `test`, `build`, `check`).

## Prose

- Write short sentences in active voice with concrete nouns and exact technical names.
- Every bug fix ships with a regression test that fails without the fix.
