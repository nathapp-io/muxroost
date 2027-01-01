# In-app Updates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let an installed MuxRoost find, verify and install the newest GitHub release with one click, then reopen.

**Architecture:** A new `update` module owns version rules, checking, download, install and restart. It runs `curl`, `tar`, the checksum tool and the packaged `install.sh` as child processes on the existing Tokio runtime and reports back over a channel. Settings draws its state, and `main` reopens the app after the window closes.

**Tech Stack:** Rust 2021, eframe/egui 0.31, Tokio, POSIX sh. No new crates.

**Spec:** `docs/superpowers/specs/2027-01-01-in-app-updates-design.md`

## Global Constraints

- Releases address: `https://github.com/nathapp-io/muxroost/releases`. No environment variable or setting may change it. Tests pass a different `Source` in code.
- Accept only tags shaped `vMAJOR.MINOR.PATCH`. Never offer a pre-release, the same version or a downgrade.
- Check shortly after startup (10 seconds) and then every 24 hours. The setting defaults to on, including for existing users.
- HTTPS only, including redirects. Ignore `.curlrc`. Limit time and size (100 MiB).
- Packages exist only for Linux x86_64 and macOS.
- Any failure before the backup step leaves the installed copy untouched. A failed install restores the backup.
- Never block the UI thread. Never run the old and new versions side by side.
- Tests must not use the network or touch the real home directory.
- The repository is public. Use its local git identity (`nathapp`, noreply email) and keep personal names, hosts and paths out of every file.
- Work on branch `feat/in-app-updates`. Do not push without the maintainer's approval.

## Review Focus

1. **Another copy already replaced this one.** The running executable is gone from disk. Refuse with "MuxRoost was replaced while running. Quit and reopen it." (Task 3)
2. **Captive portal or offline.** A login page or no answer must read as a failed check, never as an update. (Task 2)
3. **`~/.local/bin/muxroost` is a symlink to a development build.** Show the notice but no update button. (Task 3)
4. **Quitting while the installer runs.** The install or the restore must finish before the process exits. (Task 5)
5. **Started with a relative launch file.** The reopened app must load the same file, even from another directory. (Task 8)

## Files

| File | Responsibility |
|---|---|
| `src/update.rs` | Version rules, `Source` (network), `Updater` state and scheduling |
| `src/update/package.rs` | Install detection, download, checksum, archive checks, trial run |
| `src/update/install.rs` | Backup, installer, comparison, restore, restart command |
| `src/update/view.rs` | Settings rows (`impl App`). Kept out of `dashboard.rs`, which is already 3,800 lines |
| `tests/update/curl` | Committed fake `curl` |
| `tests/update/fixture.sh` | Builds a fake release in a temporary directory |
| `scripts/install.sh`, `tests/package.sh` | Safe macOS replacement and its test |
| `src/main.rs`, `src/dashboard.rs`, `src/sidebar.rs`, `src/preferences.rs` | Wiring |
| `README.md`, `CHANGELOG.md` | User documentation |

---

### Task 1: Version rules and `--version`

**Files:** Create `src/update.rs`. Modify `src/main.rs` (module list and the top of `main()`), `tests/package.sh`.

**Interfaces — Produces:**
- `pub(crate) struct Version(pub u64, pub u64, pub u64)` deriving `Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord`, with `Display` printing `0.6.0`
- `pub(crate) fn release_tag(tag: &str) -> Option<Version>`
- `pub(crate) fn newer(current: &str, latest: Version) -> bool`
- `muxroost --version` prints `muxroost 0.5.1` and exits 0 without opening a window

- [ ] **Step 1: Write the failing tests** in `src/update.rs`

