# Tencent Cloud Deployment Notes

This document records the deployment performed from the local `skill-manager`
workspace to the Tencent Cloud Linux server via OrcaTerm.

## Safety Policy Used

- Did not modify existing nginx, Docker, pm2, PostgreSQL, or other running
  services.
- Did not bind to public ports such as `80`, `443`, `3000`, `8080`, or `13700`.
- Deployed into a new isolated directory:
  `/root/skill-manager-deploy`
- Started `skillmgr` on loopback only behind nginx:
  `127.0.0.1:39081`
- Added one isolated nginx server block for public port `39080`; existing
  nginx services on `80`, `13700`, and other ports were not changed.

## Pitfalls To Avoid

- Do not deploy directly into existing service directories such as
  `/root/sub2api-deploy`, `/root/clash`, `/root/.pm2`, nginx sites, or Docker
  compose directories. Use a new isolated directory.
- Do not bind the app to `0.0.0.0` during the first deployment. Start with
  `127.0.0.1:<unused-port>` and verify locally first.
- Do not reuse common ports without checking:

  ```bash
  ss -ltnp
  ```

- Do not run Rust release builds with high parallelism on this server. It is a
  2-core, 4GB machine. Use:

  ```bash
  CARGO_BUILD_JOBS=1 cargo build --release -p skillmgr-cli -j1
  ```

- Do not use `npm ci --omit=optional` for this Vite/Rollup Web UI. Rollup needs
  its Linux native optional dependency.
- If packaging from macOS, remove AppleDouble metadata files before building on
  Linux:

  ```bash
  find . -name '._*' -print -delete
  ```

- OrcaTerm may disconnect during long builds. Prefer idempotent commands and
  keep deployment under a stable directory/symlink so work can resume:

  ```bash
  /root/skill-manager-deploy/current
  ```

- Do not configure nginx reverse proxy until the loopback service has passed
  local health checks. For this deployment, nginx listens on public `39080`
  and proxies only to `127.0.0.1:39081`.
- Do not create a systemd service until the app has run successfully with
  `nohup` and `curl` verification. This deployment used a lightweight helper
  script first.
- Do not put cloud auth tokens directly into shell history if later switching to
  cloud mode. Prefer environment files or restricted config files.
- Make sure DNS points at the real Tencent Cloud public IP. At verification
  time the server public IP was `43.130.230.135`, but public DNS for
  `wenfengyang.online` returned `198.18.0.27`, so
  `http://wenfengyang.online:39080` cannot work until the A record is corrected.
  `198.18.0.0/15` is not a normal public website hosting address.

## Local Source Package

From the local project parent directory, a small source archive was created:

```bash
tar \
  --exclude='.git' \
  --exclude='.ccb' \
  --exclude='target' \
  --exclude='web/node_modules' \
  --exclude='my-registry' \
  -czf /tmp/skill-manager-deploy-src.tgz \
  -C /Users/liangmingyang/project \
  skill-manager
```

The archive was about `199K`, then uploaded to the server as base64 and decoded
to:

```bash
/tmp/skill-manager-deploy-src.tgz
```

## Server Probe

Before deployment, the server was checked for OS, resources, existing listeners,
running services, and build tools:

```bash
pwd
whoami
hostname
date
cat /etc/os-release | sed -n '1,8p'
free -h
df -h / /root
ss -tulpn | sed -n '1,80p'
ps -eo pid,ppid,cmd --sort=pid | grep -E 'node|python|java|nginx|caddy|docker|pm2|cargo|skillmgr|clash|sub2api|uvicorn|gunicorn' | grep -v grep
for c in git curl wget tar gzip unzip xz cc gcc clang make rustc cargo node npm pnpm systemctl nginx docker docker-compose pm2; do
  printf '%-16s' "$c"
  command -v "$c" || echo missing
done
```

The server already had Rust, Node, nginx, Docker, and pm2 available.

## Release Layout

The archive was extracted into a timestamped release directory:

