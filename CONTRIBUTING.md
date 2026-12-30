# Contributing to MuxRoost

Pick an open item from [the tracker](https://github.com/nathapp-io/muxroost/issues/1). Reference it in your PR, describe what changed, and report the platforms tested. Update [the plan](MASTER_PLAN.md) when evidence or scope changes.

Run `sh scripts/verify.sh` with Rust (including rustfmt and Clippy), tmux, Python 3 and Node.js installed. It checks formatting, runs the hook and tmux checks, enables the disposable Rust integration test, runs Clippy and builds the release binary. Each check reports its result and any failure makes the script exit nonzero. Use disposable SSH accounts and unique tmux sockets for interactive tests.

Keep process execution out of the render loop. Validate SSH aliases and tmux identifiers. Never replay input, simulate approvals, install hooks automatically, or terminate a user's sessions. Report errors without including secrets, private hostnames or terminal contents.

For UI changes, include the desktop environment, display scaling and keyboard focus behavior. Use synthetic session names in screenshots.

## Desktop CI

Pull requests and feature branch pushes run Linux verification. Pushes to `main` run both Linux and macOS. For an early macOS check on a branch, use the Desktop workflow in Actions or run `gh workflow run ci.yml --ref BRANCH -f platform=macos`. Manual checks do not publish packages.

### When Apple silicon runners are unavailable

A macOS job with no steps and the message "not acquired by Runner" never started. Rerun it first. If it keeps failing, use an Intel runner. It builds the same universal app but can run only the Intel half.

```sh
gh workflow run ci.yml --ref BRANCH -f platform=macos-intel
```

To use Intel runners for `main` and for releases too, set the repository variable before pushing the tag and remove it afterwards.

```sh
gh variable set MACOS_RUNNER --body intel
gh variable delete MACOS_RUNNER
```

Before such a release, run `sh scripts/verify.sh` on an Apple silicon Mac and start the universal app from the workflow artifact there. After publication, run the released app on Apple silicon.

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

Both preview and stable releases require successful Linux and macOS builds. The publisher checks the tag and both archive checksums, then creates one release with both archives and their checksum files. GitHub locks the assets at publication. Prereleases leave Latest unchanged. The macOS app is ad hoc signed and lacks notarization.

### Retry a preview

For a failed build, rerun failed jobs in Actions. To rebuild both platforms before publication, run the workflow against an existing preview tag that includes the combined workflow.

```sh
gh workflow run release.yml --ref v0.6.0-preview.1
```

Check for an unfinished draft before retrying a failed upload. Never move a published tag or try to add assets to an immutable release. Use a new version and tag for any correction. Run `bash tests/release.sh` on Linux to test publication with a simulated GitHub CLI.