```rust
#[test]
fn only_final_release_tags_are_accepted() {
    assert_eq!(release_tag("v0.6.0"), Some(Version(0, 6, 0)));
    for bad in ["0.6.0", "v0.6", "v0.6.0.1", "v0.6.0-preview.1", "v0.6.0+1", "v+1.0.0", "v1..0", "v01.0.0", "v", "", "v99999999999999999999.0.0"] {
        assert_eq!(release_tag(bad), None, "{bad}");
    }
}

#[test]
fn only_newer_versions_are_offered() {
    assert!(newer("0.5.1", Version(0, 5, 2)));
    assert!(newer("0.9.0", Version(0, 10, 0)));
    assert!(newer("0.6.0-preview.1", Version(0, 6, 0)));
    assert!(!newer("0.6.0", Version(0, 6, 0)));
    assert!(!newer("0.6.0", Version(0, 5, 9)));
    assert!(!newer("0.7.0-preview.1", Version(0, 6, 0)));
    assert!(!newer("unknown", Version(9, 0, 0)));
}
```

- [ ] **Step 2:** Run `cargo test update::`. Expected: compile errors for the missing items.
- [ ] **Step 3:** Implement the three items. Add `mod update;` to `src/main.rs`.
- [ ] **Step 4:** In `main()`, handle a first argument of `--version` before the `--desktop-bridge` check, using `CARGO_PKG_VERSION`.
- [ ] **Step 5:** In `tests/package.sh`, after the `cmp` of the packaged executable, add:

```sh
test "$("$pkg/muxroost" --version)" = "muxroost $(sh scripts/version.sh)"
```

- [ ] **Step 6:** Run `cargo test update::` and `cargo run --locked -- --version`. Expected: tests pass, and it prints `muxroost 0.5.1`.
- [ ] **Step 7:** Commit `feat: add version rules and a --version flag`.

---

### Task 2: Ask GitHub for the newest release

**Files:** Modify `src/update.rs`. Create `tests/update/curl` (executable).

**Interfaces:**
- Consumes: `Version`, `release_tag`
- Produces:
  - `#[derive(Clone)] pub(crate) struct Source { pub curl: PathBuf, pub releases: String }`, with `Default` giving `curl` and the releases address
  - `impl Source { pub(crate) async fn latest(&self) -> Result<Version, String>; pub(crate) fn page(&self, v: Version) -> String; fn curl(&self, seconds: u32) -> tokio::process::Command }`
  - `page` returns `{releases}/tag/v0.6.0`

`Source::curl` always starts with these arguments, `-q` first as curl requires:

```
-q --silent --show-error --proto =https --proto-redir =https --connect-timeout 10 --max-time <seconds>
```

It also sets null stdin and `kill_on_drop(true)`.

`latest` adds `--output /dev/null --write-out '%{redirect_url}' {releases}/latest` with a 20-second limit and does not follow the redirect. The result must be `{releases}/tag/` followed by an accepted tag.

The fake `curl` needs no environment. Tests use `releases = "https://fixture.invalid" + <absolute temp dir>`, and the script recovers the directory from its last argument. It fails with exit 90 unless the first argument is `-q` and `--proto =https` is present. For a URL ending in `/latest` it prints the contents of `<dir>/redirect`. Otherwise it copies `<dir>/<last two URL components>` to the `--output` path, or exits 22 if that file is missing. It is committed rather than written by tests, because running a file just written can fail while other test threads are forking.

- [ ] **Step 1: Write the failing tests**

```rust
// redirect file contents -> expected result of latest()
"<releases>/tag/v0.6.0"                     -> Ok(Version(0, 6, 0))
"<releases>/tag/v0.6.0-preview.1"           -> Err("GitHub returned an unexpected release")
"https://portal.invalid/login"              -> Err("GitHub returned an unexpected release")
"" (captive portal answering 200)           -> Err("GitHub returned an unexpected release")
curl path "/missing/curl"                   -> Err("Install curl to check for updates")
no redirect file (curl exits 22)            -> Err("Could not reach GitHub")
```

Write these as `latest_reads_the_release_redirect`, `portals_and_odd_tags_are_not_updates`, and `missing_curl_and_network_errors_are_explained`. Add `release_builds_use_the_official_address`, asserting that `Source::default().releases` equals the address in Global Constraints.

