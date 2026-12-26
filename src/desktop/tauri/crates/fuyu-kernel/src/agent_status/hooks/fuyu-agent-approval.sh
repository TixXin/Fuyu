#!/bin/sh
rest="$PATH:"
PATH=
while [ -n "$rest" ]; do
  case "$rest" in /*) PATH="$PATH:${rest%%:*}" ;; esac
  rest=${rest#*:}
done
PATH=${PATH#:}
[ -n "$PATH" ] || PATH=/usr/bin:/bin
[ "$FUYU_AGENT_STATUS" = off ] && exit 0
agent=${1:-codex}
[ "$agent" = claudeCode ] && [ -n "$CURSOR_VERSION" ] && exit 0
case "$agent" in
  claudeCode)
    case "$2" in
      question) route=claude/ask-user-question ;;
      activity) route=claude/activity ;;
      *) route=claude/permission-request ;;
    esac ;;
  codex) route=codex/permission-request ;;
  workbuddy) route=workbuddy/permission-request ;;
  qoder) route=qoder/permission-request ;;
  zcode)
    case "$2" in
      question) route=zcode/ask-user-question ;;
      *) route=zcode/permission-request ;;
    esac ;;
  codebuddy) route=codebuddy/permission-request ;;
  qwen) route=qwen/permission-request ;;
  copilot) route=copilot/permission-request ;;
  trae) route=trae/pre-tool-use ;;
  traeCn) route=traeCn/pre-tool-use ;;
  droid) route=droid/pre-tool-use ;;
  dsh) route=dsh/pre-tool-use ;;
  cursor) route=cursor/permission ;;
  *) exit 0 ;;
esac
finish() {
  if [ "$agent" = cursor ]; then
    printf '%s' '{"permission":"ask"}'
  fi
  exit 0
}
pad() {
  rest=$1 out=
  while [ -n "$rest" ]; do
    c=${rest%"${rest#?}"}
    rest=${rest#?}
    case $c in
      [0-9]) n=$((48 + c)) ;;
      a) n=97 ;; b) n=98 ;; c) n=99 ;; d) n=100 ;; e) n=101 ;; f) n=102 ;;
      A) n=65 ;; B) n=66 ;; C) n=67 ;; D) n=68 ;; E) n=69 ;; F) n=70 ;;
    esac
    x=$((n ^ $2))
    out="$out\\$((x / 64))$((x / 8 % 8))$((x % 8))"
  done
  printf '%s' "$out"
}
digest() {
  /usr/bin/openssl dgst -sha256 -r | { read -r hash _; printf '%s' "$hash"; }
}
hmac() {
  inner=$(pad "$1" 54)
  outer=$(pad "$1" 92)
  { printf "$outer"; { printf "$inner"; printf '%s' "$2"; } | /usr/bin/openssl dgst -sha256 -binary; } | digest
}
here=$(cd "$(dirname "$0")" && pwd)
body=$(cat)
body_hash=$(printf '%s' "$body" | digest)
cr=$(printf '\r')
gap="$cr
$cr
"
for config in "$here/agent-approval.json" "$here"/agent-approval.lane-*.json; do
  [ -f "$config" ] || continue
  port=$(/usr/bin/plutil -extract port raw -o - "$config" 2>/dev/null)
  token=$(/usr/bin/plutil -extract token raw -o - "$config" 2>/dev/null)
  case "$port" in ""|*[!0-9]*) continue ;; esac
  case "$token" in *[!0-9a-fA-F]*) continue ;; esac
  [ "${#token}" -eq 64 ] || continue
  nonce=$(/usr/bin/od -An -N16 -tx1 /dev/urandom | /usr/bin/tr -d ' \n')
  [ "${#nonce}" -eq 32 ] || finish
  now=$(/bin/date +%s)
  signature=$(hmac "$token" "fuyu-approval-request
$nonce
$now
/$route
$body_hash")
  reply=$(printf '%s' "$body" | /usr/bin/curl -sfi --noproxy '*' --connect-timeout 0.3 -m 140 \
    -H 'Content-Type: application/json' -H "X-Fuyu-Nonce: $nonce" -H "X-Fuyu-Time: $now" -H "X-Fuyu-Signature: $signature" \
    --data-binary @- "http://127.0.0.1:$port/$route" 2>/dev/null)
  [ $? -eq 0 ] || continue
  head=${reply%%"$gap"*}
  [ "$head" != "$reply" ] || continue
  answer=${reply#*"$gap"}
  sent=$(printf '%s\n' "$head" | /usr/bin/tr -d '\r' | /usr/bin/awk -F': *' 'tolower($1) == "x-fuyu-signature" { print $2; exit }')
  answer_hash=$(printf '%s' "$answer" | digest)
  wanted=$(hmac "$token" "fuyu-approval-response
$nonce
$body_hash
$answer_hash")
  [ -n "$sent" ] && [ "$sent" = "$wanted" ] || continue
  answer=$(printf '%s' "$answer" | tr -d '\r')
  if [ -n "$answer" ] && [ "$answer" != '{}' ]; then
    printf '%s' "$answer"
    exit 0
  fi
  finish
done
finish
