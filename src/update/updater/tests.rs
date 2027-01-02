use super::*;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
use crate::update::lock;
use crate::update::tests::Fixture;
use std::{fs, thread};

const NEXT: Version = Version(9, 0, 0);
const HOUR: Duration = Duration::from_secs(60 * 60);

// Waits as the app would, one received message at a time.
fn wait_until(updater: &mut Updater, done: impl Fn(&Updater) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(updater) {
        assert!(Instant::now() < deadline, "stuck in {:?}", updater.phase);
        thread::sleep(Duration::from_millis(5));
        updater.receive();
    }
}

fn settle(updater: &mut Updater) {
    wait_until(updater, |u| {
        !matches!(
            u.phase,
            Phase::Checking | Phase::Downloading | Phase::Installing
        )
    });
}

fn checked(fixture: &Fixture, updater: &mut Updater, rt: &Runtime, version: &str) {
    let tag = format!("{}/tag/v{version}", fixture.source.releases);
    fs::write(fixture.dir.join("redirect"), tag).unwrap();
    updater.check(rt, &egui::Context::default());
    settle(updater);
}

#[test]
fn checks_run_after_startup_and_daily() {
    let mut updater = Updater::default();
    let now = SystemTime::now();
    let seconds = Duration::from_secs;
    assert!(!updater.due(true, seconds(9), now));
    assert!(updater.due(true, seconds(10), now));
    assert!(!updater.due(false, seconds(10), now));

    updater.checked = Some((now, true));
    assert!(!updater.due(true, HOUR, now + 23 * HOUR));
    assert!(updater.due(true, HOUR, now + 24 * HOUR));
    assert!(updater.due(true, HOUR, now - seconds(1)));
    assert!(!updater.due(false, HOUR, now + 24 * HOUR));
    assert_eq!(updater.wait(true, HOUR, now + 23 * HOUR), Some(HOUR));

    // A laptop that started offline should not wait a day.
    updater.checked = Some((now, false));
    assert!(!updater.due(true, HOUR, now + HOUR - seconds(1)));
    assert!(updater.due(true, HOUR, now + HOUR));

    // A question on screen, or work under way, is never interrupted.
    for phase in [
        Phase::Confirm,
        Phase::Checking,
        Phase::Downloading,
        Phase::Installing,
        Phase::Done,
    ] {
        updater.phase = phase.clone();
        assert!(!updater.due(true, HOUR, now + 24 * HOUR), "{phase:?}");
    }
}

#[test]
fn a_failed_check_keeps_a_known_update() {
    let fixture = Fixture::new("state-failed");
    let rt = Runtime::new().unwrap();
    let mut updater = Updater {
        source: fixture.source.clone(),
        ..Default::default()
    };
    checked(&fixture, &mut updater, &rt, "9.0.0");
    assert_eq!((updater.latest, &updater.phase), (Some(NEXT), &Phase::Idle));
    assert!(updater.available());
    assert!(updater.checked.is_some_and(|(_, ok)| ok));

    fs::remove_file(fixture.dir.join("redirect")).unwrap();
    updater.check(&rt, &egui::Context::default());
    assert_eq!(updater.phase, Phase::Checking);
    settle(&mut updater);
    assert_eq!(
        updater.phase,
        Phase::Failed("Could not reach GitHub".into())
    );
    assert_eq!(updater.latest, Some(NEXT));
    assert!(updater.checked.is_some_and(|(_, ok)| !ok));
    // Unlike a failed install, this does not stop the hourly retry.
    assert!(updater.due(true, HOUR, SystemTime::now() + HOUR));
}

#[test]
fn the_same_version_is_not_an_update() {
    let fixture = Fixture::new("state-same");
    let rt = Runtime::new().unwrap();
    let mut updater = Updater {
        source: fixture.source.clone(),
        // A release that was withdrawn is no longer offered.
        latest: Some(NEXT),
        ..Default::default()
    };
    checked(&fixture, &mut updater, &rt, env!("CARGO_PKG_VERSION"));
    assert_eq!(updater.phase, Phase::Current);
    assert!(!updater.available());
}