- [ ] **Step 2:** Run `cargo test update::`. Expected: FAIL, `Source` not found.
- [ ] **Step 3:** Implement `Source` and the fake `curl`. Map `ErrorKind::NotFound` to the missing-curl message.
- [ ] **Step 4:** Run `cargo test update::`. Expected: PASS.
- [ ] **Step 5:** Commit `feat: find the newest GitHub release`.

---

### Task 3: Detect an install, download and verify a package

**Files:** Create `src/update/package.rs`, `tests/update/fixture.sh`.

**Interfaces:**
- Consumes: `Source`, `Version`
- Produces:
  - `#[derive(Clone, Debug, PartialEq)] pub(crate) struct Installed { pub path: PathBuf, pub app: bool }`. `path` is the executable on Linux and the `.app` directory on macOS. `app` is true for the latter.
  - `impl Installed { pub(crate) fn executable(&self) -> PathBuf }`
  - `pub(crate) fn asset(os: &str, arch: &str) -> Option<&'static str>`
  - `pub(crate) fn installed(exe: &Path, home: &Path, os: &str, arch: &str) -> Option<Installed>`
  - `pub(crate) fn still_running_from(installed: &Installed, exe: &Path) -> Result<(), String>`
  - `pub(crate) struct Package { pub dir: PathBuf, pub version: Version }`. `dir` is the extracted top-level directory.
  - `pub(crate) async fn fetch(source: &Source, version: Version, asset: &str, work: &Path) -> Result<Package, String>`

Decisions:
- `asset` is `muxroost-Linux-x86_64` for `linux`/`x86_64` and `muxroost-Darwin-universal` for `macos` on any architecture.
- `installed` compares canonical paths with `home/.local/bin/muxroost` or `home/Applications/MuxRoost.app/Contents/MacOS/muxroost`. It returns `None` if the executable or the `.app` at that location is itself a symlink.
- `work` is created by the caller with mode 0700 inside the app's data directory. `/tmp` may be mounted `noexec`, which would break the trial run.
- `fetch` downloads `{releases}/download/v{version}/{asset}.tar.gz.sha256`, then the archive, with `--fail --location --max-filesize 104857600` and a 600-second limit.
- The checksum file must be exactly `<64 lowercase hex>  {asset}.tar.gz`. Compute the digest with `sha256sum` on Linux and `shasum -a 256` on macOS.
- From `tar -tzf`, every entry must start with `{asset}/` and have no `..` component. From `tar -tvzf`, every line must start with `-` or `d`, which rejects links and devices.
- Run the packaged executable with `--version`, null stdin and a 10-second limit. Its output must be `muxroost {version}`. On macOS, run the one inside `MuxRoost.app`.

`tests/update/fixture.sh DIR VERSION KIND` writes `redirect`, `v$VERSION/<asset>.tar.gz` and its checksum. Its `muxroost` is a shell script that prints its version. Its `install.sh` copies that script to `$HOME/.local/bin/muxroost` through a `.new` file and a rename. `KIND` is one of `good`, `checksum` (wrong digest), `version` (prints `muxroost 0.0.1`), `outside` (an entry outside the directory), `link` (contains a symlink), `partial` (archive truncated after the checksum is made), `broken-install` (`install.sh` overwrites the target and exits 1) or `wrong-install` (`install.sh` exits 0 after writing different bytes).

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `packages_exist_only_for_supported_systems` | `asset("linux","aarch64")` and `asset("freebsd","x86_64")` are `None`, plus both supported names |
| `only_copies_made_by_the_installer_can_update` | Installed path gives `Some`. `target/release/muxroost`, a symlink to it and a symlinked `.app` give `None`. Works with a space in the home path |
| `a_replaced_executable_is_refused` | `still_running_from` with `/home/u/.local/bin/muxroost (deleted)` gives the exact message in Review Focus 1 |
| `a_good_package_is_verified` (Linux) | `fetch` returns version 9.0.0 and a directory containing `install.sh` |
| `bad_packages_are_rejected` (Linux) | `checksum` and `partial` give "The download does not match its checksum". `outside` and `link` give "The package contains unexpected files". `version` gives "The new version cannot run on this computer" |
| `a_missing_asset_is_explained` | No archive gives "Could not download the update" |

