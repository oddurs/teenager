# Teenager

[![CI](https://github.com/oddurs/teenager/actions/workflows/ci.yml/badge.svg)](https://github.com/oddurs/teenager/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Teenager (`.teen`) is an interpreted programming language that defers work until a deadline forces evaluation.

## Language mechanics

- **Lazy bindings (`ugh`, `fine`)**: Teenager stores each binding on the bedroom floor as an unevaluated thunk. Teenager evaluates a thunk only when an output, branch, arithmetic operator, or `nag` expression reads that binding. Bindings that remain unread at curfew never execute.
- **Curfew blocks (`later`, `someday`, `cram`)**: `later { ... }` pushes a block onto the curfew stack and runs that block in reverse order when the enclosing `chore` or program ends. `someday { ... }` runs at curfew only when patience is at least `50` (or when `--ground` is active). `cram` flushes pending bindings and curfew blocks immediately.
- **Patience meter (`0..=100`)**: Every forced thunk, loop turn, and output statement drains patience. When patience reaches `0`, Teenager aborts execution with a `DoorSlammed` error. `bribe`, `scroll`, and the `please` prefix conserve or restore patience. Identical consecutive bribes give diminishing patience.
- **Pure chore memoization (`chore`)**: When a `chore` performs no output, mutation, or deferred scheduling, Teenager caches the return value by argument tuple and complains when the program asks the same question again.
- **Introspection without forcing**: `is_stalling(x)` and `excuse(x)` inspect a binding without evaluating its thunk. `floor()` returns a list of chores currently waiting on the floor.
- **Boomer diagnostics**: Conventional keywords (`let`, `function`, `return`, `true`, `false`, `null`, `else`, `for`, `while`, `print`, `!`, `&&`, `||`) fail at parse time with exact Teenager replacements.

## Syntax summary

| Teenager | Purpose |
| --- | --- |
| `ugh name = expr` | Lazy immutable binding |
| `fine name = expr` | Lazy mutable binding (`=`, `+=`, `-=`) |
| `chore name(a, b) { here a + b }` | Function definition (`here` returns, `bail` exits early) |
| `say expr` / `yell expr` | Print line to stdout (`yell` uppercases and appends `!!`) |
| `please say expr` | Polite modifier (`say`, `yell`, `nag`, `cram`) that reduces patience cost |
| `nag expr` / `snooze expr` | Force evaluation now, or wrap an expression in a fresh thunk |
| `later { ... }` / `someday { ... }` | Defer block until curfew |
| `if cond { ... } as_if cond { ... } whatever { ... }` | Conditional branches (`whatever` alone is a no-op) |
| `drag item in 1..=10 { ... }` | Loop over a range, list, or text (`ragequit` breaks, `zone_out` continues) |
| `nag_until cond { ... }` | Repeat block until `cond` evaluates to `fr` |
| `bribe "iced matcha"` / `scroll 10` | Restore patience with gifts, allowance, or phone time |
| `try_me { ... } blame reason { ... }` | Catch `dramatic` throws, runtime errors, and door slams |
| `fr` / `cap` / `ghosted` | Boolean true, boolean false, and null value |
| `@{ key: value }` | Mutable record ("vibe") accessed by `v.key` or `v["key"]` |
| `btw ...` or `// ...` | Line comment |

## Install and quickstart

Build from source with the pinned Rust toolchain in `rust-toolchain.toml`:

```sh
git clone https://github.com/oddurs/teenager.git
cd teenager
./scripts/setup
cargo build --release
```

Run an example program (backtalk prints on `stderr`, program output prints on `stdout`):

```sh
cargo run -- examples/homework_avoidance.teen
cargo run -- --headphones examples/curfew_cram.teen
cargo run -- --ground examples/homework_avoidance.teen
```

Start the interactive REPL or web workbench:

```sh
cargo run -- repl
cargo run -- studio --port 4747
```

When `portal` is installed, run `portal run -- cargo run -- studio` so `portal` assigns the port through `PORT`.

## Development

All checks run through `./scripts/task`:

```sh
./scripts/task check
```

Branch, worktree, commit, and pull request operations run through `./scripts/agent` (`doctor`, `start`, `check`, `commit`, `pr`, `sync`, `done`, `list`). See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/conventions.md](docs/conventions.md).
