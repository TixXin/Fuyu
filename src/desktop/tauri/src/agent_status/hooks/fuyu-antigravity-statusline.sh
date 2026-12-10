#!/bin/sh
dir=${FOCUSD_AGENT_STATUS_DIR:-$(cd "$(dirname "$0")" && pwd)}
input=$(cat)

case "$input" in
  *'"context_window"'*'"context_window_size"'*)
    tmp="$dir/.antigravity-statusline-$$"
    if printf '%s' "$input" > "$tmp" 2>/dev/null; then
      mv -f "$tmp" "$dir/antigravity-statusline.json" 2>/dev/null || rm -f "$tmp"
    fi
    ;;
esac

next="$dir/antigravity-statusline-next.txt"
[ -s "$next" ] || exit 0
command=$(cat "$next")
case "$command" in *fuyu-antigravity-statusline*) exit 0 ;; esac
printf '%s' "$input" | exec /bin/sh -c "$command"
