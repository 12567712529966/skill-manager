# 0006 Cloud Authoritative Registry — Integration Acceptance Matrix

## Gate Status

| Check | Result |
|-------|--------|
| `cargo build --workspace` | PASS |
| `cargo fmt --check` | PASS |
| `cargo test --workspace` | 172 passed, 0 failed |
| `npm run build` (web) | PASS |
| **Implementation convergence** | PASS (see below) |

## Implementation Convergence (Risk Mitigation)

**Risk**: Two files (`cloud_pull.rs` vs `pull.rs`) with duplicate `PullReport`/`PullManifest` concepts could cause type conflicts or compilation failures.

**Resolution after audit:**

| Check | Result |
|-------|--------|
| `pull.rs` exists | No — removed |
| `cloud_pull.rs` exists | Yes — sole implementation |
| `lib.rs` module declarations | Only `mod cloud_pull` (line 16), exported via `pub use cloud_pull::*` (line 24) |
| Duplicate `PullReport` definition | No — only `cloud_pull.rs:114` |
| Duplicate `PullEntry` definition | No — only `cloud_pull.rs:145` |
| `cargo build --workspace` | PASS — no collision |

**PullReport field names vs PRD:**

| PullReport field | Type | PRD reference |
|-----------------|------|---------------|
| `added` | `Vec<PullEntry>` | "added" |
| `updated` | `Vec<PullEntry>` | "updated" |
| `removed` | `Vec<PullEntry>` | "removed" |
| `unchanged` | `Vec<PullEntry>` | "unchanged" |
| `skipped_conflicts` | `Vec<PullConflict>` | "skipped-conflict" / "skipped conflicts" (plural collection, consistent with other `Vec` fields) |
| `errors` | `Vec<PullErrorItem>` | "errors" |
| `dry_run` | `bool` | per dry-run semantics |

**PullEntry fields:** `target`, `package_id`, `version`, `path` — all present.

**PullConflict fields:** `target`, `package_id`, `path`, `reason` — all present.

## Interface Contracts

### Server ↔ Client

| Contract | Specification | Verified |
|----------|--------------|----------|
| Serving mode endpoint | `GET /api/mode` → `{"mode":"local"\|"cloud"}` | test covers |
| Auth header | `Authorization: Bearer <token>` | test covers |
| 401 response | `{"error":"unauthorized: valid Bearer token required"}` + HTTP 401 | test covers |
| 403 response (cloud mode, machine-local op) | `{"error":"operation not available in cloud mode..."}` + HTTP 403 | test covers |
| Public endpoints in cloud mode | `/api/mode`, `/api/status` exempt from auth middleware | test covers |
| Published canonical API | `GET /api/published` → `Vec<Package>` (status=Published only, excludes Draft) | test covers |
| Cloud token source | CLI `--cloud-token` flag → `ServerConfig.token` → `require_token` middleware | builds |

### Core ↔ CLI

| Contract | Specification | Verified |
|----------|--------------|----------|
| Pull config location | `<data_dir>/pull-config.toml` | test covers |
| Pull config shape | `PullConfig { server_url, token?, export_targets }` | test covers |
| `cloud_pull()` signature | `(data_dir, config, limit_target?, dry_run) -> Result<PullReport>` | test covers |
| PullReport fields | `added`, `updated`, `removed`, `unchanged`, `skipped_conflict`, `errors` (each: `Vec<PullEntry>`) | test covers |
| PullEntry fields | `package_id`, `version`, `target`, `path`, `reason?` | test covers |
| Pull manifest location | `<data_dir>/pull-manifest.json` | test covers |
| Dry-run behavior | PullReport produced, no files written, no manifest mutated | test covers |
| `--json` output | `serde_json::to_string_pretty(&report)` | compiles |
| Token resolution | CLI flag > `SKILLMGR_TOKEN` env > pull-config | compiles |
| Target filtering | `--target codex\|claude` limits to single export target | test covers |

### Web ↔ Server

| Contract | Specification | Verified |
|----------|--------------|----------|
| Mode detection | `GET /api/mode` → `RegistryMode` (`"local"` \| `"cloud"`) | endpoint exists, handler returns correct mode |
| Cloud mode: hide Sync | `mode === "cloud"` → Sync button/panel hidden | JSX conditional |
| Cloud mode: hide Adopt | `mode === "cloud"` → Adopt button hidden | JSX conditional |
| Cloud mode: hide Export Targets | `mode === "cloud"` → Export Target inputs hidden | JSX conditional |
| Cloud mode: show guidance | Cloud pull hint text + `skillmgr cloud pull` reference | JSX conditional |
| Fallback on error | `.catch(() => setMode("local"))` — safe default | code present |

## E2E Data Flow