- [ ] **Step 2:** Run `cargo test update::`. Expected: FAIL, missing items.
- [ ] **Step 3:** Implement the functions and the fixture script.
- [ ] **Step 4:** Run `cargo test update::`. Expected: PASS.
- [ ] **Step 5:** Commit `feat: download and verify release packages`.

---

### Task 4: Replace the macOS app safely

**Files:** Modify `scripts/install.sh` (Darwin branch), `tests/package.sh`.

- [ ] **Step 1: Write the failing test.** In `tests/package.sh`, before the `reinstall` pass on Darwin, leave an old file inside the installed app. After installing, assert that it is gone and no working directories remain:

```sh
touch "$HOME/Applications/MuxRoost.app/Contents/Resources/stale"
# after install
test ! -e "$app/Contents/Resources/stale"
test ! -e "$HOME/Applications/.MuxRoost.app.new"
test ! -e "$HOME/Applications/.MuxRoost.app.old"
```

- [ ] **Step 2:** On a Mac, run `cargo build --release --locked && sh scripts/package.sh && sh tests/package.sh`. Expected: FAIL on `stale`. Without a Mac, skip to Step 3 and record that the failing run was not observed.
- [ ] **Step 3: Replace the Darwin branch.** The order matters, so it is given in full:

```sh
    apps="$HOME/Applications"
    app="$apps/MuxRoost.app"
    new="$apps/.MuxRoost.app.new"
    old="$apps/.MuxRoost.app.old"
    mkdir -p "$apps"
    # An interrupted install can leave the only good copy in $old.
    if [ ! -e "$app" ] && [ -e "$old" ]; then mv "$old" "$app"; fi
    rm -rf "$new" "$old"
    ditto MuxRoost.app "$new"
    codesign --verify --strict "$new"
    if [ -e "$app" ]; then mv "$app" "$old"; fi
    if ! mv "$new" "$app"; then
        if [ -e "$old" ]; then mv "$old" "$app"; fi
        exit 1
    fi
    rm -rf "$old"
    echo "Installed $app"
```

- [ ] **Step 4:** Run `sh -n scripts/install.sh`, then on Linux `cargo build --release --locked && sh scripts/package.sh && sh tests/package.sh`. Expected: PASS, showing Linux is unaffected.
- [ ] **Step 5:** Verify on macOS before merging: on a Mac with the Step 2 command, or, once the maintainer approves a push, with `gh workflow run ci.yml --ref feat/in-app-updates -f platform=macos` (`macos-intel` if no Apple silicon runner is free).
- [ ] **Step 6:** Commit `fix: replace the macOS app without leaving old files`.

---

### Task 5: Back up, install and restore

**Files:** Create `src/update/install.rs`.

**Interfaces:**
- Consumes: `Installed`, `Package`
- Produces:
  - `#[derive(Clone)] pub(crate) struct Places { pub home: PathBuf, pub share: Option<PathBuf>, pub data: PathBuf }`. `share` is `XDG_DATA_HOME` if set. `data` is `eframe::storage_dir("MuxRoost")`.
  - `pub(crate) fn install(package: &Package, installed: &Installed, places: &Places) -> Result<(), String>`
  - `pub(crate) fn backup_path(installed: &Installed, places: &Places) -> PathBuf`, which is `data/previous/muxroost` or `data/previous/MuxRoost.app`

Decisions:
- `install` is synchronous and the caller runs it with `spawn_blocking`. Dropping the Tokio runtime waits for a blocking task that has started, so quitting cannot cut an install short.
- Write the backup beside its final name, then rename, so a failed backup keeps the earlier one. Use `fs::copy` on Linux and `ditto` on macOS.
- Run `sh install.sh` in the package directory with `HOME` set from `places` and `XDG_DATA_HOME` set or removed to match.
- Compare the bytes of the installed and packaged executables. On macOS also run `codesign --verify --strict`.
- Restore by copying beside the target and renaming. Never write into the target in place.

