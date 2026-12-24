# Run on the tmux host. Only inventory and fixed status tokens leave this script.
# Rust supplies the validated tmux command and the inventory format.
# Preserve tab separators and UTF-8 names even on hosts with a C locale.
mux() { __TMUX__ -u "$@"; }

# Node/Bun wrappers hide the agent name in pane_current_command. Check the
# foreground script on this tty only. Never print arguments or evaluate them.
wrapper() {
    case "$1" in /dev/pts/[0-9]*|/dev/tty*) ;; *) return ;; esac
    ps -ww -t "${1#/dev/}" -o stat= -o args= 2>/dev/null | awk '
        $1 ~ /\+/ && $2 ~ /(^|\/)claude$/ { print "claude" }
        $1 ~ /\+/ && $2 ~ /(^|\/)nax(\.js)?$/ && $3 == "run" { print "nax-run" }
        $1 ~ /\+/ && $2 ~ /(^|\/)(node|bun|bunx|deno)$/ {
            i = 3
            if ($i == "run") i++
            if ($i ~ /(^|\/)codex(\.js)?$/) print "codex"
            else if ($i ~ /(^|\/)claude(\.js)?$/ || $i ~ /\/claude-code\/cli\.js$/) print "claude"
            else if ($i ~ /(^|\/)nax(\.js|\.ts)?$/) print ($(i+1) == "run" ? "nax-run" : "nax")
        }' | head -n 1
}

detect() {
    case "$1" in %*) id=${1#%} ;; *) return ;; esac
    case "$id" in ""|*[!0-9]*) return ;; esac
    case "${2##*/}" in
        codex|codex-*) agent=codex ;;
        claude|claude-*) agent=claude ;;
        nax|nax.js) agent=$(wrapper "$3"); agent=${agent:-nax} ;;
        node|bun|bunx|deno|[0-9]*.[0-9]*.[0-9]*) agent=$(wrapper "$3") ;;
        *) return ;;
    esac
    [ -n "$agent" ] || return
    mux capture-pane -p -t "%$id" 2>/dev/null | awk -v agent="$agent" '
__CLASSIFIER__
    '
}

rows=$(mux list-panes -a -F '__FORMAT__') || exit $?
printf '%s\n' "$rows" | while IFS='|' read -r tty dead pane cmd event row; do
    sample=
    if [ "$dead" = 0 ] && [ -z "$event" ]; then
        sample=$(detect "$pane" "$cmd" "$tty" </dev/null 2>/dev/null)
    fi
    printf '%s|%s\n' "$sample" "$row"
done