#[test]
fn a_second_request_while_busy_is_ignored() {
    let rt = Runtime::new().unwrap();
    let ctx = egui::Context::default();
    let mut updater = Updater::default();
    // Nothing here may reach the network if the guard ever breaks.
    updater.source.curl = "/missing/curl".into();
    for phase in [
        Phase::Checking,
        Phase::Downloading,
        Phase::Installing,
        Phase::Done,
    ] {
        updater.phase = phase.clone();
        assert!(updater.busy());
        updater.check(&rt, &ctx);
        assert_eq!(updater.phase, phase);
        updater.start(&rt, &ctx);
        assert_eq!(updater.phase, phase);
    }
}

// Records what would be sent, instead of showing a notification.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn announcements(updater: &mut Updater) -> mpsc::Receiver<Vec<OsString>> {
    let (sent, received) = mpsc::channel();
    updater.announce = Arc::new(move |command: Command| {
        let mut words = vec![command.get_program().to_owned()];
        words.extend(command.get_args().map(ToOwned::to_owned));
        sent.send(words).unwrap();
    });
    received
}

// An installed copy in a temporary home, with a newer release already found.
fn ready(fixture: &Fixture) -> Updater {
    let root = fs::canonicalize(&fixture.dir).unwrap();
    let home = root.join("a home");
    let exe = home.join(".local/bin/muxroost");
    fs::create_dir_all(exe.parent().unwrap()).unwrap();
    fs::write(&exe, "old").unwrap();
    Updater {
        source: fixture.source.clone(),
        latest: Some(NEXT),
        installed: package::installed(&exe, &home, "linux", "x86_64"),
        places: Some(install::Places {
            home,
            share: None,
            data: root.join("data"),
        }),
        exe: Some(exe),
        ..Default::default()
    }
}

#[test]
fn an_update_needs_an_installed_copy_and_a_newer_release() {
    let fixture = Fixture::new("state-refused");
    let rt = Runtime::new().unwrap();
    let ctx = egui::Context::default();
    let refused = |updater: &mut Updater, why: &str| {
        updater.phase = Phase::Idle;
        updater.start(&rt, &ctx);
        assert_eq!(updater.phase, Phase::Failed(why.into()));
    };
    const NOT_INSTALLED: &str = "This copy was not installed with install.sh. \
                                     Download the new version from the release page.";
    refused(
        &mut Updater {
            published: true,
            ..Default::default()
        },
        NOT_INSTALLED,
    );

    let mut updater = ready(&fixture);
    updater.latest = None;
    refused(&mut updater, "There is no newer version to install");

    // Replaced since startup, which matters more than anything else.
    updater.exe = Some("/somewhere/else".into());
    refused(
        &mut updater,
        "MuxRoost was replaced while running. Quit and reopen it.",
    );
    assert!(!fixture.dir.join("data").exists());
}

#[test]
fn a_refused_install_stays_until_the_user_acts() {
    let rt = Runtime::new().unwrap();
    let mut updater = Updater::default();
    updater.source.curl = "/missing/curl".into();
    let tomorrow = SystemTime::now() + 25 * HOUR;
    updater.start(&rt, &egui::Context::default());
    assert!(matches!(updater.phase, Phase::Failed(_)));
    assert!(!updater.due(true, HOUR, tomorrow));
    assert_eq!(updater.wait(true, HOUR, tomorrow), None);

    // Moving on from the message resumes the schedule.
    updater.phase = Phase::Idle;
    assert!(updater.due(true, HOUR, tomorrow));
}

#[test]
fn restored_copy_requires_restart_before_retry() {
    let mut app = crate::App::empty(Default::default(), vec![], String::new());
    app.settings = true;
    app.updates.latest = Some(NEXT);
    app.updates
        .tx
        .send(Message::Finished(Err(Error::Restored)))
        .unwrap();
    app.updates.receive();
    assert_eq!(app.updates.phase, Phase::RestoredRestartRequired);
    assert!(app.updates.busy());
    assert!(!app.updates.schedule_restart());
    let shown = crate::trust_tests::painted(&mut app);
    assert!(shown.contains("Quit and reopen"), "{shown}");
    assert!(!shown.contains("Try again"));
}

