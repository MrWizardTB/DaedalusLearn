# Daedalus Learn

Learning & task app for the Daedalus family (like Daedalus HUB: a separate app that
depends on `../../IDEs/DaedalusRust/crates/daedalus-{core,ui}` by path). Same rules as DaedalusRust:
- Zero AI, offline. The skills memory is local SQLite; nothing leaves the machine.
- Code is compiled/run only when the user clicks Check (`grade.rs`), never on its own.
- Plan + ask before multi-file or large edits; ask before adding a dependency.
- Build only via `../../IDEs/DaedalusRust/scripts/cargo-safe ... --offline`, never two builds at once.
- Clippy `-D warnings` clean; `unsafe_code = "forbid"`.
- Commit identity `daedalus <daedalus@localhost>`.

Layout: `tasks.rs` (TOML task format, built-in `tasks/`, user tasks), `grade.rs` (run a
solution against stdin/stdout cases with timeouts), `memory.rs` (skills graph in SQLite:
nodes, edges, attempts; compact context; node-link JSON export), `app.rs` + `view.rs` (UI).
