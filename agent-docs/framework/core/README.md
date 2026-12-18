# Chain Core (`crates/core`)

## How it works

`chain-core` is the Rust crate meant to coordinate every capability,
normalize errors, and route to the right native adapter (see
`docs/ARCHITECTURE.md`). It's registered in the root `Cargo.toml`
workspace (alongside `crates/tiberius`, the fork `sql-server` runs on),
so `cargo build`/`cargo test` from the repo root operate on it.

Each capability gets its own module here (e.g. `src/platform.rs`),
declared in `src/lib.rs`. The ones with native weight of their own
(`speech`, `embeddings`, `audio-recorder`, `vision`, `share`,
`sql-server`, `tts`) sit behind Cargo features: all but `tts` are on by
default, and `chain build` turns on only those the app calls. macOS APIs
that are Swift-only are reached through the bridges in `swift/`,
compiled by `build.rs`.

Rust is a build-time-only dependency: it's needed on a developer's
machine to build a Chain app, never on an end user's machine (Tauri
compiles it into the shipped native binary). Run `chain doctor` to
check for it, and optionally install it via rustup.

## How to use it

Apps never depend on it by hand: the native project `chain dev`/`build`
generate in `.chain/native/` lists it as a Cargo dependency, and
`packages/cli/templates/lib.rs` registers the Tauri commands that call
into it.

```bash
cargo test -p chain-core   # from repo root
```

## Files to check

- `Cargo.toml` (repo root) — workspace member list; add new crates here
  if the framework ever splits into more than one.
- `crates/core/Cargo.toml` — crate metadata (library name `chain_core`).
- `crates/core/src/lib.rs` — module registration; add `pub mod
<capability>;` here for each new capability's Rust module.
- `crates/core/src/<name>.rs` — one module per capability;
  `platform.rs` is the smallest.
- `crates/core/swift/` + `build.rs` — the Swift bridges and how they're
  compiled in.
- `crates/core/src/dev_launch.rs` — not a capability: the relaunch that
  makes a `chain dev` binary responsible for its own macOS permission
  prompts (mneme request 22). Called from the app template's `run()`
  behind `chain-dev-inspector`; see agent-docs/framework/command/README.md
  ("Permission prompts under `chain dev`").
