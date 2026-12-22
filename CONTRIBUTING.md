# Contributing to MuxRoost

Pick an open item from [the tracker](https://github.com/nathapp-io/muxroost/issues/1). Reference it in your PR, describe what changed, and report the platforms tested. Update [the plan](MASTER_PLAN.md) when evidence or scope changes.

Run `cargo fmt`, `cargo test --all-targets`, `cargo clippy --all-targets`, and `sh tests/tmux.sh`. The shell test creates its own socket in a private temporary directory. Use disposable SSH accounts and unique tmux sockets for interactive tests.

Keep process execution out of the render loop. Validate SSH aliases and tmux identifiers. Never replay input, simulate approvals, install hooks automatically, or terminate a user's sessions. Report errors without including secrets, private hostnames or terminal contents.

For UI changes, include the desktop environment, display scaling and keyboard focus behavior. Use synthetic session names in screenshots.