```bash
BASE=/root/skill-manager-deploy
TS=$(date +%Y%m%d-%H%M%S)
REL=$BASE/releases/$TS

mkdir -p "$REL" "$BASE/data" "$BASE/logs"
tar -xzf /tmp/skill-manager-deploy-src.tgz -C "$REL" --strip-components=1
ln -sfn "$REL" "$BASE/current"
```

## Build Steps

The Web UI was built first:

```bash
cd /root/skill-manager-deploy/current/web
rm -rf node_modules
npm ci
npm run build
```

Then the Rust CLI/server binary was built with one job to stay friendly to the
2-core, 4GB server:

```bash
cd /root/skill-manager-deploy/current
CARGO_BUILD_JOBS=1 cargo build --release -p skillmgr-cli -j1
```

The resulting binary:

```bash
/root/skill-manager-deploy/current/target/release/skillmgr
```

## Issues Encountered

### Missing Rollup Optional Dependency

The first Web UI build failed because `npm ci --omit=optional` skipped Rollup's
Linux native optional package:

```text
Cannot find module @rollup/rollup-linux-x64-gnu
```

Fix:

```bash
cd /root/skill-manager-deploy/current/web
rm -rf node_modules
npm ci
npm run build
```

### AppleDouble Files From macOS Archive

The Rust build failed because macOS AppleDouble files were included in the
archive, and `sqlx::migrate!` tried to parse a file such as:

```text
._0002_add_package_fields.sql
```

Fix in the release directory:

```bash
cd /root/skill-manager-deploy/current
find . -name '._*' -print -delete
CARGO_BUILD_JOBS=1 cargo build --release -p skillmgr-cli -j1
```

## Initial Local Smoke Test

The registry was first initialized and started on loopback only for a local
smoke test:

```bash
BASE=/root/skill-manager-deploy
BIN="$BASE/current/target/release/skillmgr"
DATA="$BASE/data"
ADDR="127.0.0.1:39080"

mkdir -p "$DATA" "$BASE/logs"
"$BIN" --data-dir "$DATA" init || true

nohup "$BIN" --data-dir "$DATA" serve --addr "$ADDR" \
  > "$BASE/logs/skillmgr.log" 2>&1 &
echo $! > "$BASE/skillmgr.pid"
```

Initial local verification:

```bash
curl -sS http://127.0.0.1:39080/api/status
ss -ltnp | grep ':39080 '
```

The initial local-mode status included:

```json
{
  "initialized": true,
  "mode": "local",
  "package_count": 0
}
```

Current cloud-mode backend shape:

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
echo $! > "$BASE/skillmgr.pid"
```

The cloud token is stored at:

```bash
/root/skill-manager-deploy/cloud-token
```

The file is restricted to root:

```text
-rw------- root root /root/skill-manager-deploy/cloud-token
```

Do not print the token in shared logs. To view it on the server:

```bash
/root/skill-manager-deploy/skillmgrctl.sh token
```

## Nginx Exposure

The public nginx entrypoint was added as:

```bash
/etc/nginx/conf.d/skillmgr-39080.conf
```

Config shape:

```nginx
server {
    listen 39080;
    listen [::]:39080;
    server_name wenfengyang.online www.wenfengyang.online _;

    access_log /var/log/nginx/skillmgr-39080.access.log;
    error_log /var/log/nginx/skillmgr-39080.error.log;

    location / {
        proxy_pass http://127.0.0.1:39081;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
    }
}
```

Validation:

```bash
nginx -t
systemctl reload nginx
curl -i http://127.0.0.1:39080/api/mode
curl -i -H 'Host: wenfengyang.online:39080' \
  http://43.130.230.135:39080/api/mode
```

Expected mode response:

```json
{"mode":"cloud"}
```

Unauthenticated API calls should return `401 Unauthorized`:

```bash
curl -i http://127.0.0.1:39080/api/status
```

Authenticated API calls should return `200 OK`:

```bash
TOKEN=$(cat /root/skill-manager-deploy/cloud-token)
curl -i -H "Authorization: Bearer $TOKEN" \
  http://127.0.0.1:39080/api/status
