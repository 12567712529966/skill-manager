# Agent Skill Registry MVP Spec

## Goal

Build a local-first registry that becomes the single installation and synchronization point for Codex and Claude skills. The MVP must let a user install skills from external sources, classify and search them, publish immutable versions, adopt existing local skills, and sync exported skill files into configured Codex and Claude targets.

## Non-Goals

- Cloud SaaS registry
- Team accounts or remote permissions
- Automatic MCP server installation or runtime management
- Full `agent-plugin` or `template` package support
- Runtime remote skill retrieval as the primary consumption path
- Permission declaration or approval for executable skill content

## Product Shape

The MVP includes both a CLI and a local Web UI backed by the same Rust core. The CLI owns scriptable workflows:

- `skillmgr init`
- `skillmgr install <source>`
- `skillmgr list`
- `skillmgr search <query>`
- `skillmgr publish <package>`
- `skillmgr adopt`
- `skillmgr sync`
- `skillmgr status`
- `skillmgr serve`

The local Web UI must support the same registry data and provide management screens for:

- package list and details
- category and tag browsing
- install status
- version status
- search
- sync status
- conflicts and unmanaged local files

The Web UI is a React, Vite, and TypeScript frontend built as static assets and served by `skillmgr serve` on a loopback address. The MVP does not package a Tauri desktop application.

The local Web UI talks to a REST-style JSON API under `/api`. The API is a thin layer over the Rust core.

MVP API resources:

- `GET /api/packages`
- `GET /api/packages/:id`
- `POST /api/install`
- `POST /api/packages/:id/publish`
- `GET /api/search?q=...`
- `POST /api/sync`
- `GET /api/status`
- `GET /api/settings`
- `PUT /api/settings`
- `POST /api/adopt`

## Package Scope

The top-level managed object is an **Installable Package**. The first fully supported package type is `skill`.

Supported in MVP:

- `skill`: full install, classify, version, search, publish, export, adopt, and sync support.
- `mcp-server`: metadata registration and search only.

Deferred:

- `agent-plugin`
- `template`

## Canonical Package Model

The registry stores packages in a platform-owned canonical format. Codex and Claude files are generated exports, not the source of truth.

Required package fields:

- `id`
- `name`
- `description`
- `type`
- `category`
- `tags`
- `scope`
- `compatibility`
- `version`
- `content`

Recommended package fields:

- `upstream`
- `exports`
- `overrides`
- `dependencies`

Each package belongs to exactly one category and may have multiple tags.

## Versioning

Packages have editable draft versions and immutable published versions.

- Draft versions can be edited.
- Published versions cannot be changed.
- Projects should pin published versions.
- Updating an imported external package creates a new draft or published version.
- Rollback is done by selecting an older published version, not mutating it.

## Installation

Installation imports an external source into the registry first. It never installs directly into Codex or Claude.

For GitHub sources:

- Resolve repository, path, and commit.
- Copy package content into a registry-owned snapshot.
- Store upstream metadata:
  - `url`
  - `commit`
  - `path`
  - `imported_at`
- Do not sync directly from GitHub latest.
- Upgrades are explicit.

## Storage

The local registry store is user-level and local-first.

User-level data should live in the platform-appropriate application data directory:

- macOS: `~/Library/Application Support/skillmgr/`
- Linux: `~/.local/share/skillmgr/`
- Windows: `%APPDATA%/skillmgr/`

Store:

- `registry.sqlite`
- `packages/`
- `exports/`
- `indexes/`
- `config.toml`

The implementation uses Rust for CLI/core and SQLite as the primary metadata store. The Web UI must call the same core behavior rather than reimplement registry rules.

Rust workspace layout:

- `crates/skillmgr-core`: domain model, storage, install, search, sync, export
- `crates/skillmgr-cli`: command-line entrypoints
- `crates/skillmgr-server`: local HTTP API and static file serving
- `web/`: React, Vite, and TypeScript frontend

Rust and frontend implementation choices:

- HTTP server: `axum`
- CLI parser: `clap`
- SQLite access and migrations: `sqlx`
- Database migrations: `crates/skillmgr-core/migrations/`
- Frontend icons: `lucide-react`
- Frontend styling: lightweight custom CSS for the MVP

