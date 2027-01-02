# Keep the guarded attach in the foreground. The shell PID becomes the
# client PID on the tmux host, including when this runs through SSH.
tty=$(tty) || exit 1
if __BASE__ -T hyperlinks -V >/dev/null 2>&1; then
    set -- -T hyperlinks
else
    set --
fi

# Check the attachment without changing hooks, keys or server options.
# tmux 3.3 lacks list-clients -f, so match complete rows here. The monitor
# owns no terminal descriptors and exits when its client goes away.
watch_client() {
    # A slow attach can miss the first sample. Only client exit ends the
    # monitor, even when a transient list-clients request fails.
    while sleep 0.5 && kill -0 "$$"; do
        clients=$(__BASE__ list-clients -F '#{pid}:#{start_time}:#{client_pid}:#{client_tty}:#{session_id}') || continue
        while IFS=: read -r server start client device session; do
            [ "$server:$start:$client:$device" = "__PID__:__START__:$$:$tty" ] || continue
            if [ "$session" != '$__ID__' ]; then
                kill -HUP "$$"
                return
            fi
        done <<EOF
$clients
EOF
    done
}
watch_client </dev/null >/dev/null 2>&1 &
exec env __BASE__ "$@" __ATTACH__