#[test]
fn settings_offer_no_retry_after_a_failed_restore() {
    const WHY: &str = "Its backup is somewhere.";
    let mut app = crate::App::empty(Default::default(), vec![], String::new());
    app.settings = true;
    // Nothing here may reach the network if the button is not disabled.
    app.updates.source.curl = "/missing/curl".into();
    app.updates.latest = Some(NEXT);
    app.updates.phase = Phase::Stuck(WHY.into());
    let shown = crate::trust_tests::painted(&mut app);
    let has = |text: &str| shown.lines().any(|line| line == text);
    for text in [WHY, "9.0.0 is available", "What's new", "Check now"] {
        assert!(has(text), "{text}: {shown}");
    }
    assert!(!has("Try again"), "{shown}");
    assert!(!has("Update and restart"), "{shown}");

    click(&mut app, "Check now");
    assert_eq!(app.updates.phase, Phase::Stuck(WHY.into()));
}

// Clicks what is painted as `label`.
fn click(app: &mut crate::App, label: &str) {
    let ctx = egui::Context::default();
    let mut pos = None;
    for _ in 0..3 {
        for shape in ctx.run(Default::default(), |ctx| app.render(ctx)).shapes {
            if let egui::Shape::Text(text) = shape.shape {
                if text.galley.text() == label {
                    pos = Some(text.pos + text.galley.rect.center().to_vec2());
                }
            }
        }
    }
    let pos = pos.unwrap();
    for pressed in [true, false] {
        let events = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ];
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    }
}

#[test]
fn leaving_settings_drops_the_restart_question() {
    let key = crate::sessions::Key {
        host: 0,
        pid: 1,
        started: 1,
        session: 1,
    };
    type Leave = fn(&mut crate::App, crate::sessions::Key, &egui::Context);
    let ways: [(&str, Leave); 3] = [
        ("closed", |app, _, _| app.settings = false),
        ("a terminal tab", |app, key, _| app.workspace.open(key)),
        ("Mini", |app, _, ctx| app.resize(ctx)),
    ];
    for (way, leave) in ways {
        let mut app = crate::App::empty(Default::default(), vec![], String::new());
        app.prefs.check_updates = false;
        app.updates.latest = Some(NEXT);
        app.settings = true;
        let ctx = egui::Context::default();
        let tick = |app: &mut crate::App| {
            let _ = ctx.run(Default::default(), |ctx| app.update_tick(ctx));
        };
        app.updates.phase = Phase::Confirm;
        tick(&mut app);
        assert_eq!(app.updates.phase, Phase::Confirm, "{way}");

        let _ = ctx.run(Default::default(), |ctx| leave(&mut app, key, ctx));
        tick(&mut app);
        assert_eq!(app.updates.phase, Phase::Idle, "{way}");
        // Which lets the automatic checks go on.
        assert!(app.updates.wait(true, HOUR, SystemTime::now()).is_some());

        // Nothing else depends on Settings being on screen.
        for phase in [
            Phase::Idle,
            Phase::Checking,
            Phase::Current,
            Phase::Downloading,
            Phase::Installing,
            Phase::Done,
            Phase::Failed("why".into()),
            Phase::Stuck("why".into()),
        ] {
            app.updates.phase = phase.clone();
            tick(&mut app);
            assert_eq!(app.updates.phase, phase, "{way}");
        }
    }
}

#[test]
fn a_download_that_panics_is_reported() {
    let rt = Runtime::new().unwrap();
    let mut updater = Updater::default();
    updater.run_install(&rt, &egui::Context::default(), async {
        panic!("a panic this test expects")
    });
    assert_eq!(updater.phase, Phase::Downloading);
    settle(&mut updater);
    let stopped = Phase::Failed("The update stopped unexpectedly".into());
    assert_eq!(updater.phase, stopped);
}

// The repaint clock can stop during sleep, so a day is never waited in one go.
#[test]
fn the_app_wakes_at_least_hourly_for_a_check() {
    let mut app = crate::App::empty(Default::default(), vec![], String::new());
    app.updates.checked = Some((SystemTime::now(), true));
    let ctx = egui::Context::default();
    let (delays, requested) = std::sync::mpsc::channel();
    ctx.set_request_repaint_callback(move |info| delays.send(info.delay).unwrap());
    app.update_tick(&ctx);
    let delay = requested.try_recv().unwrap();
    // egui takes one predicted frame off the request.
    assert!(
        delay <= HOUR && delay > HOUR - Duration::from_secs(1),
        "{delay:?}"
    );
}

