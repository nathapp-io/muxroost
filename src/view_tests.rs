use super::*;
use sessions::Key;
use trust_tests::{app, host, painted, pane, position, reply, sample};

fn click(app: &mut App, label: &str) {
    let ctx = egui::Context::default();
    let pos = position(&ctx, app, label);
    for pressed in [true, false] {
        let input = egui::RawInput {
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    }
}

fn order(text: &str, names: &[&str]) -> Vec<usize> {
    names.iter().map(|n| text.find(n).unwrap()).collect()
}

#[test]
fn sessions_needing_attention_come_before_pinned_ones() {
    let mut app = app(false);
    let mut rows = sample();
    rows.swap(0, 2); // fixture-3, fixture-2, fixture-1 (waiting), fixture-4
    reply(&mut app, Ok(rows));
    app.scope = Scope::All;
    app.servers[0].favorites.insert(4);
    app.servers[0].inventory.get_mut().take();
    let text = painted(&mut app);
    let at = order(&text, &["fixture-1", "fixture-4", "fixture-2", "fixture-3"]);
    assert!(at.is_sorted(), "{at:?}");
    assert_eq!(app.preview_key.unwrap().session, 1);
}

#[test]
fn a_new_alert_moves_its_row_but_not_the_selection() {
    let mut app = app(false);
    let mut rows = vec![pane(1, ""), pane(2, ""), pane(3, "")];
    reply(&mut app, Ok(rows.clone()));
    app.scope = Scope::All;
    app.preview_key = Some(Key::of(0, &rows[1]));
    painted(&mut app);
    rows[2].event = "waiting:codex-auto".into();
    reply(&mut app, Ok(rows));
    let text = painted(&mut app);
    // The first match is the table row. The preview comes after the table.
    assert!(order(&text, &["fixture-3", "fixture-1", "fixture-2"]).is_sorted());
    assert_eq!(app.preview_key.unwrap().session, 2);
    // Up twice from the third row reaches the alert.
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    for _ in 0..2 {
        input.events.push(egui::Event::Key {
            key: egui::Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        });
    }
    app.navigation_input(&ctx, &mut input);
    let _ = ctx.run(input, |ctx| app.render(ctx));
    assert_eq!(app.preview_key.unwrap().session, 3);
}

#[test]
fn alerts_button_leaves_terminal_clients_attached() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(2, ""));
    app.tabs
        .insert(key, Tab::test_client(egui::Context::default()));
    app.workspace.open(key);
    click(&mut app, "1 alert");
    assert!(app.scope == Scope::Attention && app.workspace.primary.is_none());
    assert!(app.tabs.get_mut(&key).unwrap().live());
    assert_eq!(app.workspace.order, [key]);
}

#[test]
fn alerts_button_opens_the_waiting_sessions() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    click(&mut app, "1 alert");
    assert!(app.scope == Scope::Attention);
    assert!(app.dialog.is_none());
}

#[test]
fn empty_lists_explain_the_reason() {
    let mut app = app(false);
    app.servers[0].next = Instant::now() + Duration::from_secs(60);
    app.scope = Scope::All;
    assert!(painted(&mut app).contains("Connecting to fixture.invalid"));

    reply(&mut app, Err("SSH timed out"));
    app.scope = Scope::All;
    let text = painted(&mut app);
    assert!(text.contains("fixture.invalid · SSH timed out"));
    assert!(text.contains("Retry"));

    reply(&mut app, Err("No server"));
    app.scope = Scope::All;
    assert!(painted(&mut app).contains("No tmux sessions yet"));

    reply(&mut app, Ok(vec![pane(1, "")]));
    app.scope = Scope::Attention;
    assert!(painted(&mut app).contains("Nothing needs attention"));
    app.scope = Scope::Pinned;
    assert!(painted(&mut app).contains("No pinned sessions"));
    app.scope = Scope::All;
    app.filter = "missing".into();
    assert!(painted(&mut app).contains("No sessions match “missing”"));
}