- [ ] **Step 1: Write the failing tests** (the first three on Linux, using Task 3 fixtures in a temporary home whose path contains a space)

| Test | Asserts |
|---|---|
| `an_update_replaces_the_program_and_keeps_a_backup` | Installed file prints `muxroost 9.0.0`, and the backup holds the old bytes and is executable |
| `a_failed_installer_restores_the_old_version` | For `broken-install` and `wrong-install`: old bytes and mode are back, and the error is "The update could not be installed. Your previous version was restored." |
| `a_failed_backup_stops_before_installing` | `data` is a regular file: installed bytes are unchanged, and the error is "Could not back up the current version" |
| `backups_replace_and_restore_directories` (both systems) | Backup then restore of a small directory tree drops files added in between |
| `quitting_waits_for_a_running_install` (Linux) | Start `install` with `spawn_blocking`, drop the runtime at once, then assert that version 9.0.0 is installed |

If the restore itself fails, the error is "The update failed and the previous version could not be restored. Its backup is at {path}".

- [ ] **Step 2:** Run `cargo test update::`. Expected: FAIL, missing items.
- [ ] **Step 3:** Implement `install` and its helpers.
- [ ] **Step 4:** Run `cargo test update::`. Expected: PASS.
- [ ] **Step 5:** Commit `feat: install updates with a backup`.

---

### Task 6: Update state and daily checks

**Files:** Modify `src/update.rs`, `src/main.rs` (`App`, `App::new`, `App::empty`, `eframe::App::update`), `src/preferences.rs`.

**Interfaces:**
- Consumes: everything from Tasks 2, 3 and 5
- Produces:
  - `Preferences::check_updates: bool`, default `true`
  - `pub(crate) enum Phase { Idle, Checking, Current, Confirm, Downloading, Installing, Done, Failed(String) }`, deriving `Clone, Debug, PartialEq`
  - `pub(crate) struct Updater { pub phase: Phase, pub latest: Option<Version>, pub installed: Option<Installed>, pub source: Source, .. }` with `Default`, which never starts a request by itself
  - `impl Updater { pub(crate) fn available(&self) -> bool; pub(crate) fn busy(&self) -> bool; pub(crate) fn due(&self, enabled: bool, since_start: Duration, now: SystemTime) -> bool; pub(crate) fn check(&mut self, rt: &Runtime, ctx: &Context); pub(crate) fn start(&mut self, rt: &Runtime, ctx: &Context); pub(crate) fn receive(&mut self) }`
  - `App::updates: update::Updater` and `App::update_tick(&mut self, ctx: &egui::Context)`

Decisions:
- `available()` means `latest` is set. `latest` is only set when `newer(CARGO_PKG_VERSION, v)` is true. A later failed check keeps it.
- `busy()` covers `Checking`, `Downloading`, `Installing` and `Done`. `check` and `start` do nothing while busy.
- `start` calls `still_running_from` with a fresh `current_exe()`, creates `data/update-<pid>` with mode 0700, runs `fetch`, then `install` in `spawn_blocking`, and always removes the working directory.
- Daily timing uses `SystemTime`, because `Instant` can stop during sleep. A clock that moved backwards counts as due.
- `update_tick` runs from `eframe::App::update`, never from `render`, so view tests cannot reach the network. It receives results and starts a check when due. Background tasks call `ctx.request_repaint()` after sending.
- `App::new` fills in `installed` and the launch arguments. `App::empty` uses `Updater::default()`.

- [ ] **Step 1: Write the failing tests**

| Test | Asserts |
|---|---|
| `existing_users_get_update_checks` (`preferences.rs`) | `toml::from_str("quiet = false")` has `check_updates == true` |
| `checks_run_after_startup_and_daily` | Not due at 9 s, due at 10 s, not due 23 h after a check, due at 24 h, due if the clock moved back, never due when disabled |
| `a_failed_check_keeps_a_known_update` | Found 9.0.0, then a failure: `latest` is still set and `phase` is `Failed` |
| `the_same_version_is_not_an_update` | Release equals the running version: `phase` is `Current`, and `available()` is false |
| `an_update_runs_from_download_to_done` (Linux) | With the `good` fixture, `phase` ends at `Done`, and no `update-*` directory remains |
| `a_second_request_while_busy_is_ignored` | `check` during `Downloading` leaves `phase` unchanged |