#[test]
fn a_finished_update_closes_the_window_once() {
    use egui::{ViewportCommand, ViewportId};
    let fixture = Fixture::new("state-restart");
    let mut app = crate::App::empty(Default::default(), vec![], String::new());
    app.prefs.check_updates = false;
    app.updates = ready(&fixture);
    app.updates.args = vec!["/work/hosts.toml".into()];
    let reopen = app.updates.reopen.clone();
    let ctx = egui::Context::default();
    let closes = |app: &mut crate::App| {
        let output = ctx.run(Default::default(), |ctx| app.update_tick(ctx));
        let commands = &output.viewport_output[&ViewportId::ROOT].commands;
        let close = |command: &&ViewportCommand| **command == ViewportCommand::Close;
        commands.iter().filter(close).count()
    };
    assert_eq!(closes(&mut app), 0);

    // Without knowing what was installed there is nothing to reopen.
    app.updates.phase = Phase::Done;
    let installed = app.updates.installed.take();
    assert_eq!(closes(&mut app), 0);
    assert!(reopen.borrow().is_none());

    app.updates.installed = installed;
    assert_eq!(closes(&mut app), 1);
    assert_eq!(closes(&mut app), 0);
    let command = reopen.take().unwrap();
    assert_eq!(command.get_args().collect::<Vec<_>>(), ["/work/hosts.toml"]);
}