#[test]
fn nothing_needs_attention_is_not_claimed_while_a_host_is_unreachable() {
    let mut app = app(false);
    reply(&mut app, Ok(vec![pane(1, "")]));
    let mut other = host();
    other.alias = "other.invalid".into();
    app.add(other, false);
    app.servers[1].status = "SSH timed out".into();
    app.servers[1].next = Instant::now() + Duration::from_secs(60);
    app.scope = Scope::Attention;
    let text = painted(&mut app);
    assert!(text.contains("Nothing needs attention on connected hosts"));
    assert!(text.contains("other.invalid · SSH timed out"));
}

#[test]
fn unfinished_connections_are_never_reported_as_all_clear() {
    let mut app = app(false);
    reply(&mut app, Ok(vec![pane(1, "")]));
    let mut other = host();
    other.alias = "other.invalid".into();
    app.add(other, false);
    app.servers[1].next = Instant::now() + Duration::from_secs(60);
    // Reconnect keeps the old status while the request runs.
    for (status, busy) in [("Connecting", false), ("Disconnected", true)] {
        app.servers[1].status = status.into();
        app.servers[1].busy = busy;
        for (scope, filter) in [
            (Scope::Attention, ""),
            (Scope::Pinned, ""),
            (Scope::All, "missing"),
        ] {
            app.scope = scope;
            app.filter = filter.into();
            let text = painted(&mut app);
            assert!(text.contains("Connecting to other.invalid"), "{text}");
            assert!(!text.contains("Nothing needs attention\n"));
        }
    }
    app.filter.clear();
    app.disconnect(1);
    app.scope = Scope::Attention;
    assert!(painted(&mut app).contains("Nothing needs attention on connected hosts"));
    app.scope = Scope::Host(1);
    let text = painted(&mut app);
    assert!(text.contains("This host is disconnected"));
    assert!(!text.contains("No connected hosts"));
}

#[test]
fn session_hint_appears_only_when_creation_is_possible() {
    let mut app = app(false);
    reply(&mut app, Err("No server"));
    app.scope = Scope::All;
    assert!(painted(&mut app).contains("Choose + Session"));
    app.servers[0].creation = Some(ProtectedCreation {
        before: Default::default(),
        returned: None,
    });
    assert!(!painted(&mut app).contains("Choose + Session"));
}

#[test]
fn retry_starts_one_read_only_poll() {
    let mut app = app(false);
    reply(&mut app, Err("SSH authentication failed"));
    assert!(app.servers[0].paused);
    app.scope = Scope::All;
    click(&mut app, "Retry");
    assert!(app.servers[0].busy && app.servers[0].pending.is_some());
    let generation = app.servers[0].generation;
    click(&mut app, "Retry");
    assert_eq!(app.servers[0].generation, generation);
}

#[test]
fn new_session_is_available_from_every_dashboard_view() {
    for scope in [Scope::All, Scope::Attention, Scope::Pinned] {
        let mut app = app(false);
        reply(&mut app, Ok(sample()));
        app.scope = scope;
        click(&mut app, "+ Session");
        assert_eq!(app.create, Some(0));
        assert!(app.servers[0].pending.is_none());
    }
    let mut app = app(false);
    reply(&mut app, Err("SSH timed out"));
    app.scope = Scope::All;
    click(&mut app, "+ Session");
    assert_eq!(app.create, None);
}

#[test]
fn dashboard_shows_time_in_state() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(1, ""));
    let since = Instant::now().checked_sub(Duration::from_secs(12 * 60 + 5));
    app.servers[0].timers.get_mut(&key).unwrap().1 = since.unwrap();
    assert!(painted(&mut app).contains("12m"));
}

#[test]
fn counts_are_singular_and_the_changed_counter_is_gone() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    let text = painted(&mut app);
    assert!(!text.contains("1 alerts") && text.contains("1 alert"));
    assert!(!text.contains("changed"));
}

