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
PATH=$given_path
printf '%s' "$input" | exec /bin/sh -c "$command"