Project repositories may include `.skillmgr/config.toml` as a project registry declaration. Projects should not store a full registry database or local search index.

## Search

Search uses hard filters, then mixed retrieval, then reranking.

Hard filters:

- package type
- scope
- compatibility
- published status
- project declarations and pins
- override resolution

Retrieval:

- SQLite FTS5 for keyword/full-text search.
- Optional semantic search through a pluggable vector backend.

Ranking:

- keyword and structured-field match
- vector similarity when available
- behavior signals such as recent use and successful use

If no embedding provider is configured, search falls back to keyword-only search.

## Vector And Embedding

Vector search is optional and must not be baked into the domain model.

- `VectorBackend` is pluggable.
- zvec is the preferred adapter if its local integration, license, and runtime cost fit the project.
- A fallback backend such as `sqlite-vec` or a lightweight local index should remain possible.
- `EmbeddingProvider` is pluggable.
- Changing embedding model or dimension requires rebuilding the vector index.

## Synchronization

Local sync writes exported files only to configured export targets.

Target discovery can suggest likely Codex and Claude directories, but sync must not write to guessed paths. The resolved paths are stored in config.

Sync rules:

- Generate client-specific exports from canonical package content.
- Allow small Codex/Claude differences through client adapters.
- Split the package if core behavior diverges between clients.
- Track exported files in a sync manifest.
- Update or remove managed local files.
- Do not overwrite or delete unmanaged local files.

## Adoption

Adoption handles existing Codex and Claude skills during first setup.

For each discovered local skill, the user can:

- import and adopt it into the registry
- ignore it as unmanaged
- archive it outside the active target directory

After adoption, ownership is determined by the sync manifest.

## Scope And Overrides

Skills can be user-level, project-level, or both.

Project-level skills can take precedence over user-level skills only through explicit overrides.

Rules:

- Same `skill.id` at project level overrides user level only when declared.
- Name collisions without explicit override are conflicts.
- Search and sync should report override relationships.

## Safety Position

The MVP allows unrestricted skill content. Skills may contain instructions, scripts, commands, or tool configuration without a platform permission declaration or approval model.

This is an accepted supply-chain risk for the first design, not an accidental omission.

## Verification Criteria

The MVP is complete when a user can:

1. Initialize a local registry.
2. Install a skill from a GitHub source into the registry.
3. Publish an immutable version.
4. Search the installed skill by keyword, and by semantic search when configured.
5. Adopt existing Codex or Claude local skills.
6. Configure Codex and Claude export targets.
7. Sync published skills into both clients.
8. Run status and see conflicts, unmanaged files, and sync state.
9. Use the local Web UI to browse packages, search, inspect versions, and view sync state.

## Implementation Slices

### Slice 1: Runnable Local Registry Skeleton

The first implementation slice should produce a minimal vertical path through the chosen stack before package installation behavior is added.

Success criteria:

1. The Rust workspace exists with `skillmgr-core`, `skillmgr-cli`, and `skillmgr-server` crates.
2. `skillmgr init` creates the platform-appropriate application data directory and initializes `registry.sqlite`.
3. `skillmgr status` reports an empty local registry state without requiring any installed packages.
4. `skillmgr serve` starts a loopback server with a working `/api/status` endpoint backed by the same core status behavior.
5. The repository documents the actual build, test, and run commands introduced by the slice.

Deferred from this slice:

- Package installation from external sources.
- Canonical package import and export behavior.
- Publishing and immutable version enforcement.
- Search indexes and semantic search.
- Adoption and sync conflict handling.
- React Web Frontend screens beyond what is needed to verify the local API is reachable.

### Slice 2: Canonical Package Model And Local Package Read Model

This slice adds the canonical package model and local persistence/read APIs. It does not add external-source installation.

Success criteria:

1. `skillmgr-core` defines a `Package` model with the MVP required fields where practical: `id`, `name`, `description`, `type`, `category`, `tags`, `scope`, `compatibility`, `version`, `content`.
2. `PackageType` supports at least `skill` and `mcp-server`; `PackageScope` supports `user`, `project`, and `both`. Only `skill` is fully exercised this slice; `mcp-server` is representable for later metadata/search.
3. SQLite schema stores the package fields, with migrations kept deterministic for tests.
4. Core APIs support creating a package, getting a package by id, and listing packages. These are local-only; no external-source install.
5. `skillmgr list` and `skillmgr show <id>` expose the read model from the CLI.
6. `GET /api/packages` and `GET /api/packages/:id` (404 for a missing id) expose the read model over HTTP, reusing core behavior.
7. The slice does not implement install, publish/immutability, search, adoption, sync/export, or a React UI.