#[test]
fn rows_and_row_buttons_have_spoken_names() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    // egui reports the same description it would hand to a screen reader.
    let described = |app: &mut App, label: &str| {
        let ctx = egui::Context::default();
        let pos = position(&ctx, app, label);
        let mut names = Vec::new();
        for pressed in [true, false] {
            let input = egui::RawInput {
                events: vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                ..Default::default()
            };
            let out = ctx.run(input, |ctx| app.render(ctx));
            for event in out.platform_output.events {
                if let egui::output::OutputEvent::Clicked(info) = event {
                    names.extend(info.label);
                }
            }
        }
        names
    };
    for (target, expected) in [
        (
            "fixture-1",
            "fixture-1, fixture.invalid, Claude Code, waiting",
        ),
        ("•••", "Actions for fixture-1"),
        ("☆", "Pin fixture-1"),
    ] {
        let names = described(&mut app, target);
        assert!(names.iter().any(|n| n == expected), "{expected}: {names:?}");
    }
}

use update::{Phase, Version};

const NEXT: Version = Version(0, 6, 0);
const AVAILABLE: &str = "0.6.0 is available";
const NOT_INSTALLED: &str =
    "This copy was not installed with install.sh. Download the new version from the release page.";

// Settings is open, and nothing a click starts here can reach the network.
fn settings_app() -> App {
    let mut app = app(false);
    app.settings = true;
    app.updates.source.curl = "/missing/curl".into();
    app
}

// What `installed` records at startup, taken from a temporary home. It has no
// `places`, so starting an install is refused before anything is downloaded.
fn installed_copy(name: &str) -> Option<update::package::Installed> {
    let home = std::env::temp_dir().join(format!("muxroost-view-{}-{name}", std::process::id()));
    let exe = home.join(".local/bin/muxroost");
    std::fs::create_dir_all(exe.parent().unwrap()).unwrap();
    std::fs::write(&exe, "old").unwrap();
    let found = update::package::installed(&exe, &home, "linux", "x86_64");
    std::fs::remove_dir_all(&home).unwrap();
    assert!(found.is_some());
    found
}

fn lines(app: &mut App) -> Vec<String> {
    painted(app).lines().map(str::to_owned).collect()
}

fn assert_shows(app: &mut App, shown: &[&str], hidden: &[&str]) {
    let lines = lines(app);
    let has = |text: &&str| lines.iter().any(|line| line == text);
    let phase = &app.updates.phase;
    for text in shown {
        assert!(has(text), "{phase:?} lacks {text:?}: {lines:?}");
    }
    for text in hidden {
        assert!(!has(text), "{phase:?} shows {text:?}");
    }
}

#[test]
fn the_restart_warning_promises_only_the_tabs_that_are_saved() {
    const ALL: &str = "Your tabs will return after the restart.";
    const SOME: &str = "Tabs on saved hosts and this computer's default connection will return after the restart. Other tabs will not.";
    const NONE: &str = "Your tabs will not be restored.";
    let local = |socket: Option<&str>| Host {
        alias: ":local".into(),
        socket: socket.map(Into::into),
        ..host()
    };
    let other = Host {
        alias: "other.invalid".into(),
        ..host()
    };
    // Server 0 is a temporary host, 1 a saved one, 2 this computer's default
    // connection and 3 a named socket on this computer.
    let mut app = settings_app();
    app.add(
        Host {
            alias: "saved.invalid".into(),
            ..host()
        },
        true,
    );
    app.add(local(None), false);
    app.add(local(Some("named")), false);
    app.add(other, false);
    app.updates.latest = Some(NEXT);
    app.updates.phase = Phase::Confirm;
    let tab = |server| Key::of(server, &pane(1, ""));
    let mut warns = |open: &[usize], expected: &str| {
        app.workspace.order = open.iter().copied().map(tab).collect();
        let shown = painted(&mut app).replace('\n', " ");
        for text in [ALL, SOME, NONE] {
            assert_eq!(shown.contains(text), text == expected, "{open:?}: {shown}");
        }
    };
    warns(&[], ALL);
    warns(&[1, 2], ALL);
    warns(&[1, 0], SOME);
    warns(&[2, 3], SOME);
    warns(&[0, 4], NONE);
    warns(&[3], NONE);

    // A restored tab that has not been opened yet is kept all the same.
    let placeholder = SavedKey {
        host: app.servers[1].host.clone(),
        pid: 42,
        started: 53,
        session: 2,
    };
    app.prefs.tabs = vec![placeholder];
    app.workspace.order = vec![tab(0)];
    assert!(painted(&mut app).replace('\n', " ").contains(SOME));

    app.prefs.restore_tabs = false;
    for open in [vec![], vec![tab(1)], vec![tab(0), tab(1)]] {
        app.workspace.order = open;
        let shown = painted(&mut app).replace('\n', " ");
        assert!(shown.contains(NONE), "{shown}");
        assert!(!shown.contains(ALL) && !shown.contains(SOME), "{shown}");
    }
}

