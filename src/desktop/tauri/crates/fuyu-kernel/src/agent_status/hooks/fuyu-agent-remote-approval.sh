#!/bin/sh
rest="$PATH:"
PATH=
while [ -n "$rest" ]; do
  case "$rest" in /*) PATH="$PATH:${rest%%:*}" ;; esac
  rest=${rest#*:}
done
PATH=${PATH#:}
[ -n "$PATH" ] || PATH=/usr/bin:/bin
route=$1
remote=$2
limit=$3
read -r N P H K 2>/dev/null < "$HOME/.fuyu/approval-port" || exit 1
[ "$H" = "$(uname -n)" ] || exit 1
case "$N$P" in ""|*[!0-9]*) exit 1 ;; esac
case "$K" in ""|*[!0-9a-fA-F]*) exit 1 ;; esac
[ "${#K}" -eq 64 ] || exit 1
case "$limit" in ""|*[!0-9]*) exit 1 ;; esac
if ! command -v openssl >/dev/null 2>&1; then
  case "$route" in
    */activity) ;;
    *) echo "Fuyu: openssl was not found on this computer, so this request cannot be answered on the island" >&2 ;;
  esac
  exit 1
fi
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
  openssl dgst -sha256 -r | { read -r hash _; printf '%s' "$hash"; }
}
hmac() {
  inner=$(pad "$1" 54)
  outer=$(pad "$1" 92)
  { printf "$outer"; { printf "$inner"; printf '%s' "$2"; } | openssl dgst -sha256 -binary; } | digest
}
body=$(cat)
body_hash=$(printf '%s' "$body" | digest)
nonce=$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')
[ "${#nonce}" -eq 32 ] || exit 1
now=$(date +%s)
signature=$(hmac "$K" "fuyu-approval-request
$nonce
$now
/$route
$body_hash")
reply=$(printf '%s' "$body" | curl -sfi --noproxy '*' --connect-timeout 1 -m "$limit" \
  -H "Host: 127.0.0.1:$P" -H 'Content-Type: application/json' -H "X-Fuyu-Remote: $remote" \
  -H "X-Fuyu-Nonce: $nonce" -H "X-Fuyu-Time: $now" -H "X-Fuyu-Signature: $signature" \
  --data-binary @- "http://127.0.0.1:$N/$route" 2>/dev/null) || exit 1
cr=$(printf '\r')
gap="$cr
$cr
"
head=${reply%%"$gap"*}
[ "$head" != "$reply" ] || exit 1
answer=${reply#*"$gap"}
sent=$(printf '%s\n' "$head" | tr -d '\r' | awk -F': *' 'tolower($1) == "x-fuyu-signature" { print $2; exit }')
answer_hash=$(printf '%s' "$answer" | digest)
wanted=$(hmac "$K" "fuyu-approval-response
$nonce
$body_hash
$answer_hash")
[ -n "$sent" ] && [ "$sent" = "$wanted" ] || exit 1
printf '%s' "$answer"