```

Port `80` was later pointed at the same cloud backend so this URL loads the
Web UI:

```text
http://wenfengyang.online/
```

Because the backend is in cloud mode, nginx currently injects the cloud token
when proxying to `127.0.0.1:39081`:

```nginx
proxy_set_header Authorization "Bearer ..."; # skillmgr-cloud-token
```

This is a pragmatic admin-console deployment shortcut. A better long-term Web
UI shape is a token login flow in the frontend instead of nginx holding the
token.

## Management Script

A helper script was created at:

```bash
/root/skill-manager-deploy/skillmgrctl.sh
```

Useful commands:

```bash
/root/skill-manager-deploy/skillmgrctl.sh status
/root/skill-manager-deploy/skillmgrctl.sh logs
/root/skill-manager-deploy/skillmgrctl.sh stop
/root/skill-manager-deploy/skillmgrctl.sh start
/root/skill-manager-deploy/skillmgrctl.sh restart
/root/skill-manager-deploy/skillmgrctl.sh token
```

## Final State

- Service PID after cloud-mode switch: `1122743`
- Public nginx listen address: `0.0.0.0:39080` and `[::]:39080`
- Backend listen address: `127.0.0.1:39081`
- Data directory: `/root/skill-manager-deploy/data`
- Logs: `/root/skill-manager-deploy/logs/skillmgr.log`
- Nginx access log: `/var/log/nginx/skillmgr-39080.access.log`
- Nginx error log: `/var/log/nginx/skillmgr-39080.error.log`
- Deployment size after build: about `651M`

The final listener check showed existing public services still present and
unchanged, while `skillmgr` only listened locally behind nginx:

```text
0.0.0.0:39080 users:(("nginx", ...))
[::]:39080 users:(("nginx", ...))
127.0.0.1:39081 users:(("skillmgr", pid=1122743, fd=6))
```

## Remaining DNS Step

To make this exact URL work:

```text
http://wenfengyang.online:39080
```

update the DNS A record for `wenfengyang.online` to:

```text
43.130.230.135
```

Current observed public DNS result:

```text
wenfengyang.online A 198.18.0.27
```

After DNS propagates, verify from outside the server:

```bash
dig +short wenfengyang.online A
curl -i http://wenfengyang.online:39080/api/mode
```

## Repeatable Release Script

Two scripts now make future releases repeatable:

```text
scripts/package-tencent-cloud-release.sh
scripts/tencent-cloud-deploy-release.sh
```

The first script runs locally and creates a clean source package. The second
script runs on the Tencent Cloud server and turns that package into a new
release under `/root/skill-manager-deploy/releases/<timestamp>`.

### 1. Package Locally

From the local repository root:

```bash
./scripts/package-tencent-cloud-release.sh
```

The script prints the generated archive path, for example:

```text
/Users/liangmingyang/project/skill-manager/.deploy/skill-manager-src-20260705-211700.tgz
```

It excludes heavy or machine-local directories:

```text
.git
.ccb
.deploy
target
web/node_modules
my-registry
macOS AppleDouble files
```

### 2. Upload Package To Server

Put the archive on the server under:

```text
/root/skill-manager-deploy/incoming/
```

Recommended target filename:

```text
/root/skill-manager-deploy/incoming/skill-manager-src.tgz
```

If SSH is available:

```bash
scp .deploy/skill-manager-src-YYYYMMDD-HHMMSS.tgz \
  root@43.130.230.135:/root/skill-manager-deploy/incoming/skill-manager-src.tgz
```

If using OrcaTerm, upload the file to the same path with the file manager, or
upload it elsewhere and move it:

```bash
mkdir -p /root/skill-manager-deploy/incoming
mv /path/to/uploaded/skill-manager-src-YYYYMMDD-HHMMSS.tgz \
  /root/skill-manager-deploy/incoming/skill-manager-src.tgz
```

### 3. Install/Refresh The Server Deploy Script

Copy this repository file to the server:

```text
scripts/tencent-cloud-deploy-release.sh
```

Recommended server location:

```text
/root/skill-manager-deploy/tencent-cloud-deploy-release.sh
```

With SSH:

```bash
scp scripts/tencent-cloud-deploy-release.sh \
  root@43.130.230.135:/root/skill-manager-deploy/tencent-cloud-deploy-release.sh