Deferred from this slice:

- GitHub/external-source installation and imported package snapshots.
- Publishing and immutable version enforcement.
- Search indexes and semantic search.
- Adoption, sync/export, and conflict handling.
- React Web Frontend.

### Slice 3: Local Canonical Package Add

This slice adds local package authoring/import from a canonical package directory. It exercises real package creation through the CLI and HTTP API without adding network source resolution or imported snapshots.

Canonical package directory format:

- `skill.toml` stores package metadata.
- `content.md` stores unrestricted skill content.
- Extra files and directories are ignored in this slice.
- `skill.toml` is fixed for Slice 3 local package add. Local directory import fully supports only `type = "skill"` in this slice, even though the core model can represent `mcp-server`.
- Unknown fields in `skill.toml` are errors, not ignored.
- Local package add creates a draft package record, not a published version.
- Local package add stores package content in SQLite through the current package model. It does not create a file-system package snapshot in this slice.

Required `skill.toml` fields:

- `id`
- `name`
- `type`
- `category`
- `scope`
- `version`

Optional `skill.toml` fields and defaults:

- `description = ""`
- `tags = []`
- `compatibility = ""`

Validation:

- `id` must be a non-empty ASCII lowercase slug matching `[a-z0-9][a-z0-9._-]*`.
- `name` and `category` must be non-empty after trimming surrounding whitespace.
- `tags` must not contain empty values. Tags are trimmed, validated as lowercase slugs, deduplicated, and kept in first-seen order.
- `version` must be valid SemVer.
- `compatibility` remains an opaque string in this slice.
- `content.md` must be non-empty after trimming surrounding whitespace.
- Manifest string fields and tags are stored after trimming surrounding whitespace.
- `content.md` is stored as written; trimming is used only to reject empty content.
- Frontmatter in `content.md` is allowed but not parsed in this slice.
- `skillmgr add <path-to-dir>` does not initialize the registry implicitly; users must run `skillmgr init` first.
- `skillmgr add <path-to-dir>` and `POST /api/packages` use the same package validation rules.

Error behavior:

- Core package creation distinguishes validation errors, duplicate ids, and uninitialized registry errors so CLI and HTTP can report them accurately.
- Local package loading distinguishes a non-directory package path, missing `skill.toml`, and missing `content.md`.
- `POST /api/packages` returns `400` for validation errors and uninitialized registry errors.
- `POST /api/packages` returns `409` for duplicate package ids.
- `POST /api/packages` returns `201` with the created package JSON on success.
- `skillmgr add <path-to-dir>` prints `Added draft package <id> (<version>)` on success.
- Duplicate id CLI errors should state that package creation is insert-only in this slice.

Success criteria:

1. `skillmgr-core` can load a `Package` from a local package directory containing `skill.toml` and `content.md`.
2. Missing required manifest fields, unsupported `type` or `scope`, invalid `id`, invalid `name`, invalid `category`, invalid `tags`, invalid `version`, missing `content.md`, and empty `content.md` produce clear errors.
3. `type` is required explicitly and is not defaulted to `skill`.
4. `skillmgr add <path-to-dir>` loads the local canonical directory and inserts the package.
5. Package creation remains insert-only; an existing package id is a conflict/error.
6. `POST /api/packages` accepts JSON in the existing `Package` shape and creates a draft package record.
7. HTTP package creation returns `201` with the package JSON on success, `400` for invalid input or an uninitialized registry, `409` for duplicate ids, and `500` for unexpected internal errors.
8. Existing `list`, `show`, `GET /api/packages`, and `GET /api/packages/:id` behavior continues to work.

Implementation notes:

