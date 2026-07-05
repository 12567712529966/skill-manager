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

## Local Deployment

Use local mode when one machine owns its own registry and exports skills into
that same machine's Codex or Claude skill directories.

Build everything from source:

```bash
cargo build --workspace
cd web
npm install
npm run build
cd ..
```

Initialize a local registry store:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry init
```

Start the local Web UI and API:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry serve --addr 127.0.0.1:3000
```

Open:

```text
http://127.0.0.1:3000
```

Configure local export targets, then sync published skills:

```bash
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target codex ~/.codex/skills
cargo run -p skillmgr-cli -- --data-dir ./my-registry settings set-target claude ~/.claude/skills
cargo run -p skillmgr-cli -- --data-dir ./my-registry sync
```

Local sync writes:

```text
<target>/<package-id>/SKILL.md
```

and tracks managed files in:

```text
<data-dir>/exports/sync-manifest.json
```

Files that already exist but are not tracked by the manifest are treated as
unmanaged and are not overwritten.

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

## Cloud Deployment and Client Pull

`skillmgr serve` supports two Registry Serving Modes: **local** (default) for
single-machine use, and **cloud** for an Authoritative Registry shared across
multiple client machines.

### Local vs Cloud Mode

| Capability | Local Mode | Cloud Mode |
|---|---|---|
| Registry management (install, publish, rollback, search) | yes | yes |
| Web UI package browsing and lifecycle | yes | yes |
| Local Sync (export to machine-local targets) | yes | no |
| Adoption (import from machine-local targets) | yes | no |
| Export Target editing in Web UI | yes | no |
| `/api/*` authentication | none | single-token |

In cloud mode, the Web UI hides machine-local operations (Sync, Adopt, Export
Targets) and shows a hint to use the client-side `skillmgr cloud pull` command
instead.

### Cloud Server Layout

A production cloud deployment should keep the registry store, release files,
logs, and token separate:

```text
/root/skill-manager-deploy/
├── current -> releases/<timestamp>
├── releases/
├── data/
├── logs/
├── cloud-token
└── skillmgrctl.sh
```

The important persistent directory is `data/`. Back it up as a unit and do not
replace it during code releases.

### Build a Release Package

From the local project parent directory:

```bash
tar \
  --exclude='.git' \
  --exclude='.ccb' \
  --exclude='target' \
  --exclude='web/node_modules' \
  --exclude='my-registry' \
  -czf /tmp/skill-manager-src.tgz \
  -C /Users/liangmingyang/project \
  skill-manager
```

Upload the archive to the server, for example:

```text
/root/skill-manager-deploy/incoming/skill-manager-src.tgz
```

This repository also includes helper scripts used for the Tencent Cloud
deployment:

```bash
scripts/package-tencent-cloud-release.sh
scripts/tencent-cloud-deploy-release.sh
```

See [DEPLOY_TENCENT_CLOUD.md](DEPLOY_TENCENT_CLOUD.md) for the exact Tencent
Cloud release flow, nginx notes, rollback steps, and pitfalls found during the
2-core/4GB deployment.

### Start the Cloud Server

Cloud mode requires a token. Keep it in a restricted file or process manager
environment, not in shell history:

```bash
BASE=/root/skill-manager-deploy
BIN="$BASE/current/target/release/skillmgr"
DATA="$BASE/data"
ADDR="127.0.0.1:39081"
TOKEN_FILE="$BASE/cloud-token"

"$BIN" --data-dir "$DATA" init || true

nohup env SKILLMGR_TOKEN="$(cat "$TOKEN_FILE")" \
  "$BIN" --data-dir "$DATA" serve --addr "$ADDR" --mode cloud \
  > "$BASE/logs/skillmgr.log" 2>&1 &
```

All `/api/*` requests in cloud mode require the header:

```text
Authorization: Bearer your-secret-token
```

`/api/mode` is public so the Web UI can detect whether the server is in local
or cloud mode.

### Reverse Proxy Protection