- [ ] **Step 2:** Run `cargo test update:: preferences::` as two commands. Expected: FAIL, missing items.
- [ ] **Step 3:** Implement the state, the preference and the wiring.
- [ ] **Step 4:** Run `cargo test`. Expected: PASS, including all existing tests.
- [ ] **Step 5:** Commit `feat: check for updates at startup and daily`.

---

### Task 7: Settings rows and the update dot

**Files:** Create `src/update/view.rs`. Modify `src/dashboard.rs` (`settings`, after the version label, and the two Settings buttons near lines 2150 and 2204), `src/sidebar.rs` (`sidebar_footer`), `src/view_tests.rs`.

**Interfaces:**
- Consumes: `App::updates`, `Phase`, `Source::page`
- Produces: `impl App { pub(crate) fn update_settings(&mut self, ui: &mut Ui); pub(crate) fn settings_badge(&self, ui: &Ui, response: &Response) }`

Exact copy:

| State | Text and controls |
|---|---|
| `Idle` | Checkbox and **Check now** only |
| `Checking` | `Checking for updates…` |
| `Current` | `MuxRoost is up to date` |
| Available | `0.6.0 is available` **What's new** **Update and restart** |
| Available, not installed by `install.sh` | As above without **Update and restart**, plus `This copy was not installed with install.sh. Download the new version from the release page.` |
| `Confirm` | `Open terminals will detach. Their tmux sessions keep running.` then, by the **Restore open tabs** setting, `Your tabs will return after the restart.` or `Your tabs will not be restored.` with **Restart and update** and **Cancel** |
| `Downloading` / `Installing` | `Downloading 0.6.0…` / `Installing 0.6.0…` |
| `Done` | `Restarting…` |
| `Failed(why)` | `why` in `RED` with **Try again**, which repeats the install if an update is known and the check otherwise. **What's new** stays if an update is known |

The checkbox reads `Check for updates automatically`. **What's new** spawns `xdg-open` or `open` with the release page on the runtime, as `src/terminal/links.rs` does. This build of eframe has no link opener.

`settings_badge` paints a small `MINT` circle at the button's top right when `available()`, and sets the button's accessible name to `Settings, update available`. Apply it to all three Settings buttons. Mini is unchanged.

- [ ] **Step 1: Write the failing tests** in `src/view_tests.rs`, using `painted` and `click`

| Test | Asserts |
|---|---|
| `settings_describe_each_update_state` | Each row of the table above shows its exact text |
| `updating_asks_before_restarting` | Clicking **Update and restart** gives `Confirm` without starting a download. **Cancel** returns to the available row |
| `copies_without_an_installer_cannot_update` | No **Update and restart** text when `installed` is `None` |
| `settings_buttons_announce_an_update` | Accessible name changes only when an update is available |

- [ ] **Step 2:** Run `cargo test view_tests::`. Expected: FAIL.
- [ ] **Step 3:** Implement the view and the badge.
- [ ] **Step 4:** Run `cargo test`. Expected: PASS, including `version_is_shown_only_in_settings`.
- [ ] **Step 5:** Commit `feat: offer updates in Settings`.

---

### Task 8: Reopen after the update

**Files:** Modify `src/update/install.rs`, `src/update.rs`, `src/main.rs`.

**Interfaces:**
- Consumes: `Installed`, `Phase::Done`
- Produces:
  - `pub(crate) fn absolute_args(args: impl Iterator<Item = OsString>, cwd: &Path) -> Vec<OsString>`
  - `pub(crate) fn restart(installed: &Installed, args: &[OsString]) -> std::process::Command`
  - `pub(crate) type Reopen = Rc<RefCell<Option<std::process::Command>>>`, created in `main()` and cloned into `Updater`

