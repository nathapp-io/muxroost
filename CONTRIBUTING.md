# Contributing to MuxRoost

Pick an open item from [the tracker](https://github.com/nathapp-io/muxroost/issues/1). Reference it in your PR, describe what changed, and report the platforms tested. Update [the plan](MASTER_PLAN.md) when evidence or scope changes.

Run `sh scripts/verify.sh` with Rust (including rustfmt and Clippy), tmux, Python 3 and Node.js installed. It checks formatting, runs the hook and tmux checks, enables the disposable Rust integration test, runs Clippy and builds the release binary. Each check reports its result and any failure makes the script exit nonzero. Use disposable SSH accounts and unique tmux sockets for interactive tests.

Keep process execution out of the render loop. Validate SSH aliases and tmux identifiers. Never replay input, simulate approvals, install hooks automatically, or terminate a user's sessions. Report errors without including secrets, private hostnames or terminal contents.

For UI changes, include the desktop environment, display scaling and keyboard focus behavior. Use synthetic session names in screenshots.

## Publishing a release

The Release workflow publishes automatically when a new version tag is pushed. Use a prerelease version such as `0.3.0-preview.1` for a preview. A plain version such as `0.3.0` creates a stable release. Omit SemVer build metadata.

1. Update the package version in Cargo.toml, refresh Cargo.lock, and update the README and release evidence. Run `sh scripts/verify.sh` and review the platform checks before tagging.
2. Commit and push the reviewed changes. Confirm the intended commit and version with `git log -1` and `sh scripts/version.sh`.
3. When ready to publish, create and push only the matching tag.

```sh
version=$(sh scripts/version.sh) &&
git tag -a "v$version" -m "MuxRoost $version" &&
git push origin "refs/tags/v$version"
```

Both Desktop jobs must pass. The publish job verifies both checksums and the tag commit, then creates a GitHub release with generated notes, Linux and macOS archives and their checksum files. Prereleases do not replace Latest. The macOS app is ad hoc signed and has no notarization. If a build fails, inspect the Actions logs and rerun transient failures. Use a new version and tag for source fixes.
