# Repository Guidelines

## Project Structure & Module Organization

This repository is a Rust workspace. Keep the layout predictable:

- `crates/skillmgr-core` - shared registry behavior (data directory, storage, status).
- `crates/skillmgr-cli` - `skillmgr` command-line entrypoint.
- `crates/skillmgr-server` - local HTTP API server.
- `crates/*/src/` for crate source code; tests as inline `#[cfg(test)]` modules or per-crate `tests/` directories.
- `assets/` for static files, fixtures, or templates.
- `docs/` for contributor notes and architecture decisions.
- Root-level tooling files such as `Cargo.toml`, `Cargo.lock`, `Makefile`, or CI config.

Avoid adding generated output, dependency directories, or local environment files to version control.

## Build, Test, and Development Commands

The MVP is a Rust workspace. Run cargo from the repository root.

- `cargo build --workspace` - compile all crates.
- `cargo test --workspace` - run the full test suite.
- `cargo fmt` - format the code; `cargo fmt --check` verifies formatting without writing.
- `cargo run -p skillmgr-cli -- <command>` - run the `skillmgr` CLI, e.g. `cargo run -p skillmgr-cli -- init`.
- `cargo run -p skillmgr-cli -- serve` - start the local HTTP API server on `127.0.0.1:8080`.

The `skillmgr` binary supports `init`, `status`, `list`, `show <id>`, `add <path>`, `install <source>`, `publish <id>`, `search <query>`, `settings [set-target|clear-target]`, `adopt`, `sync`, and `serve [--addr <ADDR>]`; `--data-dir <path>` overrides the platform application data directory.

## Coding Style & Naming Conventions

Match the language and framework introduced in the first implementation. Until a formatter is configured, use consistent indentation, descriptive names, and small modules.

Recommended naming patterns:

- Source files: lowercase with hyphens or the ecosystem default, for example `skill-loader.ts` or `skill_loader.py`.
- Tests: mirror the source name, for example `skill-loader.test.ts` or `test_skill_loader.py`.
- Public APIs: prefer explicit names over abbreviations.

Configure a formatter or linter early and treat its output as authoritative.

## Testing Guidelines

Add tests alongside non-trivial behavior. Prefer unit tests for pure logic and integration tests for file system, CLI, or service behavior. Test files should live under `tests/` or the ecosystem-standard location.

Each bug fix should include a regression test when practical. Before opening a pull request, run the available test suite and note skipped checks.

## Commit & Pull Request Guidelines

There is no commit history, so use concise imperative messages such as `Add skill loader scaffold` or `Document repository commands`. Keep commits focused.

Pull requests should include:

- A short description of the change and why it is needed.
- Linked issue or task when available.
- Test results, including the exact command run.
- Screenshots or terminal output for user-visible CLI or UI changes.

## Agent-Specific Instructions

Make surgical changes. Read existing files before editing, avoid speculative abstractions, and keep every changed line tied to the requested task. If repository tooling is missing, state that clearly instead of inventing commands.

## CCB Agent Workflow

Use CCB-related skills for agent collaboration and task handoff.

Codex is the coordinator and reviewer only:

- Codex writes the task plan, including scope, success criteria, and verification requirements.
- Codex dispatches all implementation work to Claude through the CCB workflow.
- **Codex must not write any file.** All file creation and modification (code, tests, docs, config, skills, generated files) is delegated to Claude.
- Codex reviews Claude's completed work against the task plan and requested verification.
- Codex asks Claude for follow-up fixes when review finds issues.

Claude is the implementer:

- Claude performs all hands-on work, including reading, editing, testing, debugging, and updating files.
- Claude reports completion status, changed files, test results, and any blockers back to Codex.
- Claude does not treat the task as complete until Codex has reviewed the result.

### Codex: First Principles

When writing a plan, Codex derives requirements from the user's real goal, domain constraints, and current file evidence — not from existing implementation, Claude's reports, or passing tests alone.

1. State explicit assumptions before acting on them.
2. Identify necessary conditions, immutable constraints, and what evidence proves success.
3. If something is unclear, ask; do not guess.

### Codex: Adversarial Review

When reviewing Claude's work, Codex actively tries to disprove each pass claim before accepting it:

1. For each acceptance criterion, attempt counter-examples, boundary conditions, and regression scenarios.
2. Cross-check Claude's report against the actual diff, file contents, and verification command output.
3. Mark each criterion `pass`, `fail`, or `unknown` based on evidence — not on Claude's word alone.
4. Insufficient evidence is `unknown`, never `pass`.
5. Flag out-of-scope changes, unverified assumptions, and silent drift from the plan.

Default execution loop:

1. Codex clarifies the request and writes a concrete task plan with **falsifiable acceptance criteria** (each criterion labeled for pass/fail/unknown grading).
2. Codex delegates the plan to Claude using the appropriate CCB skill.
3. After dispatching a task, Codex checks on Claude every 10 seconds until Claude reports `completed`, `blocked`, or `cancelled`. Each check asks whether Claude is actively working and requests the current step or blocker.
4. If Claude is interrupted, cancelled, idle, gives an empty/irrelevant reply, or fails to acknowledge active work, Codex immediately reissues or narrows the task with the same acceptance criteria and any new corrective instruction.
5. Claude performs all hands-on work and reports back to Codex.
6. Codex reviews the result: grades every criterion `pass` / `fail` / `unknown`.
7. On `fail` or `unknown`, Codex sends specific follow-up corrections to Claude — Codex does not fix locally.
8. Repeat delegation, 30-second health checks, Give Claude more time to fix it, as long as he doesn't stop working, and review until every criterion is `pass`.
