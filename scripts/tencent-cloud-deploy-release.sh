#!/usr/bin/env bash
set -euo pipefail

ARCHIVE=${1:-/root/skill-manager-deploy/incoming/skill-manager-src.tgz}
BASE=${SKILLMGR_DEPLOY_BASE:-/root/skill-manager-deploy}
ADDR=${SKILLMGR_ADDR:-127.0.0.1:39081}
DATA="$BASE/data"
LOG_DIR="$BASE/logs"
TOKEN_FILE="$BASE/cloud-token"
RELEASES="$BASE/releases"
TS=$(date +%Y%m%d-%H%M%S)
REL="$RELEASES/$TS"

if [[ ! -f "$ARCHIVE" ]]; then
  echo "archive not found: $ARCHIVE" >&2
  exit 2
fi

if [[ ! -f "$TOKEN_FILE" ]]; then
  echo "cloud token file not found: $TOKEN_FILE" >&2
  exit 2
fi

need_cmd() {
  command -v "$1" >/dev/null 2>&1 || {
    echo "missing required command: $1" >&2
    exit 2
  }
}

for cmd in tar find npm cargo curl ss; do
  need_cmd "$cmd"
done

mkdir -p "$REL" "$DATA" "$LOG_DIR" "$BASE/incoming"

echo "== extract release =="
tar -xzf "$ARCHIVE" -C "$REL" --strip-components=1
cd "$REL"
find . -name '._*' -print -delete

echo "== build web =="
cd "$REL/web"
rm -rf node_modules
npm ci
npm run build

echo "== build rust =="
cd "$REL"
CARGO_BUILD_JOBS=1 cargo build --release -p skillmgr-cli -j1
test -x "$REL/target/release/skillmgr"

echo "== switch current symlink =="
ln -sfn "$REL" "$BASE/current"

echo "== write management script =="
cat > "$BASE/skillmgrctl.sh" <<'CTL'
#!/usr/bin/env bash
set -euo pipefail

BASE=/root/skill-manager-deploy
ADDR=127.0.0.1:39081
DATA="$BASE/data"
BIN="$BASE/current/target/release/skillmgr"
PID_FILE="$BASE/skillmgr.pid"
TOKEN_FILE="$BASE/cloud-token"
LOG="$BASE/logs/skillmgr.log"

case "${1:-status}" in
  start)
    mkdir -p "$DATA" "$BASE/logs"
    "$BIN" --data-dir "$DATA" init >/dev/null 2>&1 || true
    if [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
      echo "already running pid $(cat "$PID_FILE")"
      exit 0
    fi
    nohup env SKILLMGR_TOKEN="$(cat "$TOKEN_FILE")" \
      "$BIN" --data-dir "$DATA" serve --addr "$ADDR" --mode cloud \
      > "$LOG" 2>&1 &
    echo $! > "$PID_FILE"
    echo "started pid $(cat "$PID_FILE") on $ADDR in cloud mode"
    ;;
  stop)
    if [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
      kill "$(cat "$PID_FILE")"
      for _ in $(seq 1 20); do
        kill -0 "$(cat "$PID_FILE")" 2>/dev/null || break
        sleep 0.2
      done
      kill -9 "$(cat "$PID_FILE")" 2>/dev/null || true
      echo "stopped pid $(cat "$PID_FILE")"
    else
      echo "not running"
    fi
    rm -f "$PID_FILE"
    ;;
  restart)
    "$0" stop
    "$0" start
    ;;
  status)
    if [[ -f "$PID_FILE" ]] && kill -0 "$(cat "$PID_FILE")" 2>/dev/null; then
      echo "running pid $(cat "$PID_FILE")"
    else
      echo "not running"
    fi
    ss -ltnp | grep ':39081 ' || true
    ;;
  logs)
    tail -n "${2:-120}" "$LOG"
    ;;
  token)
    cat "$TOKEN_FILE"
    ;;
  *)
    echo "usage: $0 {start|stop|restart|status|logs|token}" >&2
    exit 2
    ;;
esac
CTL
chmod 700 "$BASE/skillmgrctl.sh"

echo "== restart service =="
"$BASE/skillmgrctl.sh" restart

TOKEN=$(cat "$TOKEN_FILE")

echo "== verify backend =="
curl -fsS -H "Authorization: Bearer $TOKEN" "http://$ADDR/api/status" >/tmp/skillmgr-status.json
cat /tmp/skillmgr-status.json
echo

echo "== verify nginx if available =="
if command -v nginx >/dev/null 2>&1; then
  nginx -t
  curl -fsS -H 'Host: wenfengyang.online' -H "Authorization: Bearer $TOKEN" \
    http://127.0.0.1/api/status >/tmp/skillmgr-nginx-status.json || {
    echo "warning: nginx public status check failed; backend is healthy" >&2
    exit 1
  }
  cat /tmp/skillmgr-nginx-status.json
  echo
fi

echo "== release complete =="
echo "release: $REL"
echo "current: $(readlink -f "$BASE/current")"
