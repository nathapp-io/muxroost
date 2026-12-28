# Run on the tmux host. Only inventory and fixed status tokens leave this script.
# Rust supplies the validated tmux command and the inventory format.
# Preserve tab separators and UTF-8 names even on hosts with a C locale.
mux() { __TMUX__ -u "$@"; }

# Node/Bun wrappers hide the agent name in pane_current_command. Check the
# foreground script on this tty only. Never print arguments or evaluate them.
# Collect foreground wrappers with one ps call for the relevant ttys.
# Only fixed tokens and the tty are retained from process arguments.
wrappers() {
    ps -ww -t "$1" -o tty= -o stat= -o args= 2>/dev/null | awk '
        $2 ~ /\+/ {
            tty=$1
            if (tty ~ /^s[0-9]+$/) tty="tty" tty
            if (seen[tty]) next
            agent=""
            if ($3 ~ /(^|\/)claude$/) agent="claude"
            else if ($3 ~ /(^|\/)nax(\.js)?$/ && $4 == "run") agent="nax-run"
            else if ($3 ~ /(^|\/)(node|bun|bunx|deno)$/) {
                i=4
                # Bun can prepend runtime flags before the nax script.
                # Skip only known flags so script arguments stay out of detection.
                if ($3 ~ /(^|\/)bun$/) {
                    while ($i ~ /^--config=./ || $i == "--no-env-file") i++
                }
                if ($i == "run") i++
                if ($i ~ /(^|\/)codex(\.js)?$/) agent="codex"
                else if ($i ~ /(^|\/)opencode(\.js)?$/) agent="opencode"
                else if ($i ~ /(^|\/)claude(\.js)?$/ || $i ~ /\/claude-code\/cli\.js$/) agent="claude"
                else if ($i ~ /(^|\/)nax(\.js|\.ts)?$/) agent=($(i+1) == "run" ? "nax-run" : "nax")
            }
            if (agent != "") { print tty "|" agent; seen[tty]=1 }
        }'
}

detect() {
    case "$1" in %*) id=${1#%} ;; *) return ;; esac
    case "$id" in ""|*[!0-9]*) return ;; esac
    case "${2##*/}" in
        codex|codex-*) agent=codex ;;
        opencode|opencode.js|opencode-linux-*|opencode-darwin-*) agent=opencode ;;
        claude|claude-*) agent=claude ;;
        # tmux can report the parent shell for a scripted foreground run.
        sh|bash|zsh|fish|dash) [ "$3" = nax-run ] || return; agent=nax-run ;;
        nax|nax.js) agent=${3:-nax} ;;
        node|bun|bunx|deno|[0-9]*.[0-9]*.[0-9]*) agent=$3 ;;
        *) return ;;
    esac
    [ -n "$agent" ] || return
    # Only supplement a trusted idle hook for this same foreground agent.
    case "$4" in ""|idle:"$agent"-[0-9]*) ;; *) return ;; esac
    mux capture-pane -p -t "%$id" 2>/dev/null | awk -v agent="$agent" '
__CLASSIFIER__
    '
}

rows=$(mux list-panes -a -F '__FORMAT__') || exit $?
ttys=$(printf '%s\n' "$rows" | awk -F'|' '
    $2 == 0 && $1 ~ /^\/dev\/(pts\/[0-9]+|tty[[:alnum:]]+)$/ &&
    $4 ~ /(^|\/)(sh|bash|zsh|fish|dash|nax(\.js)?|node|bun|bunx|deno|[0-9]+\.[0-9]+\.[0-9]+.*)$/ && !seen[$1]++ {
        printf "%s%s", sep, substr($1,6); sep=","
    }')
# Resolve wrapper names and mark duplicate pane IDs before capture. Preserve
# inventory row order and every session identity for linked windows.
{
    if [ -n "$ttys" ]; then wrappers "$ttys"; fi
    printf '%s\n' "$rows"
} | awk -F'|' '
    NF == 2 { wrapper[$1]=$2; next }
    { print (seen[$3]++ ? 0 : 1) "|" wrapper[substr($1,6)] "|" $0 }
' | while IFS='|' read -r first agent tty dead pane cmd event row; do
    sample=
    case "$first:$dead:$event" in
        1:0:|1:0:idle:codex-[0-9]*|1:0:idle:claude-[0-9]*|1:0:idle:opencode-[0-9]*)
            case "${cmd##*/}" in
                codex|codex-*|opencode|opencode.js|opencode-linux-*|opencode-darwin-*|claude|claude-*|sh|bash|zsh|fish|dash|nax|nax.js|node|bun|bunx|deno|[0-9]*.[0-9]*.[0-9]*)
                    sample=$(detect "$pane" "$cmd" "$agent" "$event" </dev/null 2>/dev/null) ;;
            esac ;;
    esac
    printf '%s|%s|%s\n' "$pane" "$sample" "$row"
done | awk -F'|' '
    { if ($2 != "") samples[$1]=$2; print samples[$1] "|" substr($0,length($1)+length($2)+3) }
'
