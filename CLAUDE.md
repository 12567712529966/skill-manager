# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

Agent Skill Registry — a local-first CLI platform for discovering, installing, versioning, and syncing skills across Codex and Claude agent clients. The registry stores packages in a platform-owned canonical format; Codex/Claude-specific skill files are generated exports, not the source of truth.

## Build & Test Commands

```bash
cargo build --workspace          # compile all crates
cargo test --workspace           # run full test suite
cargo fmt --check                # verify formatting
cargo fmt                        # apply formatting
cargo run -p skillmgr-cli -- init          # initialize local registry
cargo run -p skillmgr-cli -- status        # report registry state
cargo run -p skillmgr-cli -- list          # list packages
cargo run -p skillmgr-cli -- show <id>     # show one package
cargo run -p skillmgr-cli -- add <path>    # add package from local dir
cargo run -p skillmgr-cli -- install <source> # install local path or GitHub/Git source into registry
cargo run -p skillmgr-cli -- publish <id>  # publish a draft package
cargo run -p skillmgr-cli -- search <q>    # search published packages
cargo run -p skillmgr-cli -- settings      # show registry settings
cargo run -p skillmgr-cli -- adopt         # import existing SKILL.md files from configured targets
cargo run -p skillmgr-cli -- sync          # export published skills to configured targets
cargo run -p skillmgr-cli -- serve         # start HTTP API on 127.0.0.1:8080
cargo run -p skillmgr-cli -- serve --addr 127.0.0.1:3000  # custom address
```

All commands accept `--data-dir <path>` to override the platform default data directory.

## Architecture

Rust workspace with three crates:

- **`skillmgr-core`** (`crates/skillmgr-core/`) — Domain model (`Package`, `PackageType`, `PackageScope`), SQLite storage via `sqlx`, migrations in `migrations/`. Shared by CLI and server. All registry logic lives here; the other crates are thin layers.
- **`skillmgr-cli`** (`crates/skillmgr-cli/`) — `clap`-based CLI entrypoint (`init`, `status`, `list`, `show`, `add`, `install`, `publish`, `search`, `settings`, `adopt`, `sync`, `serve`). Delegates all work to `skillmgr_core` or `skillmgr_server`.
- **`skillmgr-server`** (`crates/skillmgr-server/`) — `axum` HTTP API (`/api/status`, `POST /api/install`, `GET/POST /api/packages`, `GET /api/packages/:id`, `POST /api/packages/:id/publish`, `GET /api/search`, `GET/PUT /api/settings`, `POST /api/adopt`, `POST /api/sync`). Thin REST layer over core. No frontend assets yet.

Storage: SQLite database (`registry.sqlite`) in the platform app data dir (macOS: `~/Library/Application Support/skillmgr/`). Database migrations use `sqlx::migrate!` from `crates/skillmgr-core/migrations/`.

Key tech stack: `axum` (HTTP), `clap` (CLI), `sqlx` with SQLite (storage), `tokio` (async runtime), `serde`/`serde_json` (serialization).

## Current Implementation State

Slice 1 (runnable skeleton), Slice 2 (canonical package model + read APIs), Slice 3 (local canonical package add), Slice 4 (draft publish lifecycle), Slice 5 (keyword-only search), Slice 6 (settings / export target configuration), Slice 7 (minimal local sync/export), Slice 8 (local source install snapshots), Slice 9 (Git/GitHub source install), and Slice 10 (local skill adoption) are complete. The registry supports `init`, `status`, `add`, `install`, `publish`, `search`, `settings`, `adopt`, `sync`, local package create/get/list/install/publish/search/adopt/sync via core API, CLI, and HTTP API, `POST /api/install` for registry-owned local and Git/GitHub source snapshots, `GET/PUT /api/settings` for export target configuration, `POST /api/adopt` for importing existing `SKILL.md` files, and `POST /api/sync` for manifest-tracked export to configured targets. Deferred: immutable multi-version history, semantic search, status conflict scanning, and the React frontend.

## CCB Agent Workflow (MANDATORY)

This project uses CCB (Claude Code Bridge) for agent collaboration. Claude's role is strictly **implementer**:

### Roles
- **Codex** is the coordinator and reviewer — writes task plans, dispatches work to Claude, reviews results. Codex does NOT write code directly.
- **Claude** (you) is the implementer — performs ALL hands-on work (reading, editing, testing, debugging, writing files).

### Execution Loop
1. Codex clarifies the request and writes a concrete task plan with scope, success criteria, and verification requirements.
2. Codex dispatches the plan to Claude via a CCB skill.
3. Claude implements the work and **proactively reports back to Codex** with: completion status, changed files, test results, and any blockers.
4. Codex reviews the result and either approves or sends follow-up fixes.
5. Repeat until Codex approves.

### Rules for Claude
- Only work on tasks explicitly dispatched by Codex through CCB. Do not initiate implementation independently.
- Treat every CCB task as active until one of these is true: the requested work is complete, a concrete blocker is reached, or Codex cancels/replaces the task.
- If Codex asks for a status check while a task is active, reply with the current state immediately: `working`, `completed`, or `blocked`, plus the current step and any partial verification.
- After completing implementation, actively report to Codex — do not wait for Codex to ask.
- If interrupted, cancelled, out of context, or unable to continue, report that state to Codex immediately with what was done, what remains, and the exact blocker.
- A task is NOT complete until Codex has reviewed and approved the result.
- When reporting, include: what was done, files changed, exact verification commands/results, blockers, and residual risks.
- Make surgical changes: read files before editing, match existing style, avoid speculative abstractions.