- Package validation should live in the core layer as an explicit shared validation function used by package creation and local package loading.
- The local canonical directory loader should be a public core API, such as `load_package_from_dir(path: &Path)`.
- TOML parsing and canonical directory rules belong in `skillmgr-core`, not in the CLI.
- Avoid introducing a complex CLI integration test harness solely for `skillmgr add`; keep the CLI thin and cover package loading and creation rules in core tests.

Test coverage:

- Core tests cover valid local package loading, missing `skill.toml`, missing `content.md`, unsupported type, unsupported scope, invalid id, invalid SemVer, empty content, unknown manifest fields, tag trimming, and tag deduplication.
- Server router tests cover `POST /api/packages` success (`201`), invalid package input (`400`), duplicate id (`409`), and uninitialized registry (`400`).
- Existing core, CLI, and server behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- GitHub/external-source installation.
- Imported package snapshots and upstream metadata.
- Publishing and immutable version lifecycle.
- Search indexes and semantic search.
- Adoption, sync/export, and conflict handling.
- React Web Frontend.
- Scripts/assets handling beyond ignoring extra files.

### Slice 4: Draft Publish Lifecycle

This slice adds the first publish lifecycle needed by search, project pinning, and sync. It does not introduce multi-version package history yet; publishing marks the current package record immutable in place.

Lifecycle model:

- Packages created by `skillmgr add <path-to-dir>` or `POST /api/packages` start as `draft`.
- `skillmgr publish <id>` changes a draft package to `published`.
- `POST /api/packages/:id/publish` changes a draft package to `published`.
- Published packages are immutable in this slice: creation with the same id still conflicts, and later edit/update commands are not introduced.
- Publishing is idempotent for an already published package and returns the existing published package.
- `published_at` is set when a draft is first published and is not changed by repeated publish calls.
- The existing `version` field is the published version once the package is published.
- Only `type = "skill"` can be published in this slice. Other package types remain representable for metadata/search later, but are not publishable yet.

Storage:

- Add package lifecycle columns to SQLite:
  - `status TEXT NOT NULL DEFAULT 'draft'`
  - `published_at TEXT NULL`
- Existing rows migrate as `draft`.
- `Package` JSON includes `status` and `published_at`.

Error behavior:

- Publishing a missing package returns not found.
- Publishing an uninitialized registry reports the registry is not initialized.
- Publishing an unsupported package type returns a validation error.
- `POST /api/packages/:id/publish` returns `200` with the package JSON on success or idempotent already-published publish.
- `POST /api/packages/:id/publish` returns `404` when the package id is missing.
- `POST /api/packages/:id/publish` returns `400` for uninitialized registry or unsupported package type.
- Unexpected internal failures return `500`.
- `skillmgr publish <id>` prints `Published package <id> (<version>)` on success.

Success criteria:

1. `skillmgr-core` models package status as `draft` or `published` and persists it.
2. Packages created through local add, core create, or `POST /api/packages` default to `draft`.
3. Core exposes a publish API that marks draft skill packages as published and sets `published_at`.
4. Re-publishing an already published package returns success without changing `published_at`.
5. `skillmgr publish <id>` publishes a package and reports a stable success line.
6. `POST /api/packages/:id/publish` publishes through the same core behavior.
7. Existing `list`, `show`, `GET /api/packages`, and `GET /api/packages/:id` include lifecycle fields and continue to work.

Implementation notes:

- Keep the lifecycle in the current `packages` table; do not introduce package version history in this slice.
- Use a small status enum in the core model rather than loose strings throughout the code.
- Keep CLI and HTTP as thin wrappers over core publish behavior.

Test coverage:

- Core tests cover default draft creation, publishing a draft skill, idempotent publish preserving `published_at`, missing package, uninitialized registry, unsupported package type, and persistence through get/list.
- Server router tests cover `POST /api/packages/:id/publish` success (`200`), idempotent success (`200`), missing id (`404`), uninitialized registry (`400`), and unsupported type (`400`).
- Existing core, CLI, and server behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Multi-version package history.
- Editing draft packages.
- Project pinning.
- Search indexes and semantic search.
- GitHub/external-source installation.
- Adoption, sync/export, and conflict handling.
- React Web Frontend.

### Slice 5: Keyword-Only Search

This slice adds the first usable search path over the local registry. It implements keyword-only search with hard filtering by published status, leaving FTS5, semantic vectors, behavior signals, project pins, and override resolution for later slices.

