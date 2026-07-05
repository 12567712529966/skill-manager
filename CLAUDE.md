# CLAUDE.md

Guidance for coding agents working in this repository.

## Project Overview

`skill-manager` is a local-first Agent Skill registry. It provides a Rust CLI,
a Rust HTTP API, and a React/Vite Web UI for managing skills: install, draft,
publish, search, export, sync, adopt, rollback, and project pin checks.

## Repository Layout

- `crates/skillmgr-core/`: Core domain model, SQLite storage, migrations, and
  registry behavior shared by the CLI and server.
- `crates/skillmgr-cli/`: `clap` CLI entrypoint and command wiring.
- `crates/skillmgr-server/`: `axum` HTTP API and static Web UI serving.
- `web/`: React/Vite frontend.
- `docs/`: Product, usage, and architecture documentation.

## Common Commands

Run commands from the repository root unless noted.

```bash
cargo build --workspace
cargo test --workspace
cargo fmt --check
cargo fmt
```

CLI examples:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
cargo run -p skillmgr-cli -- --data-dir ./my-registry list
cargo run -p skillmgr-cli -- --data-dir ./my-registry show <id>
cargo run -p skillmgr-cli -- --data-dir ./my-registry add <path>
cargo run -p skillmgr-cli -- --data-dir ./my-registry install <source>
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish <id>
cargo run -p skillmgr-cli -- --data-dir ./my-registry search <query>
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

Frontend commands:

```bash
cd web
npm install
npm run build
npm run dev
```

## Implementation Notes

- Keep registry behavior in `skillmgr-core`; the CLI and server should stay thin.
- Add or update SQLite migrations under `crates/skillmgr-core/migrations/` when
  changing persisted data shape.
- Prefer typed domain APIs over duplicating behavior in command or route layers.
- Preserve the local-first behavior: commands should work against an explicit
  `--data-dir` and should not require network access except for Git/GitHub
  install sources.
- For sync/export behavior, avoid overwriting unmanaged files.
- Keep frontend changes consistent with the existing React/Vite structure in
  `web/src/`.

## Verification

- Run `cargo fmt --check` after Rust edits.
- Run `cargo test --workspace` for core, CLI, server, storage, or API changes.
- Run `npm run build` in `web/` after frontend edits.
- When changing CLI behavior, verify at least one representative
  `cargo run -p skillmgr-cli -- ...` command with `--data-dir ./my-registry` or
  another throwaway data directory.

## Documentation

- Update `README.md` or files in `docs/` when user-facing commands, workflows,
  package formats, API behavior, or Web UI capabilities change.
- Keep examples runnable from the repository root unless the docs explicitly
  switch directories.
