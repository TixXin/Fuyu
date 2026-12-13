#!/usr/bin/env bash
set -euo pipefail

usage() {
  cat <<'TXT'
Deploy or roll back the official Fuyu relay on one server over SSH.

  deploy-official.sh --host <ssh target> --dir <folder on the server> [options]

Target (flag, or the matching variable):
  --host   FUYU_DEPLOY_HOST    user@server as ssh understands it
  --dir    FUYU_DEPLOY_DIR     folder on the server that holds .env and the relay files
  --ssh-opts FUYU_DEPLOY_SSH_OPTS   extra ssh options, for example "-p 22 -i <key file>"

Actions (default is deploy):
  --rollback         put the previous image back
  --status           print container state and the monitor check (needs --apply, it connects)
  --apply            really do it; without it the script only prints the plan

Nothing about the target is stored in the repository. The server needs docker with compose,
a .env made from .env.official.example and the secret files in the folder named by FUYU_SECRETS_DIR.
TXT
}

host="${FUYU_DEPLOY_HOST:-}"
dir="${FUYU_DEPLOY_DIR:-}"
ssh_opts="${FUYU_DEPLOY_SSH_OPTS:-}"
action=deploy
apply=0

while [ $# -gt 0 ]; do
  case "$1" in
    --host) host="${2:-}"; shift 2 ;;
    --dir) dir="${2:-}"; shift 2 ;;
    --ssh-opts) ssh_opts="${2:-}"; shift 2 ;;
    --rollback) action=rollback; shift ;;
    --status) action=status; shift ;;
    --apply) apply=1; shift ;;
    -h|--help) usage; exit 0 ;;
    *) echo "unknown option: $1" >&2; usage >&2; exit 64 ;;
  esac
done

if [ -z "$host" ] || [ -z "$dir" ]; then
  echo "need --host and --dir (or FUYU_DEPLOY_HOST and FUYU_DEPLOY_DIR)" >&2
  usage >&2
  exit 64
fi
case "$host$dir" in
  *[!A-Za-z0-9@._:/~+=,-]*) echo "host and dir may only hold letters, digits and @ . _ : / ~ + = , -" >&2; exit 64 ;;
esac

here="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
compose="docker compose -f docker-compose.yml -f docker-compose.official.yml --profile tls"
# shellcheck disable=SC2086
remote() { ssh $ssh_opts "$host" "$@"; }

run() {
  echo "+ $*"
  if [ "$apply" = 1 ]; then
    "$@"
  fi
}

remote_script_deploy() {
  cat <<TXT
set -euo pipefail
cd "$dir"
test -f .env || { echo "missing .env in the deploy folder" >&2; exit 20; }
secrets=\$(sed -n 's/^FUYU_SECRETS_DIR=//p' .env | tail -1)
test -n "\$secrets" && test -s "\$secrets/grant_secret" || { echo "FUYU_SECRETS_DIR is not set or grant_secret is missing" >&2; exit 21; }
if docker image inspect fuyu-mobile-relay:current >/dev/null 2>&1; then docker tag fuyu-mobile-relay:current fuyu-mobile-relay:previous; fi
$compose build relay
$compose up -d --no-deps relay
$compose up -d
for i in \$(seq 1 30); do
  state=\$(docker inspect --format '{{.State.Health.Status}}' "\$($compose ps -q relay)" 2>/dev/null || echo none)
  [ "\$state" = healthy ] && { echo "relay healthy"; exit 0; }
  sleep 2
done
echo "relay did not become healthy, putting the previous image back" >&2
if docker image inspect fuyu-mobile-relay:previous >/dev/null 2>&1; then
  docker tag fuyu-mobile-relay:previous fuyu-mobile-relay:current
  $compose up -d --no-deps --no-build relay
fi
exit 30
TXT
}

remote_script_rollback() {
  cat <<TXT
set -euo pipefail
cd "$dir"
docker image inspect fuyu-mobile-relay:previous >/dev/null 2>&1 || { echo "there is no previous image to go back to" >&2; exit 40; }
docker tag fuyu-mobile-relay:current fuyu-mobile-relay:rolled-back || true
docker tag fuyu-mobile-relay:previous fuyu-mobile-relay:current
$compose up -d --no-deps --no-build relay
sleep 5
docker inspect --format '{{.State.Health.Status}}' "\$($compose ps -q relay)"
TXT
}

remote_script_status() {
  cat <<TXT
set -euo pipefail
cd "$dir"
$compose ps
$compose exec -T relay node tools/check.mjs --url=http://127.0.0.1:9464 --state=/data/check-state.json
TXT
}

echo "target: $host:$dir  action: $action  mode: $([ "$apply" = 1 ] && echo apply || echo dry-run)"

case "$action" in
  deploy)
    echo "plan: copy the relay files (never .env or secrets), then build the new image, keep the old one as :previous, restart only the relay, wait for healthy, and put :previous back if it does not become healthy"
    if [ "$apply" = 1 ]; then
      tar -C "$here" --exclude=.env --exclude=web-dist --exclude=node_modules -czf - . | remote "mkdir -p '$dir' && tar -xzf - -C '$dir'"
      remote_script_deploy | remote "bash -s"
    else
      echo "+ tar (relay files, without .env) | ssh $host  # extract into $dir"
      remote_script_deploy | sed 's/^/  | /'
    fi
    ;;
  rollback)
    if [ "$apply" = 1 ]; then remote_script_rollback | remote "bash -s"; else remote_script_rollback | sed 's/^/  | /'; fi
    ;;
  status)
    if [ "$apply" = 1 ]; then remote_script_status | remote "bash -s"; else remote_script_status | sed 's/^/  | /'; fi
    ;;
esac

[ "$apply" = 1 ] || echo "dry-run only. Add --apply to do it."