// These run a fake Linux release.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux {
    use super::*;
    use std::{os::unix::fs::PermissionsExt, path::Path};

    fn release(fixture: &Fixture, kind: &str) {
        let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/update/fixture.sh");
        let built = std::process::Command::new("sh")
            .arg(script)
            .arg(&fixture.dir)
            .args([&NEXT.to_string(), kind])
            .status()
            .unwrap();
        assert!(built.success(), "{kind}");
    }

    fn work_dirs(data: &Path) -> usize {
        fs::read_dir(data).map_or(0, |entries| {
            entries
                .filter(|e| {
                    let name = e.as_ref().unwrap().file_name();
                    name.to_string_lossy().starts_with("update-")
                })
                .count()
        })
    }

    // Read with `sh`, since running a file another thread may hold open can fail.
    fn reported(path: &Path) -> String {
        let output = std::process::Command::new("sh").arg(path).output().unwrap();
        String::from_utf8(output.stdout).unwrap()
    }

    #[test]
    fn an_update_runs_from_download_to_done() {
        let fixture = Fixture::new("state-good");
        release(&fixture, "good");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        updater.start(&rt, &egui::Context::default());
        assert_eq!(updater.phase, Phase::Downloading);
        settle(&mut updater);
        assert_eq!(updater.phase, Phase::Done);
        assert_eq!(reported(updater.exe.as_ref().unwrap()), "muxroost 9.0.0\n");
        assert_eq!(work_dirs(&fixture.dir.join("data")), 0);
        assert!(lock_is_free(&fixture));
    }

    const BUSY: &str = "Another copy of MuxRoost is installing an update.";

    fn lock_is_free(fixture: &Fixture) -> bool {
        lock::acquire(&fixture.dir.join("data")).unwrap().is_some()
    }

    // Starts an update and returns once its download is held open.
    fn held_download(fixture: &Fixture, updater: &mut Updater, rt: &Runtime) {
        release(fixture, "good");
        fs::write(fixture.dir.join("hold"), "").unwrap();
        updater.start(rt, &egui::Context::default());
        let stalled = fixture.dir.join("stalled");
        wait_until(updater, |_| stalled.exists());
    }

    #[test]
    fn a_copy_replaced_during_the_download_is_left_alone() {
        let fixture = Fixture::new("state-replaced-meanwhile");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        let exe = updater.exe.clone().unwrap();
        let backup = fixture.dir.join("data/previous/muxroost");
        fs::create_dir_all(backup.parent().unwrap()).unwrap();
        fs::write(&backup, "older").unwrap();
        held_download(&fixture, &mut updater, &rt);

        // As another window or install.sh would: a new file renamed over it.
        let newer = exe.with_extension("newer");
        fs::write(&newer, "newer build").unwrap();
        fs::rename(&newer, &exe).unwrap();
        fs::remove_file(fixture.dir.join("hold")).unwrap();
        settle(&mut updater);

        let why = "MuxRoost was replaced while running. Quit and reopen it.";
        assert_eq!(updater.phase, Phase::Failed(why.into()));
        assert_eq!(fs::read_to_string(&exe).unwrap(), "newer build");
        assert_eq!(fs::read_to_string(&backup).unwrap(), "older");
        assert!(lock_is_free(&fixture));
        assert_eq!(work_dirs(&fixture.dir.join("data")), 0);
    }

    #[test]
    fn the_installer_is_not_handed_the_lock() {
        let fixture = Fixture::new("state-inherited");
        // Fails the install if this shell holds the lock file open.
        let check = "if ls -l /proc/$$/fd | grep -q update.lock; then exit 1; fi\n";
        fs::write(fixture.dir.join("installer-check"), check).unwrap();
        release(&fixture, "checked-install");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        updater.start(&rt, &egui::Context::default());
        settle(&mut updater);
        assert_eq!(updater.phase, Phase::Done);
        assert!(fixture.dir.join("data/update.lock").exists());
    }

    #[test]
    fn an_update_waits_for_no_one_else_installing() {
        let fixture = Fixture::new("state-locked");
        release(&fixture, "good");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        let held = lock::acquire(&fixture.dir.join("data")).unwrap();
        updater.start(&rt, &egui::Context::default());
        settle(&mut updater);
        assert_eq!(updater.phase, Phase::Failed(BUSY.into()));
        let exe = updater.exe.clone().unwrap();
        assert_eq!(fs::read_to_string(exe).unwrap(), "old");
        assert!(!fixture.dir.join("data/previous").exists());
        drop(held);
    }

    // An installer that leaves nothing the backup could be restored over.
    fn no_way_back(fixture: &Fixture) -> (Updater, String) {
        let wreck = "rm -r \"$HOME/.local/bin\"\necho > \"$HOME/.local/bin\"\nexit 1\n";
        fs::write(fixture.dir.join("installer-check"), wreck).unwrap();
        release(fixture, "checked-install");
        let updater = ready(fixture);
        let why = format!(
            "The update failed and the previous version could not be restored. \
             Its backup is at {}",
            fs::canonicalize(&fixture.dir)
                .unwrap()
                .join("data/previous/muxroost")
                .display()
        );
        (updater, why)
    }

    #[test]
    fn a_failed_restore_is_final_and_announced() {
        let fixture = Fixture::new("state-stuck");
        let rt = Runtime::new().unwrap();
        let ctx = egui::Context::default();
        let (mut updater, why) = no_way_back(&fixture);
        let sent = announcements(&mut updater);
        updater.start(&rt, &ctx);
        settle(&mut updater);
        let stuck = Phase::Stuck(why.clone());
        assert_eq!(updater.phase, stuck);

        let words = sent.try_recv().unwrap();
        assert_eq!(words[0], "notify-send");
        // The text is one argument of its own, never part of a script.
        assert_eq!(words.last().unwrap(), why.as_str());
        assert!(sent.try_recv().is_err());

        // Nothing replaces it for the rest of the session.
        let tomorrow = SystemTime::now() + 25 * HOUR;
        assert!(updater.busy());
        assert_eq!(updater.wait(true, HOUR, tomorrow), None);
        updater.check(&rt, &ctx);
        assert_eq!(updater.phase, stuck);
        updater.start(&rt, &ctx);
        assert_eq!(updater.phase, stuck);
        assert!(lock_is_free(&fixture));
    }

    #[test]
    fn a_failed_restore_is_announced_after_the_window_closes() {
        let fixture = Fixture::new("state-stuck-quit");
        let rt = Runtime::new().unwrap();
        let (mut updater, why) = no_way_back(&fixture);
        let sent = announcements(&mut updater);
        let backup = fixture.dir.join("data/previous/muxroost");
        updater.start(&rt, &egui::Context::default());
        wait_until(&mut updater, |_| backup.exists());
        drop(rt);
        assert_eq!(sent.try_recv().unwrap().last().unwrap(), why.as_str());
    }

    #[test]
    fn an_ordinary_failure_is_not_announced() {
        let fixture = Fixture::new("state-quiet");
        release(&fixture, "broken-install");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        let sent = announcements(&mut updater);
        updater.start(&rt, &egui::Context::default());
        settle(&mut updater);
        assert_eq!(updater.phase, Phase::RestoredRestartRequired);
        assert!(sent.try_recv().is_err());
    }

    #[test]
    fn a_failed_update_removes_its_working_directory() {
        for (kind, why) in [
            ("checksum", "The download does not match its checksum"),
            (
                "early-exit",
                "The update could not be installed. Your current version is unchanged.",
            ),
        ] {
            let fixture = Fixture::new(&format!("state-{kind}"));
            release(&fixture, kind);
            let rt = Runtime::new().unwrap();
            let mut updater = ready(&fixture);
            updater.start(&rt, &egui::Context::default());
            settle(&mut updater);
            assert_eq!(updater.phase, Phase::Failed(why.into()), "{kind}");
            assert_eq!(work_dirs(&fixture.dir.join("data")), 0, "{kind}");
            assert!(lock_is_free(&fixture), "{kind}");
        }
    }

    #[test]
    fn an_install_error_outlasts_an_overdue_check() {
        let fixture = Fixture::new("state-unread");
        release(&fixture, "early-exit");
        let mut app = crate::App::empty(Default::default(), vec![], String::new());
        app.updates = ready(&fixture);
        let ctx = egui::Context::default();
        app.updates.start(&app.runtime, &ctx);
        // Falls due while the install runs.
        app.updates.checked = Some((SystemTime::now() - 25 * HOUR, true));

        let deadline = Instant::now() + Duration::from_secs(20);
        while matches!(app.updates.phase, Phase::Downloading | Phase::Installing) {
            assert!(Instant::now() < deadline, "stuck");
            thread::sleep(Duration::from_millis(5));
            app.update_tick(&ctx);
        }
        let why = "The update could not be installed. Your current version is unchanged.";
        app.update_tick(&ctx);
        assert_eq!(app.updates.phase, Phase::Failed(why.into()));

        app.updates.check(&app.runtime, &ctx);
        assert_eq!(app.updates.phase, Phase::Checking);
        settle(&mut app.updates);
        assert_eq!(app.updates.phase, Phase::Idle);
        let tomorrow = SystemTime::now() + 25 * HOUR;
        assert!(app.updates.due(true, HOUR, tomorrow));
    }

    #[test]
    fn quitting_during_an_install_keeps_the_package_until_it_finishes() {
        let fixture = Fixture::new("state-quit-install");
        release(&fixture, "slow-install");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        let (installed, places) = (updater.installed.clone(), updater.places.clone());
        let backup = install::backup_path(&installed.unwrap(), &places.unwrap());
        updater.start(&rt, &egui::Context::default());
        // The backup is the installer's first step, so its thread is running.
        wait_until(&mut updater, |_| backup.exists());
        drop(rt);
        assert_eq!(reported(updater.exe.as_ref().unwrap()), "muxroost 9.0.0\n");
        assert_eq!(work_dirs(&fixture.dir.join("data")), 0);
    }

    #[test]
    fn quitting_during_a_download_removes_the_working_directory() {
        let fixture = Fixture::new("state-quit-download");
        release(&fixture, "good");
        fs::write(fixture.dir.join("stall"), "").unwrap();
        let stalled = fixture.dir.join("stalled");
        let rt = Runtime::new().unwrap();
        let mut updater = ready(&fixture);
        updater.start(&rt, &egui::Context::default());
        wait_until(&mut updater, |_| stalled.exists());

        let data = fixture.dir.join("data");
        let work = data.join(format!("update-{}", std::process::id()));
        let mode = fs::metadata(work).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
        drop(rt);
        assert_eq!(work_dirs(&data), 0);
        let exe = updater.exe.as_ref().unwrap();
        assert_eq!(fs::read_to_string(exe).unwrap(), "old");
    }
}
