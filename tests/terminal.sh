#!/bin/sh
# Run within a private Xvfb instance. Test the external client after the Rust
# process that launched it has exited, then verify the detached session survives.
set -eu
test "${MUXROOST_TEST_XVFB:-}" = 1
unset TMUX TMUX_PANE
TMUX_TMPDIR=$(mktemp -d)
export TMUX_TMPDIR
mux() { tmux -L p3 -f /dev/null "$@"; }
cleanup() {
    mux kill-server 2>/dev/null || true
    rm -rf "$TMUX_TMPDIR"
}
trap cleanup EXIT
mux new-session -d -s fixture 'sleep 120'
identity=$(mux display-message -p -t fixture '#{pid}:#{start_time}:#{pane_pid}')
cargo test --locked --bin muxroost terminal::tests::external_handoff -- --ignored --exact
test "$(mux list-clients -F '#{session_name}')" = fixture
mux detach-client -s fixture
test -z "$(mux list-clients)"
test "$(mux display-message -p -t fixture '#{pid}:#{start_time}:#{pane_pid}')" = "$identity"
