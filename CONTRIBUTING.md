# Contributing to MuxRoost

Pick an open item from [the tracker](https://github.com/nathapp-io/muxroost/issues/1). Reference it in your PR, describe what changed, and report the platforms tested. Update [the plan](MASTER_PLAN.md) when evidence or scope changes.

Run `sh scripts/verify.sh` with Rust (including rustfmt and Clippy), tmux, Python 3 and Node.js installed. It checks formatting, runs the hook and tmux checks, enables the disposable Rust integration test, runs Clippy and builds the release binary. Each check reports its result and any failure makes the script exit nonzero. Use disposable SSH accounts and unique tmux sockets for interactive tests.

Keep process execution out of the render loop. Validate SSH aliases and tmux identifiers. Never replay input, simulate approvals, install hooks automatically, or terminate a user's sessions. Report errors without including secrets, private hostnames or terminal contents.

For UI changes, include the desktop environment, display scaling and keyboard focus behavior. Use synthetic session names in screenshots.

## Desktop CI

Pull requests and feature branch pushes run Linux verification. Pushes to `main` run both Linux and macOS. For an early macOS check on a branch, use the Desktop workflow in Actions or run `gh workflow run ci.yml --ref BRANCH -f platform=macos`. Manual checks do not publish packages.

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

For a preview, the first passing platform creates the prerelease with its archive and checksum. The other platform adds its files when ready. Check the individual publish jobs even if the overall workflow fails. Prereleases leave Latest unchanged. The repository must allow assets to be added to published prereleases.

For stable tags, both Desktop jobs must pass before the workflow publishes either package. Every publish job checks the archive checksums and confirms the tag still points to the tested commit. The macOS app is ad hoc signed and lacks notarization.

### Retry one preview platform

Rerun the failed job in Actions, or dispatch against the original preview tag. For example, after the updated workflow is on the default branch and included in the tag, run the following command.

```sh
gh workflow run release.yml --ref v0.4.0-preview.2 -f platform=macos
```

Use `platform=linux` for Linux. The workflow keeps existing assets and refuses to pair an existing checksum with a different archive. For source fixes, use a new version and tag. Run `bash tests/release.sh` on Linux to test publication with a simulated GitHub CLI.
