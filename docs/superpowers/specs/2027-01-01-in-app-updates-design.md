# In-app updates design

Status: approved. Items marked **(call)** were chosen by the author, not the maintainer.

## Intent

Updating MuxRoost means downloading an archive and its checksum, verifying them, extracting, quitting the app and running `install.sh`. Replace those steps with one button that installs the newest version published on GitHub Releases.

## Goals

- Tell the user when a newer release exists.
- Install it and reopen MuxRoost with one click.
- Leave a working version installed if any step fails.
- Keep tmux sessions running throughout.

## Non-goals

- Updating from `main`, CI artifacts or pre-releases.
- Installing without a click.
- Updating MuxRoost on remote hosts. Nothing is installed there.
- Developer ID signing, notarization and a separate release signing key.

## Approaches

| Approach | Trade-off |
|---|---|
| A. Notice and link only | Smallest and safest, but every manual step remains |
| **B. One-click update (picked)** | Removes the manual steps. The user still decides when to restart |
| C. Automatic install | Least effort, but a bad release reaches everyone and can interrupt typing |

## What the user sees

Settings, under the version line:

```
MuxRoost 0.5.1 · linux
0.6.0 is available     [What's new]  [Update and restart]
[x] Check for updates automatically            [Check now]
```

- The status line also covers: checking, up to date, downloading, installing, and failed with a reason and **Try again**. A failed restore is the exception, described under Installing.
- **What's new** opens the release page in the browser.
- The dashboard's Settings button gets a small dot when an update is available. Mini and desktop notifications stay unchanged. **(call)**
- **Update and restart** first says that open terminals will detach, their sessions keep running, and which tabs will return. With **Restore open tabs** on, only tabs on saved hosts and this computer's default connection are kept. **(call)**
- Copies not installed by `install.sh` see the notice and **What's new**, but no update button.

## Checking

- Check shortly after startup and then every 24 hours. The setting starts on, and turning it off stops all automatic requests. **Check now** works whatever the setting, except while an update is under way or after a failed restore.
- Request `https://github.com/nathapp-io/muxroost/releases/latest` and read the version from the redirect. GitHub excludes drafts and pre-releases. This needs no API token, JSON parser or API rate limit. **(call)**
- Accept only a tag shaped `vMAJOR.MINOR.PATCH`. Offer it only if it is newer than the running version. A pre-release counts as older than its final version. Never offer a downgrade.
- Failed automatic checks appear only in Settings.
- Use the system `curl`, `tar` and checksum tool, as the app already does with `ssh` and `tmux`. This adds no dependencies. If `curl` is missing, say so and keep the release link. **(call)**
- Allow HTTPS only, including redirects. Ignore the user's `.curlrc`, and limit time and download size. Send no identifying data beyond what any web request reveals.

## Installing

Any failure before step 5 leaves the installed copy untouched.

1. Confirm the running executable is the one `install.sh` creates: `~/.local/bin/muxroost` on Linux, `~/Applications/MuxRoost.app` on macOS. Only Linux x86_64 and macOS have packages.
2. Download that version's archive and `.sha256` file into a new private temporary directory.
3. Verify the checksum and reject archive entries outside the expected top-level directory. Extract.
4. Run the new executable with `--version` and require the expected version. This catches a build that cannot start on this system, such as one needing a newer glibc. `--version` is a new flag that prints and exits without opening a window.
5. Keep one backup of the current executable or app in MuxRoost's data directory, replacing the previous backup. On macOS its name must not end in `.app`, or the system can list it as a second MuxRoost.
6. Run the new package's `install.sh`, then compare the installed executable with the package. On failure, restore the backup and report the error. One window installs at a time: take a lock in the data directory and confirm again that the running copy has not been replaced, since the download can take minutes. If the restore fails too, a retry could overwrite the only good copy. The message, which names the backup, then stays for the session with no retry and no further checks, and is also written to stderr and sent as a desktop notification.
7. Save preferences, close normally and reopen with the same arguments. Linux replaces the process after the window closes. macOS uses `open -n`. The old and new versions never run side by side. **(call)**

If the new version installs but later misbehaves, there is no automatic rollback. The README will explain how to restore the backup.

### Required installer change

On macOS `install.sh` copies over the existing app in place. That can leave old files behind, which breaks the signature, and it modifies an executable that is running. Copy the new app beside the old one, then swap them by renaming.

## Security

The checksum detects a damaged download. It does not protect against a compromised GitHub account, since both files come from the same release. Immutable releases prevent changes after publication. Signing with a separate key is deferred and should be reconsidered if MuxRoost gains more users.

Tests inject the download source in code. Release builds have no environment variable or setting that changes the update address.

## Code

- New `src/update.rs`: version parsing, checking, download, verification, install and restart, with its own tests.
- `src/preferences.rs`: one saved setting, defaulting to on for existing users too.
- `src/dashboard.rs`: the Settings rows and the dot.
- `src/main.rs`: `--version`, the check timer and reopening after the window closes.
- `scripts/install.sh`, `tests/package.sh`, `README.md` (install, privacy, restore) and `CHANGELOG.md`.

Work runs on the existing Tokio runtime so the window never freezes.

## Testing

- Unit: version ordering, bad tags, install detection, and each status shown in Settings.
- Integration, in a temporary home with a fake release: success, bad checksum, wrong version, unexpected archive paths, interrupted download, failed installer with restore, and missing `curl`.
- `tests/package.sh`: reinstalling over an existing app leaves a valid signature and no old files.
- By hand on Linux and on a Mac before release: update from one test build to another, confirm tabs and tmux sessions survive, and record whether macOS blocks the app or asks for permissions again.

## Release note

0.5.1 has no updater, so the first version containing it must be installed by hand. The first real update is the release after that.
