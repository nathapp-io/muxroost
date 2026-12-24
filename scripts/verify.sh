#!/bin/sh
# Run independent checks even when an earlier check fails.
set -eu
cd "$(dirname "$0")/.."
unset TMUX TMUX_PANE
TMUX_TMPDIR=$(mktemp -d)
export TMUX_TMPDIR
cleanup() {
    # A failed Rust assertion can leave the fixture's shells running.
    for socket in "$TMUX_TMPDIR"/tmux-*/fixture-*; do
        if [ -S "$socket" ]; then
            tmux -S "$socket" kill-server 2>/dev/null || true
        fi
    done
    rm -rf "$TMUX_TMPDIR"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

failed=0
check() {
    printf '\nRunning %s\n' "$*"
    if "$@"; then
        printf 'PASS %s\n' "$*"
    else
        printf 'FAIL (%s) %s\n' "$?" "$*" >&2
        failed=1
    fi
}

uname -sm
git rev-parse --verify HEAD 2>/dev/null || echo 'Commit unavailable'
check tmux -V
check python3 -B tests/hooks.py
check node --check integrations/v1/muxroost.mjs
check node tests/opencode.mjs
check node tests/agent-events.mjs
check sh tests/tmux.sh
check cargo fmt --all -- --check
check env MUXROOST_DISPOSABLE=1 cargo test --all-targets --locked
check cargo clippy --all-targets --locked
check cargo build --release --locked
exit "$failed"