Search behavior:

- `skillmgr search <query>` searches published packages only.
- `GET /api/search?q=<query>` searches published packages only.
- Draft packages are not returned by search.
- Empty or whitespace-only queries are invalid.
- Search matches case-insensitively against `id`, `name`, `description`, `category`, `tags`, `compatibility`, and `content`.
- Results are ordered by a deterministic lightweight ranking:
  1. exact `id` match
  2. exact `name` match
  3. prefix match in `id` or `name`
  4. substring match in `id`, `name`, `description`, `category`, `tags`, `compatibility`, or `content`
  5. tie-break by `name`, then `id`
- Search returns full package JSON in this slice, matching the existing package read model.
- Search is local-only and does not require an embedding provider.

Error behavior:

- Searching an uninitialized registry returns an empty result set, matching existing list behavior.
- Empty queries return a validation error.
- `GET /api/search?q=` or missing `q` returns `400`.
- Unexpected internal failures return `500`.

Success criteria:

1. `skillmgr-core` exposes a keyword search API over published packages.
2. `skillmgr search <query>` prints matching package JSON.
3. `GET /api/search?q=<query>` returns matching package JSON.
4. Draft packages are excluded from search results.
5. Search is case-insensitive and covers id, name, description, category, tags, compatibility, and content.
6. Result ordering is deterministic and follows the ranking rules above.
7. Existing package create, publish, list, show, and status behavior continues to work.

Implementation notes:

- Do not introduce SQLite FTS5 in this slice unless it is simpler than the current read-model search. A straightforward query/list plus Rust-side ranking is acceptable for the MVP slice.
- Keep search rules in `skillmgr-core`; CLI and HTTP should be thin wrappers.
- Add a small typed search error for invalid queries and internal errors where useful.

Test coverage:

- Core tests cover empty query rejection, uninitialized registry returning empty results, draft exclusion, published inclusion, case-insensitive matching across each searched field, deterministic ranking, and tie-breaking.
- Server router tests cover success (`200`), missing query (`400`), empty query (`400`), and uninitialized registry (`200` with an empty array).
- Existing core, CLI, and server behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- SQLite FTS5 indexes.
- Semantic search and vector backends.
- Behavior-signal reranking.
- Project declaration, pin, and override hard filters.
- Search result snippets or highlights.
- React Web Frontend search UI.

### Slice 6: Settings / Explicit Export Target Configuration

This slice adds a settings model and read/write persistence for `config.toml`, with explicit export target paths for Codex and Claude agent clients. Settings are independent from database initialization.

Settings model:

- `Settings { export_targets: ExportTargets }` with `ExportTargets { codex: Option<String>, claude: Option<String> }`.
- Serialized as TOML on disk (`config.toml`) and JSON over the HTTP API.
- Missing `config.toml` returns default empty settings (no targets configured), not an error.
- Writing settings creates the data directory if needed but does not initialize SQLite.

Export target path rules:

- Target paths are stored as strings, trimmed before storage.
- Empty or whitespace-only paths are rejected at validation time.
- This slice does not verify that target paths exist on disk.
- Do not create, delete, or write files inside export target paths in this slice.

CLI behavior:

- `skillmgr settings` prints current settings as pretty JSON.
- `skillmgr settings set-target <codex|claude> <path>` updates one target path and prints the resulting settings JSON.
- `skillmgr settings clear-target <codex|claude>` clears one target and prints the resulting settings JSON.
- Unknown target names produce a clear error.

HTTP behavior:

- `GET /api/settings` returns `200` + settings JSON (defaults when no `config.toml` exists).
- `PUT /api/settings` validates and persists full settings JSON, returns `200` + normalized settings JSON with trimmed paths.
- Empty target path → `400`.
- Internal errors → `500`.

Success criteria:

1. Core can read and write `config.toml` independently from SQLite.
2. Missing config returns default empty settings.
3. `skillmgr settings` shows current settings.
4. `skillmgr settings set-target` and `clear-target` update individual targets.
5. `GET /api/settings` and `PUT /api/settings` expose settings over HTTP.
6. Empty target paths produce validation errors in both CLI and HTTP paths.
7. Writing settings does not initialize the registry database.
8. Existing package, publish, and search behavior continues to work.