#[test]
fn settings_describe_each_update_state() {
    const CHECK: [&str; 2] = ["Check for updates automatically", "Check now"];
    const DETACH: &str = "Open terminals will detach. Their tmux sessions keep running.";
    let mut app = settings_app();
    assert_shows(
        &mut app,
        &CHECK,
        &[
            "MuxRoost is up to date",
            AVAILABLE,
            "What's new",
            "Update and restart",
            "Try again",
            "Restart and update",
        ],
    );

    app.updates.phase = Phase::Checking;
    assert_shows(&mut app, &["Checking for updates…"], &[]);
    app.updates.phase = Phase::Current;
    assert_shows(&mut app, &["MuxRoost is up to date"], &[]);

    app.updates.latest = Some(NEXT);
    app.updates.installed = installed_copy("states");
    app.updates.phase = Phase::Idle;
    assert_shows(
        &mut app,
        &[AVAILABLE, "What's new", "Update and restart"],
        &[NOT_INSTALLED],
    );

    app.updates.phase = Phase::Confirm;
    app.prefs.restore_tabs = true;
    assert_shows(
        &mut app,
        &[
            DETACH,
            "Your tabs will return after the restart.",
            "Restart and update",
            "Cancel",
        ],
        &["Update and restart", "Your tabs will not be restored."],
    );
    app.prefs.restore_tabs = false;
    assert_shows(
        &mut app,
        &[DETACH, "Your tabs will not be restored."],
        &["Your tabs will return after the restart."],
    );

    for (phase, text) in [
        (Phase::Downloading, "Downloading 0.6.0…"),
        (Phase::Installing, "Installing 0.6.0…"),
        (Phase::Done, "Restarting…"),
    ] {
        app.updates.phase = phase;
        assert_shows(&mut app, &[text], &["Update and restart"]);
    }

    app.updates.phase = Phase::Failed("Could not reach GitHub".into());
    assert_shows(
        &mut app,
        &[
            "Could not reach GitHub",
            AVAILABLE,
            "What's new",
            "Try again",
        ],
        &["Update and restart"],
    );
    // With no version to name, the link still leads to the releases.
    app.updates.latest = None;
    assert_shows(
        &mut app,
        &["Could not reach GitHub", "Try again", "What's new"],
        &[AVAILABLE],
    );
}

#[test]
fn a_system_without_a_package_says_so() {
    const NONE: &str = "No update is published for this system. See the release page.";
    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    // As on Linux aarch64, where no copy counts as installed.
    app.updates.published = false;
    assert_shows(
        &mut app,
        &[AVAILABLE, "What's new", NONE],
        &[NOT_INSTALLED, "Update and restart"],
    );
    app.updates.published = true;
    assert_shows(&mut app, &[NOT_INSTALLED], &[NONE]);
}

#[test]
fn updating_asks_before_restarting() {
    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    app.updates.installed = installed_copy("asks");
    click(&mut app, "Update and restart");
    assert_eq!(app.updates.phase, Phase::Confirm);
    click(&mut app, "Cancel");
    assert_eq!(app.updates.phase, Phase::Idle);
    assert_shows(&mut app, &[AVAILABLE, "Update and restart"], &[]);

    // Only this button starts an install, which this copy refuses at once.
    click(&mut app, "Update and restart");
    click(&mut app, "Restart and update");
    assert!(matches!(app.updates.phase, Phase::Failed(_)));
}