Decisions:
- The only launch argument is the launch file. Make it absolute at startup.
- When `phase` becomes `Done`, `update_tick` stores the command in `Reopen` and sends `ViewportCommand::Close`. The normal close path saves preferences and stops the desktop bridge.
- After `run_native` returns, `main` takes the command. Linux uses `CommandExt::exec`, which replaces the process. macOS spawns `open -n <app>`, adding `--args` only if there are arguments.
- If starting the new version fails, print the error to stderr and exit 1. The update is already installed.

- [ ] **Step 1: Write the failing tests**

```rust
// absolute_args(["hosts.toml"], "/work")      == ["/work/hosts.toml"]
// absolute_args(["/etc/hosts.toml"], "/work") == ["/etc/hosts.toml"]
// restart(linux, ["/work/hosts.toml"]): program <path>, args ["/work/hosts.toml"]
// restart(mac, []):                     program "open", args ["-n", "<path>.app"]
// restart(mac, ["/work/hosts.toml"]):   args ["-n", "<path>.app", "--args", "/work/hosts.toml"]
```

Name them `launch_files_survive_a_restart` and `each_system_reopens_its_installed_copy`. Add `a_finished_update_closes_the_window_once`: with `phase` set to `Done`, the first `update_tick` stores a command and emits one `Close`, and a second emits none.

- [ ] **Step 2:** Run `cargo test update::`. Expected: FAIL, missing items.
- [ ] **Step 3:** Implement the functions and the `main()` wiring.
- [ ] **Step 4:** Run `cargo test`. Expected: PASS.
- [ ] **Step 5:** Commit `feat: reopen MuxRoost after an update`.

---

### Task 9: Documentation and full verification

**Files:** Modify `README.md`, `CHANGELOG.md`, `MASTER_PLAN.md`.

- [ ] **Step 1: README.** Cover these points in the existing sections:
  - Install: how to update from Settings, that 0.5.1 and earlier must be updated by hand once, and that `curl` is required.
  - Privacy: MuxRoost asks GitHub for the newest release shortly after startup and daily. GitHub sees the IP address, as with any web request. Name the setting that turns it off.
  - Security: the checksum detects a damaged download, not a compromised GitHub account.
  - Restore: quit MuxRoost, then copy the backup from `previous` in the data directory (`~/.local/share/muxroost` on Linux, `~/Library/Application Support/MuxRoost` on macOS) over the installed copy. Confirm both paths against `eframe::storage_dir` first.
  - Uninstall: mention the `previous` directory.
- [ ] **Step 2: CHANGELOG.** Under `## Unreleased`, add the update feature and the macOS installer fix.
- [ ] **Step 3: Automated checks.** Run `sh scripts/verify.sh`, `sh scripts/package.sh` and `sh tests/package.sh`. Expected: every check passes.
- [ ] **Step 4: Manual update on Linux.** In a temporary home and data directory, run a build whose version is temporarily lowered to `0.5.0` against the real 0.5.1 release. Expect a refusal with "The new version cannot run on this computer", because 0.5.1 has no `--version`. This checks the real download and that a refusal changes nothing. Kill any window 0.5.1 opens during the trial run.
- [ ] **Step 5: Manual success path on Linux and macOS.** Build two local packages, 9.0.0 and 9.0.1, in a scratch checkout whose `Source::default()` points at the fake `curl` and a local directory. Do not commit that change. Update from one to the other and record that:
  - the window reopens once, as 9.0.1, with the same tabs and launch file
  - a running tmux job survives
  - the tray or menu bar icon is not duplicated
  - on macOS, whether Gatekeeper blocks the app and whether notification or Terminal permissions are requested again
- [ ] **Step 6:** Record the results in `MASTER_PLAN.md` without names, hosts or personal paths.
- [ ] **Step 7:** Commit `docs: explain in-app updates`.

## Before release

The first version containing this must be installed by hand. Its first real update is the release after it, so publish a small follow-up release soon and confirm the update from the published files on both systems.