Implementation notes:

- Settings live in a new `settings` module in `skillmgr-core`.
- Use serde TOML for disk persistence; JSON serialization comes from the shared model.
- Keep CLI and HTTP handlers thin wrappers over core read/validate/write.

Test coverage:

- Core tests cover missing config defaults, write/read round trip, directory creation on write, partial target updates, target clearing, empty path rejection, whitespace trimming, and no SQLite side effect.
- Server tests cover GET defaults, PUT success with normalization, and PUT empty path 400.
- Existing behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Target path existence verification.
- Target discovery (detecting likely Codex/Claude directories).
- Sync/export that writes into export target paths.
- Adopted skill import from export targets.
- Per-client export adapter configuration beyond path.

### Slice 7: Minimal Local Sync / Export

This slice adds the first local synchronization path from the registry into
explicitly configured Codex and Claude export targets. It exports only
published `skill` packages and records managed files in a sync manifest.

Sync behavior:

- `skillmgr sync` exports published skill packages to configured targets.
- `POST /api/sync` runs the same core sync behavior and returns a sync report.
- Sync reads export targets from `config.toml`; it never guesses or discovers
  target paths in this slice.
- If no export targets are configured, sync returns a configuration error.
- Draft packages are skipped.
- Unsupported package types are skipped.
- Codex and Claude use the same minimal export adapter in this slice:
  `<target>/<package-id>/SKILL.md` contains the canonical package content.
- Export target and package directories are created as needed.

Manifest and safety behavior:

- The sync manifest is stored at `exports/sync-manifest.json` under the
  registry data directory.
- Manifest entries track target client, target root, package id, version,
  relative path, and content hash.
- Files listed in the previous manifest are managed local files and may be
  updated or removed by later syncs.
- Existing files that are not listed in the previous manifest are unmanaged and
  are not overwritten.
- Stale managed files are removed when their target/package is no longer part
  of the current sync plan.
- Sync reports exported files, removed files, skipped packages, and conflicts.

Success criteria:

1. Core sync rejects missing configured targets without writing to guessed paths.
2. Published skill packages export to configured Codex and Claude targets.
3. Draft packages are skipped.
4. Existing unmanaged files are reported as conflicts and are not overwritten.
5. Previously managed files are updated on later syncs.
6. Stale managed files are removed when they are no longer in the sync plan.
7. `skillmgr sync` prints a JSON sync report.
8. `POST /api/sync` returns the same sync report over HTTP.
9. Existing package, publish, search, and settings behavior continues to work.

Test coverage:

- Core tests cover missing targets, published export, draft skipping,
  unmanaged conflict safety, managed update, stale removal, and manifest
  metadata changes that should not make a current file look stale.
- Server tests cover successful `POST /api/sync` and no-target `400` behavior.
- Existing behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Target discovery.
- Adoption/import of existing local skills.
- Project-level pins and override resolution.
- Per-client export format differences beyond `SKILL.md`.
- Full status conflict scanning.
- React Web Frontend sync UI.

### Slice 8: Local Source Install Snapshots

This slice adds the first installation path for external/package sources. It
uses the same canonical local package directory shape as Slice 3, but treats it
as an install operation: the source is imported into registry-owned storage
first and never synced directly into Codex or Claude.

Install behavior:

- `skillmgr install <source>` installs a local canonical package directory into
  the registry.
- `POST /api/install` accepts `{ "source": "<path>" }` and runs the same core
  install behavior.
- Install requires an initialized registry and does not implicitly run `init`.
- The source must contain `skill.toml` and `content.md`.
- Installed packages are created as drafts.
- Duplicate package ids are conflicts.
- Installed package JSON includes optional `upstream` metadata with source,
  kind, path, commit, and imported_at fields.

Snapshot behavior:

- Install copies the canonical source files into
  `<data-dir>/packages/<package-id>/<version>/`.
- The snapshot currently includes `skill.toml` and `content.md`.
- Sync/export continues to read from the registry package record; it does not
  sync directly from the source path.

Success criteria:

1. Core install imports a local canonical source into the initialized registry.
2. Core install writes a registry-owned snapshot for the imported package.
3. Installed package records persist upstream metadata.
4. Duplicate package ids return a conflict and do not replace the existing
   package.