#[test]
fn trying_again_never_skips_the_restart_warning() {
    let mut app = settings_app();
    app.updates.phase = Phase::Failed("Could not reach GitHub".into());
    click(&mut app, "Try again");
    assert_eq!(app.updates.phase, Phase::Checking);

    // A copy that cannot install an update can only check again.
    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    app.updates.phase = Phase::Failed("Could not reach GitHub".into());
    click(&mut app, "Try again");
    assert_eq!(app.updates.phase, Phase::Checking);

    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    app.updates.installed = installed_copy("again");
    app.updates.phase = Phase::Failed("The download does not match its checksum".into());
    click(&mut app, "Try again");
    assert_eq!(app.updates.phase, Phase::Confirm);
}

#[test]
fn check_now_waits_for_questions_and_work() {
    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    for phase in [
        Phase::Confirm,
        Phase::Downloading,
        Phase::Installing,
        Phase::Done,
    ] {
        app.updates.phase = phase.clone();
        click(&mut app, "Check now");
        assert_eq!(app.updates.phase, phase);
    }
    app.updates.phase = Phase::Current;
    click(&mut app, "Check now");
    assert_eq!(app.updates.phase, Phase::Checking);
}

#[test]
fn a_question_without_a_known_version_is_dropped() {
    let mut app = settings_app();
    app.updates.phase = Phase::Confirm;
    assert_shows(&mut app, &["Check now"], &["Restart and update"]);
    assert_eq!(app.updates.phase, Phase::Idle);
}

#[test]
fn automatic_checks_can_be_turned_off() {
    let mut app = settings_app();
    assert!(app.prefs.check_updates);
    click(&mut app, "Check for updates automatically");
    assert!(!app.prefs.check_updates);
}

#[test]
fn copies_without_an_installer_cannot_update() {
    let mut app = settings_app();
    app.updates.published = true;
    app.updates.latest = Some(NEXT);
    assert_shows(
        &mut app,
        &[AVAILABLE, "What's new", NOT_INSTALLED],
        &["Update and restart"],
    );
}

#[test]
fn update_rows_wrap_in_a_narrow_window() {
    let mut app = settings_app();
    app.updates.latest = Some(NEXT);
    app.updates.installed = installed_copy("narrow");
    let why = "The update failed. The previous version is kept at \
               /a/very/long/directory/name/that/goes/on/MuxRoost/backup/muxroost";
    let mut screen = split_tests::Screen::with(app, 360., 700.);
    for phase in [Phase::Idle, Phase::Confirm, Phase::Failed(why.into())] {
        screen.app.updates.phase = phase.clone();
        screen.frame(vec![]);
        for shape in screen.frame(vec![]).shapes {
            if let egui::Shape::Text(t) = &shape.shape {
                let right = t.pos.x + t.galley.rect.right();
                let text = t.galley.text();
                let ours = [AVAILABLE, "Update and restart", "Open terminals", why]
                    .iter()
                    .any(|start| text.starts_with(start));
                assert!(!ours || right <= 360., "{phase:?} {text:?} ends at {right}");
            }
        }
    }
    // The path is all there, not cut short.
    assert!(screen.texts().iter().any(|(t, _)| t.ends_with("/muxroost")));
}

#[tokio::test]
async fn opening_the_release_page_reports_failure() {
    let page = "https://fixture.invalid/tag/v0.6.0";
    assert!(update::view::opened("true", page).await);
    assert!(!update::view::opened("false", page).await);
    assert!(!update::view::opened("/missing/opener", page).await);
}

// `main` keeps one end of the slot while the app fills the other.
fn app_with_a_finished_update(name: &str, reopen: &update::Reopen) -> App {
    let mut app = app(false);
    app.share_reopen(reopen);
    app.prefs.check_updates = false;
    app.updates.installed = installed_copy(name);
    app.updates.phase = Phase::Done;
    app.update_tick(&egui::Context::default());
    app
}

fn window_error() -> eframe::Result<()> {
    Err(eframe::Error::AppCreation("no window".into()))
}