ssh root@43.130.230.135 \
  'chmod +x /root/skill-manager-deploy/tencent-cloud-deploy-release.sh'
```

With OrcaTerm, upload it and then run:

```bash
chmod +x /root/skill-manager-deploy/tencent-cloud-deploy-release.sh
```

### 4. Deploy On Server

On the Tencent Cloud server:

```bash
/root/skill-manager-deploy/tencent-cloud-deploy-release.sh \
  /root/skill-manager-deploy/incoming/skill-manager-src.tgz
```

The script performs these steps:

```text
1. Extract package into /root/skill-manager-deploy/releases/<timestamp>
2. Delete macOS AppleDouble files
3. Run npm ci && npm run build in web/
4. Run CARGO_BUILD_JOBS=1 cargo build --release -p skillmgr-cli -j1
5. Switch /root/skill-manager-deploy/current to the new release
6. Rewrite /root/skill-manager-deploy/skillmgrctl.sh
7. Restart skillmgr on 127.0.0.1:39081 in cloud mode
8. Verify backend with the cloud token
9. Verify nginx by requesting http://127.0.0.1/api/status with Host header
```

The script preserves:

```text
/root/skill-manager-deploy/data
/root/skill-manager-deploy/cloud-token
/etc/nginx/conf.d/*.conf
```

It does not modify nginx. Keep the nginx token-injection lines in place when
serving the cloud-mode Web UI through port `80`.

### 5. Post-Deploy Checks

On the server:

```bash
/root/skill-manager-deploy/skillmgrctl.sh status
curl -sS http://127.0.0.1/api/mode
curl -sS http://127.0.0.1/api/status
```

From local:

```bash
curl -i http://wenfengyang.online/api/status
open http://wenfengyang.online/
```

Expected status response includes:

```json
{
  "initialized": true,
  "mode": "cloud"
}
```

## Sync Local User Codex Skills To Cloud

Local user-level Codex skills live under:

```bash
/Users/liangmingyang/.codex/skills
```

Each skill is expected to have:

```text
<skill-id>/SKILL.md
```

This repository includes a repeatable sync helper:

```bash
scripts/sync-codex-user-skills-to-cloud.py
```

Preview what will be synced without changing the cloud registry:

```bash
scripts/sync-codex-user-skills-to-cloud.py --dry-run
```

Sync all local user-level Codex skills to the cloud registry and publish them:

```bash
scripts/sync-codex-user-skills-to-cloud.py
```

Defaults:

```text
skills dir: /Users/liangmingyang/.codex/skills
cloud URL:  http://wenfengyang.online
```

If nginx token injection is not available for the API endpoint, pass a bearer
token without writing it into this document:

```bash
scripts/sync-codex-user-skills-to-cloud.py --token "$SKILLMGR_CLOUD_TOKEN"
```

The sync helper:

```text
1. Reads every local */SKILL.md file under the Codex user skills directory.
2. Extracts name and description from simple YAML frontmatter when present.
3. Creates each skill as a cloud package with category codex-user.
4. Publishes each created or already-existing package.
5. Continues across duplicate packages and reports any per-skill failures.
```

Verification commands:

```bash
curl -sS http://wenfengyang.online/api/status
python3 - <<'PY'
import json, urllib.request
with urllib.request.urlopen('http://wenfengyang.online/api/published', timeout=30) as r:
    data = json.load(r)
print(len(data))
PY
```

On 2026-07-05, the local Codex user skills sync created and published `50`
skills. Cloud verification returned `package_count: 50` and `/api/published`
returned `50` packages.

### Rollback

If a release fails after the symlink switch, point `current` back to an older
release and restart:

```bash
ls -1 /root/skill-manager-deploy/releases
ln -sfn /root/skill-manager-deploy/releases/<previous-timestamp> \
  /root/skill-manager-deploy/current
/root/skill-manager-deploy/skillmgrctl.sh restart
```
