#!/bin/sh
given_path=$PATH
rest="$PATH:"
PATH=
while [ -n "$rest" ]; do
  case "$rest" in /*) PATH="$PATH:${rest%%:*}" ;; esac
  rest=${rest#*:}
done
PATH=${PATH#:}
[ -n "$PATH" ] || PATH=/usr/bin:/bin
dir=$(cd "$(dirname "$0")" && pwd)
input=$(cat)

case "$input" in
  *'"rate_limits"'*'"used_percentage"'*)
    tmp="$dir/.claude-statusline-$$"
    if printf '%s' "$input" > "$tmp" 2>/dev/null; then
      mv -f "$tmp" "$dir/claude-statusline.json" 2>/dev/null || rm -f "$tmp"
    fi
    ;;
esac

next="$dir/claude-statusline-next.txt"
[ -s "$next" ] || exit 0
command=$(cat "$next")
case "$command" in *fuyu-claude-statusline*) exit 0 ;; esac
PATH=$given_path
printf '%s' "$input" | exec /bin/sh -c "$command"