#[test]
fn a_pending_restart_runs_even_after_a_window_error() {
    for result in [Ok(()), window_error()] {
        let reopen = update::Reopen::default();
        drop(app_with_a_finished_update("restarts", &reopen));
        let mut launched = vec![];
        let ended = after_window(result, &reopen, |command| {
            launched.push(command.get_program().to_owned());
            Ok(())
        });
        assert!(ended.unwrap().is_ok());
        assert_eq!(launched.len(), 1);
        assert!(launched[0].to_string_lossy().ends_with("muxroost"));
    }

    // Without one, the window's own result stands.
    let ended = after_window(window_error(), &Default::default(), |_| {
        panic!("nothing to launch")
    });
    assert!(ended.unwrap().is_err());
}

#[test]
fn a_restart_that_fails_is_handed_back_to_main() {
    let reopen = update::Reopen::default();
    drop(app_with_a_finished_update("stays-closed", &reopen));
    let ended = after_window(Ok(()), &reopen, |_| Err(std::io::Error::other("refused")));
    assert_eq!(ended.unwrap_err().to_string(), "refused");
}

#[test]
fn a_release_page_that_cannot_open_is_reported_in_settings() {
    let mut app = settings_app();
    app.page_errors.0.send(()).unwrap();
    app.sync(&egui::Context::default());
    const FAILED: &str = "Error · Could not open the release page";
    assert_eq!(lines(&mut app).iter().filter(|l| *l == FAILED).count(), 1);
}

// Clicks leftwards along the toolbar until the Settings icon answers. It has no text.
fn settings_icon_name(screen: &mut split_tests::Screen) -> String {
    let y = screen
        .texts()
        .iter()
        .find(|(t, _)| t == "1 alert")
        .unwrap()
        .1
        .center()
        .y;
    let mut x = screen.size.x - 14.;
    while x > 0. {
        let names = clicked_names(screen, egui::pos2(x, y));
        if let Some(name) = names.last().filter(|n| n.starts_with("Settings")) {
            return name.clone();
        }
        x -= 14.;
    }
    panic!("no Settings icon");
}

// The names a screen reader would hear for a click.
fn clicked_names(screen: &mut split_tests::Screen, pos: egui::Pos2) -> Vec<String> {
    let mut names = vec![];
    screen.frame(vec![egui::Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        let out = screen.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
        for event in out.platform_output.events {
            if let egui::output::OutputEvent::Clicked(info) = event {
                names.extend(info.label);
            }
        }
    }
    names
}

fn badges(screen: &mut split_tests::Screen) -> usize {
    let shapes = screen.frame(vec![]).shapes;
    shapes
        .iter()
        .filter(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.fill == theme::MINT && c.radius == 3.5))
        .count()
}

#[test]
fn settings_buttons_announce_an_update() {
    for latest in [None, Some(NEXT)] {
        let expected = match latest {
            Some(_) => "Settings, update available",
            None => "Settings",
        };
        let open = |terminal: bool| {
            let mut app = app(false);
            reply(&mut app, Ok(sample()));
            app.scope = Scope::All;
            app.updates.latest = latest;
            if terminal {
                let key = Key::of(0, &pane(2, ""));
                app.tabs
                    .insert(key, Tab::test_client(egui::Context::default()));
                app.workspace.open(key);
            }
            split_tests::Screen::with(app, 1200., 700.)
        };

        // The dashboard toolbar and the sidebar footer.
        let mut screen = open(false);
        let shown: Vec<_> = screen.texts();
        let buttons: Vec<_> = shown.iter().filter(|(t, _)| t == "Settings").collect();
        assert_eq!(buttons.len(), 2);
        assert_eq!(badges(&mut screen), if latest.is_some() { 2 } else { 0 });
        for (_, rect) in buttons {
            let mut screen = open(false);
            let names = clicked_names(&mut screen, rect.center());
            assert_eq!(
                names.last().map(String::as_str),
                Some(expected),
                "{names:?}"
            );
        }

        // The terminal toolbar.
        let mut screen = open(true);
        assert_eq!(badges(&mut screen), if latest.is_some() { 2 } else { 0 });
        assert_eq!(settings_icon_name(&mut screen), expected);
    }
}
