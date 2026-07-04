# skill-manager

`skillmgr` is a local-first Agent Skill registry for managing Codex and Claude
skills from a CLI or local Web UI. It supports installing, drafting, publishing,
searching, exporting, syncing, and adopting skills.

## Requirements

- Rust and Cargo, recommended 1.96+
- Node.js and npm, only needed for building the Web UI
- Git, needed when installing from Git or GitHub sources

Run commands from the repository root.

## Quick Start

Initialize a local registry:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
```

Check registry status:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
```

List packages:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry list
```

## Import Skills

### Canonical Package Directory

Create a package directory with `skill.toml` and `content.md`:

```text
my-skill/
├── skill.toml
└── content.md
```

Minimal `skill.toml`:

```toml
id = "my-skill"
name = "My Skill"
type = "skill"
category = "coding"
scope = "user"
version = "0.1.0"
```

Import it as a draft package:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry add ./my-skill
```

You can also use `install`, which snapshots the source under the registry data
directory and records upstream metadata:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry install ./my-skill
```

### GitHub / Git Sources

Install from a GitHub repository:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/user/repo
```

If the repository contains a canonical package at a subdirectory, use a GitHub
tree URL:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/user/repo/tree/main/path/to/package
```

### Compatibility Importer

For repositories that use the common `skills/*/SKILL.md` layout, `install`
automatically scans direct children under `skills/` and imports each
`SKILL.md` as a draft package.

Example:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/obra/superpowers
```

Each imported skill becomes a draft package with:

- `id` from the skill directory name
- `name` and `description` from YAML frontmatter when present
- `category = "imported"`
- `tags = ["imported"]`
- upstream path like `skills/<id>`

Duplicate or invalid skills are skipped individually and reported without
aborting the whole batch.

## Publish and Search

Publish a draft skill:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish my-skill
```

Search published skills:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry search "rust coding"
```

Search only returns `published` packages. Draft packages are visible in list and
detail views but are not included in search results.

## Configure Export Targets

Set Codex and Claude skill directories:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target codex ~/.codex/skills
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target claude ~/.claude/skills
```

View settings:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings
```

Clear a target:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings clear-target codex
```

## Sync and Adopt

Sync published skills to configured export targets:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
```

Sync writes each published skill to:

```text
<target>/<package-id>/SKILL.md
```

Managed files are tracked in `exports/sync-manifest.json`. Unmanaged target
files are not overwritten.

Adopt existing local `SKILL.md` files from configured targets into the registry:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
```

## Web UI

Build the frontend:

```bash
cd web
npm install
npm run build
cd ..
```

Start the local server:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

Open:

```text
http://127.0.0.1:3000
```

The Web UI supports package browsing, install/import, publish, search, settings,
sync, adopt, version rollback, and project declaration checks.

## Project Pins

Projects can declare required package versions in `.skillmgr/config.toml`:

```toml
[[packages]]
id = "my-skill"
version = "0.1.0"

[[packages]]
id = "another-skill"
version = "2.0.0"
```

The Web UI shows missing pins, version mismatches, unpublished pins, and
conflicts for the current project declaration.

## Common Commands

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
cargo run -p skillmgr-cli -- --data-dir ./my-registry status
cargo run -p skillmgr-cli -- --data-dir ./my-registry list
cargo run -p skillmgr-cli -- --data-dir ./my-registry show my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry add ./my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry install ./my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry install https://github.com/user/skill-repo
cargo run -p skillmgr-cli -- --data-dir ./my-registry publish my-skill
cargo run -p skillmgr-cli -- --data-dir ./my-registry search "query"
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target codex ~/.codex/skills
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings clear-target claude
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
cargo run -p skillmgr-cli -- --data-dir ./my-registry adopt
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

## More Documentation

- [Usage Guide](docs/usage.md)
- [MVP Spec](docs/mvp-spec.md)
- [Architecture Decisions](docs/adr)
