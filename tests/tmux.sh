#!/bin/sh
set -eu
dir=$(mktemp -d)
trap 'tmux -S "$dir/socket" kill-server 2>/dev/null || true; rm -rf "$dir"' EXIT
mux() { tmux -f /dev/null -S "$dir/socket" "$@"; }
mux new-session -d -s isolated 'echo muxroost-ready; sleep 60'
mux new-window -d -t '$0'
mux split-window -d -t '%0'
mux set-option -p -t %0 @muxroost waiting:1
mux list-panes -a -F '#{pid} #{session_id} #{window_id} #{pane_id} #{@muxroost} #{session_name} #{pane_current_command}' | tee "$dir/inventory"
grep "waiting:1" "$dir/inventory"
test "$(wc -l < "$dir/inventory")" -eq 3
test "$(mux display-message -p -t isolated '#{window_id}')" = '@0'
mux capture-pane -p -t '%0' -S -100 | grep muxroost-ready
test -z "$(mux list-clients)"
mux has-session -t isolated