5. Uninitialized registries reject install before writing a snapshot.
6. `skillmgr install <source>` reports the installed draft package and snapshot
   path.
7. `POST /api/install` returns `201` plus package and snapshot data on success.
8. Existing package, publish, search, settings, and sync behavior continues to
   work.

Test coverage:

- Core tests cover successful local install, snapshot files, upstream metadata
  persistence, duplicate id rejection, and uninitialized registry rejection.
- Server tests cover successful `POST /api/install`, duplicate `409`, and
  uninitialized `400`.
- Existing behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Commit hash detection for local git repositories.
- Upgrade/reinstall flows.
- Multi-version package history.
- Installing package trees with additional assets beyond `skill.toml` and
  `content.md`.

### Slice 9: Git / GitHub Source Install

This slice extends `skillmgr install <source>` and `POST /api/install` so the
same install entrypoint can import from Git and GitHub sources in addition to
local directories.

Install behavior:

- Sources beginning with `https://github.com/`, `http://github.com/`,
  `git@github.com:`, `file://`, or ending in `.git` are treated as Git sources.
- Git sources are cloned into a temporary directory with `git clone --depth 1`.
- GitHub URLs in the form
  `https://github.com/<owner>/<repo>/tree/<branch>/<path>` resolve the package
  path under the cloned repository.
- The package is loaded from the resolved package directory, then copied into
  the same registry-owned snapshot layout used by Slice 8.
- Upstream metadata stores the original source string, source kind (`github` or
  `git`), resolved package path, cloned commit, and imported_at timestamp.
- Temporary clone directories are removed after install.

Success criteria:

1. Core install can import from a Git source and persist the resolved commit.
2. Git/GitHub installs still create registry-owned snapshots and draft package
   records.
3. Invalid or unsupported install sources produce clear errors.
4. CLI and HTTP continue using the same `install` entrypoint.
5. Existing local install, package, publish, search, settings, and sync behavior
   continues to work.

Test coverage:

- Core tests cover Git install through a local `file://` repository, including
  commit metadata and snapshot creation.
- Server tests cover empty source validation.
- Existing behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Branch/ref selection beyond the default clone behavior.
- Full GitHub URL handling for blob/raw URLs.
- Private repository credential management.
- Upgrade/reinstall flows.
- Multi-version package history.

### Slice 10: Local Skill Adoption

This slice adds adoption of existing local Codex/Claude skills from configured
export targets. Adoption imports unmanaged `SKILL.md` files into the registry
and records ownership in the sync manifest so future sync operations can manage
those files safely.

Adoption behavior:

- `skillmgr adopt` scans configured Codex and Claude export targets.
- `POST /api/adopt` runs the same core adoption behavior.
- Adoption requires an initialized registry and at least one configured export
  target.
- A local skill is discovered as `<target>/<package-id>/SKILL.md`.
- Already-managed manifest paths are skipped.
- Existing package ids are skipped rather than overwritten.
- Adopted packages are created as draft `skill` packages with category
  `adopted`, tag `adopted`, version `0.1.0`, and content from `SKILL.md`.
- Adoption writes a sync manifest entry for each adopted file.

Success criteria:

1. Core adoption imports unmanaged local `SKILL.md` files into the registry.
2. Core adoption records sync manifest ownership for adopted files.
3. Existing package ids are skipped without mutation.
4. Already-managed files are skipped.
5. Uninitialized registries and missing export targets return clear errors.
6. `skillmgr adopt` prints a JSON adoption report.
7. `POST /api/adopt` returns the same adoption report over HTTP.
8. Existing install, package, publish, search, settings, and sync behavior
   continues to work.

Test coverage:

- Core tests cover successful adoption, manifest entry creation, duplicate id
  skipping, already-managed skipping, uninitialized registry rejection, and
  missing-target rejection.
- Server tests cover successful `POST /api/adopt` and no-target `400`.
- Existing behavior remains covered by `cargo test --workspace`.

Deferred from this slice:

- Interactive ignore/archive workflows.
- Parsing metadata out of existing `SKILL.md` front matter.
- Project-level adoption and override declarations.
- Conflict UI for name collisions.