For production, run `skillmgr serve` behind a reverse proxy (nginx, Caddy, etc.)
that provides HTTPS termination and optional outer access control. Bind
`skillmgr` to `127.0.0.1:<port>` and expose only the reverse proxy publicly.

Example nginx location block:

```nginx
location / {
    proxy_pass http://127.0.0.1:39081;
    proxy_http_version 1.1;
    proxy_set_header Host $host;
    proxy_set_header X-Real-IP $remote_addr;
    proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
    proxy_set_header X-Forwarded-Proto $scheme;
}
```

If the Web UI is used as a private admin console, nginx may inject the bearer
token before proxying to the backend. That is convenient for a trusted private
deployment, but a long-term multi-user deployment should use a proper login or
token entry flow instead.

Current Tencent Cloud deployment:

```text
Web UI:       http://wenfengyang.online/
Backend bind: 127.0.0.1:39081
Data dir:     /root/skill-manager-deploy/data
Mode:         cloud
```

### Local Client Pull From Cloud

Client machines consume published skills from the Authoritative Registry using
the CLI. The cloud registry remains the source of truth; local clients only
pull published skills into local Codex or Claude skill directories.

Configure a machine-local pull profile:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud config set-server http://wenfengyang.online
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud config set-target codex ~/.codex/skills
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud config set-target claude ~/.claude/skills
```

Set a token if your reverse proxy does not inject auth:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud config set-token "$SKILLMGR_TOKEN"
```

Preview the pull:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud pull --dry-run
```

Apply the pull:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud pull
```

Pull only one target:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud pull --target codex
```

Machine-readable output:

```bash
cargo run -p skillmgr-cli -- --data-dir ./client-registry cloud pull --json
```

Cloud Pull fetches:

```text
GET <server-url>/api/published
```

and exports only published `skill` packages. Draft packages and non-skill
packages are not exported. The client tracks managed files in:

```text
<client-data-dir>/exports/pull-manifest.json
```

That manifest lets later pulls update changed skills and remove previously
managed files that are no longer published, while preserving unmanaged local
files.

### Push Local Codex User Skills To Cloud

For bootstrapping or one-off migration, sync the current machine's user-level
Codex skills into the cloud registry:

```bash
scripts/sync-codex-user-skills-to-cloud.py --dry-run
scripts/sync-codex-user-skills-to-cloud.py
```

Defaults:

```text
skills dir: /Users/liangmingyang/.codex/skills
cloud URL:  http://wenfengyang.online
```

If direct API calls require a token:

```bash
scripts/sync-codex-user-skills-to-cloud.py --token "$SKILLMGR_TOKEN"
```

The script creates each local `*/SKILL.md` as a cloud package and publishes it.
It skips duplicate creates and continues across per-skill failures.

### Interaction Model

Use local mode when a single machine is the source of truth:

```text
local registry -> local sync -> ~/.codex/skills and ~/.claude/skills
```

Use cloud mode when the server is the source of truth:

```text
cloud registry -> /api/published -> local cloud pull -> local agent skill dirs
```

In cloud mode, do registry management on the cloud Web UI or cloud API:

```text
install/import -> publish -> rollback/search/manage versions
```

Do local file materialization on each client machine:

```text
cloud config -> cloud pull --dry-run -> cloud pull
```

Avoid editing pulled `SKILL.md` files directly. If a skill should change, update
and publish it in the cloud registry, then pull again on each client.

Run these for command-specific help:

```bash
cargo run -p skillmgr-cli -- cloud --help
cargo run -p skillmgr-cli -- cloud config --help
cargo run -p skillmgr-cli -- cloud pull --help
```

### Backup

Back up the entire Cloud Registry Store data directory as a unit:

```bash
tar -czf registry-backup-$(date +%Y%m%d).tar.gz ./cloud-registry
```

This captures the SQLite database, package snapshots, configuration, and
manifests in one consistent archive. Restore by extracting the directory and
pointing `--data-dir` at it.

## More Documentation

- [Usage Guide](docs/usage.md)
- [MVP Spec](docs/mvp-spec.md)
- [Architecture Decisions](docs/adr)