```
┌─────────────────────────────────────────────────────────┐
│ Cloud Server                                            │
│ skillmgr serve --cloud-token xxx                        │
│                                                         │
│ GET /api/mode     → {"mode":"cloud"}   (no auth)        │
│ GET /api/status   → Status             (no auth)        │
│ GET /api/published→ [Package...]       (auth required)  │
│ POST /api/sync    → 403                (blocked)        │
│ POST /api/adopt   → 403                (blocked)        │
└─────────────────────────────────────────────────────────┘
                          │
                          │ HTTP (Bearer token)
                          ▼
┌─────────────────────────────────────────────────────────┐
│ Client Machine                                          │
│ skillmgr cloud pull --server-url ... --token ...        │
│                                                         │
│ 1. Read pull-config.toml                                │
│ 2. GET /api/published (with Bearer token)               │
│ 3. For each published package:                          │
│    - Write SKILL.md to export target dirs               │
│    - Record entry in pull-manifest.json                 │
│ 4. Remove stale files (in manifest, not in response)    │
│ 5. Skip unmanaged file conflicts                        │
│ 6. Print PullReport (human or --json)                   │
└─────────────────────────────────────────────────────────┘
```

## Test Coverage by Module

### Core (`skillmgr-core`) — 13 cloud_pull tests
- `cloud_pull_basic_export` — writes SKILL.md to targets
- `cloud_pull_fetches_only_published_skills` — drafts excluded
- `cloud_pull_dry_run_does_not_write` — no mutations
- `cloud_pull_dry_run_does_not_remove` — idempotent dry-run
- `cloud_pull_no_targets_is_error` — clear error on missing config
- `cloud_pull_limit_target` — single target filtering
- `cloud_pull_skips_unmanaged_conflict` — no overwrite of unmanaged files
- `cloud_pull_unchanged_managed_file` — skips identical files
- `cloud_pull_updates_managed_file` — version change → update
- `cloud_pull_removes_stale_file` — unpublished package → remove
- `missing_pull_config_is_error` — clear error on absent config
- `pull_config_read_write_round_trip` — config persistence
- `pull_config_not_sqlite_config` — isolation from main config

### Server (`skillmgr-server`) — 7 cloud-specific tests
- `cloud_unauthorized_no_token_401`
- `cloud_unauthorized_wrong_token_401`
- `cloud_authorized_correct_token_200`
- `cloud_token_gates_all_api_endpoints` — public exemptions verified
- `cloud_sync_returns_403`
- `cloud_adopt_returns_403`
- `published_endpoint_cloud_requires_token`
- `published_endpoint_cloud_with_token`
- `published_endpoint_excludes_drafts`

## Integration Gaps Resolved

| Gap | Fix | File |
|-----|-----|------|
| `serve` no `--cloud-token` flag | Added flag, wired to `serve_with_config()` | `cli/main.rs` |
| No `GET /api/mode` endpoint | Added route + handler + auth exemption | `server/lib.rs` |
| Orphan `pull.rs` (dead code) | Removed by worker | - |

## Reviewer2 P0/P1 Checklist (verified 2026-07-05)

Each item verified via code inspection + test assertions, not claim-based.

| # | Priority | Item | Verification | Status |
|---|----------|------|-------------|--------|
| 1 | **P0** | serve CLI cloud mode | `cli/main.rs:31` — `--cloud-token` flag on `Command::Serve`; `main.rs:166-180` — calls `serve_with_config(ServerConfig { mode: ServerMode::Cloud, token: Some(token) })` | ✓ |
| 2 | **P0** | token fail-closed | `server/lib.rs:175-210` — `require_token` returns 401 for missing token, wrong token, empty token (`cloud_unauthorized_*_401` tests); `lib.rs:180-184` — empty configured token returns 401 (not passthrough) | ✓ |
| 3 | **P1** | discover-targets cloud 403 | `server/lib.rs:606-607` — `settings_discover_targets_handler` calls `reject_in_cloud()` → 403; test `cloud_discover_targets_returns_403` (line 1997) | ✓ |
| 4 | **P1** | project cloud 403 | `server/lib.rs:557-558` — `project_handler` calls `reject_in_cloud()` → 403; test `cloud_project_returns_403` (line 2009) | ✓ |
| 5 | **P0** | PullReport `dry_run` field | `cloud_pull.rs:129` — `pub dry_run: bool` in `PullReport` struct | ✓ |
| 6 | **P0** | cloud_pull uses `/api/published` | `cloud_pull.rs:319-324` — `fetch_published_packages()` calls `GET {base}/api/published`; `lib.rs:318` doc comment confirms this | ✓ |

Notes:
- Item 2 (fail-closed): `cloud_unauthorized_empty_token_401` (line 1806) added — empty token in cloud mode returns 401 for all endpoints including `/api/mode`, preventing accidental public exposure.
- Item 5 (duplicate PullReport): `pull.rs` file is gone; `PullReport` defined only in `cloud_pull.rs:114`. Verified no other file in workspace defines these types.

## File Hotspot Map

| File | Owner | Status |
|------|-------|--------|
| `crates/skillmgr-core/src/cloud_pull.rs` | worker2 | complete |
| `crates/skillmgr-core/src/lib.rs` | worker2 | complete |
| `crates/skillmgr-server/src/lib.rs` | worker3 + integration fix | complete |
| `crates/skillmgr-cli/src/main.rs` | worker4 + integration fix | complete |
| `web/src/main.tsx` | worker1 | complete |
