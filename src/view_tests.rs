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
    assert!(painted(&mut app).contains("Choose New session"));
    app.servers[0].creation = Some(ProtectedCreation {
        before: Default::default(),
        returned: None,
    });
    assert!(!painted(&mut app).contains("Choose New session"));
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
        click(&mut app, "New session");
        assert_eq!(app.create, Some(0));
        assert!(app.servers[0].pending.is_none());
    }
    let mut app = app(false);
    reply(&mut app, Err("SSH timed out"));
    app.scope = Scope::All;
    click(&mut app, "New session");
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
        ("•••", "Actions for fixture-1 on fixture.invalid"),
        ("☆", "Pin fixture-1 on fixture.invalid"),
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

        // Settings has one entry. Profiles in the sidebar opens host management.
        let mut screen = open(false);
        let shown: Vec<_> = screen.texts();
        let buttons: Vec<_> = shown.iter().filter(|(t, _)| t == "Settings").collect();
        assert_eq!(buttons.len(), 1);
        assert_eq!(badges(&mut screen), if latest.is_some() { 1 } else { 0 });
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
        assert_eq!(badges(&mut screen), if latest.is_some() { 1 } else { 0 });
        assert_eq!(settings_icon_name(&mut screen), expected);
    }
}

fn keypress(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

fn press_label(screen: &mut split_tests::Screen, name: &str) {
    let pos = screen.exact(name).center();
    // Let a newly opened hover tooltip settle before pressing.
    screen.frame(vec![egui::Event::PointerMoved(pos)]);
    screen.frame(vec![]);
    screen.click(pos);
}

#[test]
fn preview_follows_alert_unless_user_has_picked_a_pane() {
    let mut app = app(false);
    let shell = pane(1, "");
    let mut agent = pane(1, "waiting:claude-auto");
    agent.pane = 7;
    reply(&mut app, Ok(vec![shell.clone(), agent.clone()]));
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    assert_eq!(screen.app.watch.as_ref().unwrap().pane.pane, 7);
    press_label(&mut screen, "@1  %7");
    assert!(screen.ctx.memory(|m| m.any_popup_open()));
    let choice = screen.visible("@1 %1 · sh").unwrap().center();
    screen.click(choice);
    reply(&mut screen.app, Ok(vec![agent.clone(), shell.clone()]));
    screen.frame(vec![]);
    assert_eq!(screen.app.watch.as_ref().unwrap().pane.pane, 1);
    press_label(&mut screen, "waiting in %7 · View");
    assert_eq!(screen.app.watch.as_ref().unwrap().pane.pane, 7);
    reply(&mut screen.app, Ok(vec![shell]));
    screen.frame(vec![]);
    assert_eq!(screen.app.watch.as_ref().unwrap().pane.pane, 1);
}

#[test]
fn duplicate_tabs_and_compact_rows_identify_their_hosts() {
    let mut app = app(true);
    let other = Host {
        alias: "second.invalid".into(),
        ..host()
    };
    app.add(other.clone(), true);
    for server in &mut app.servers {
        server.receive(vec![pane(1, "")], true);
    }
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 480., 600.);
    for id in 0..2 {
        let label = screen.app.target_host(id);
        assert!(screen.visible(&label).is_some());
    }
    for id in 0..2 {
        let key = Key::of(id, &pane(1, ""));
        let mut tab = Tab::test_client(screen.ctx.clone());
        tab.name = "deploy".into();
        screen.app.tabs.insert(key, tab);
        screen.app.workspace.open(key);
    }
    screen.size = egui::vec2(1100., 700.);
    let shown = screen.texts();
    for (label, count) in [
        ("fixture.invalid / deploy", 1),
        ("second.invalid / deploy", 2),
    ] {
        assert_eq!(shown.iter().filter(|(s, _)| s == label).count(), count);
    }
    screen.app.prefs.set_display_name(&host(), "Lab");
    screen.app.prefs.set_display_name(&other, "Lab");
    assert_ne!(screen.app.target_host(0), screen.app.target_host(1));
}

#[test]
fn profile_removal_requires_explicit_confirmation() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    app.servers[0].favorites.insert(1);
    app.servers[0].muted.insert(2);
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    press_label(&mut screen, "Profiles");
    press_label(&mut screen, "Forget");
    assert!(screen.visible("Forget profile").is_some());
    screen.frame(vec![keypress(egui::Key::Escape)]);
    assert!(screen.app.dialog.is_none());
    assert_eq!(screen.app.snapshot().pins.len(), 1);
    assert_eq!(screen.app.snapshot().mutes.len(), 1);
    press_label(&mut screen, "Forget");
    press_label(&mut screen, "Forget profile");
    let prefs = screen.app.snapshot();
    assert!(prefs.saved.is_empty() && prefs.pins.is_empty() && prefs.mutes.is_empty());
    assert_eq!(screen.app.servers[0].panes.len(), 4);
}

#[test]
fn new_host_enter_and_click_save_and_connect_while_alternatives_stay_distinct() {
    for (action, saved, connected) in [
        ("Enter", true, true),
        ("Save and connect", true, true),
        ("Save only", true, false),
        ("Connect once", false, true),
    ] {
        let mut app = App::empty(Preferences::default(), vec!["alias".into()], String::new());
        app.form.alias = "fixture.invalid".into();
        let mut screen = split_tests::Screen::with(app, 700., 600.);
        if action == "Enter" {
            press_label(&mut screen, "fixture.invalid");
            screen.frame(vec![keypress(egui::Key::Enter)]);
        } else {
            press_label(&mut screen, action);
        }
        assert_eq!(screen.app.prefs.saved.contains(&host()), saved, "{action}");
        assert_eq!(!screen.app.servers.is_empty(), connected, "{action}");
    }
}

#[test]
fn accesskit_exposes_muting_selection_and_copy_readiness() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    app.servers[0].muted.insert(1);
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    screen.ctx.enable_accesskit();
    let tree = screen
        .frame(vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let row = tree
        .nodes
        .iter()
        .find(|(_, n)| {
            n.label()
                .is_some_and(|l| l.contains("Muted · fixture-1, fixture.invalid"))
        })
        .unwrap();
    assert!(row.1.toggled().is_some());
    let copy = tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Copy output"))
        .unwrap();
    assert!(copy.1.is_disabled());
    assert!(screen.visible("● LIVE").is_none());
    let w = screen.app.watch.as_mut().unwrap();
    w.failed = true;
    w.snapshot = "Preview unavailable".into();
    let tree = screen
        .frame(vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Copy last output") && n.is_disabled()));
    let w = screen.app.watch.as_mut().unwrap();
    w.at = Some(Instant::now());
    w.failed = false;
    w.snapshot = "actual output".into();
    let tree = screen
        .frame(vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    assert!(tree
        .nodes
        .iter()
        .any(|(_, n)| n.label() == Some("Copy output") && !n.is_disabled()));
    assert!(screen.visible("● LIVE").is_some());
}

#[test]
fn compact_preview_keeps_the_prompt_visible_and_secondary_actions_available() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 480., 600.);
    let w = screen.app.watch.as_mut().unwrap();
    w.at = Some(Instant::now());
    w.snapshot = "Continue?\nYes\nAlways\nNo".into();
    let prompt = screen.visible("Continue?").unwrap();
    assert!(prompt.height() >= 52., "{prompt:?}");
    let button = screen.exact("Open session");
    assert!(button.top() > screen.exact("Session").bottom());
    assert!(button.y_range().contains(screen.exact("Pause").center().y));
    assert!(button.bottom() < prompt.top());
    assert!(screen.visible("Copy attach").is_none());
    press_label(&mut screen, "More");
    for label in ["Copy output", "External", "Copy attach"] {
        assert!(screen.visible(label).is_some(), "{label}");
    }
}

#[test]
fn settings_navigation_keeps_each_task_and_the_return_action_reachable() {
    let mut screen = split_tests::Screen::with(settings_app(), 700., 600.);
    for (tab, expected) in [
        ("Terminal", "Terminal text size"),
        ("Notifications", "Waiting for input"),
        ("Shortcuts", "Desktop and shortcuts"),
        ("Hosts", "Saved profiles"),
        ("General", "Check now"),
    ] {
        press_label(&mut screen, tab);
        assert!(screen.visible(expected).is_some(), "{tab}");
        assert!(screen.visible("Back to sessions").is_some());
    }
    press_label(&mut screen, "Back to sessions");
    assert!(!screen.app.settings);
}

#[test]
fn refresh_cancels_preview_actions_before_release() {
    for (width, action) in [
        (480., "Open session"),
        (980., "Open session"),
        (480., "Copy attach"),
    ] {
        let mut app = app(false);
        let waiting = |n| pane(n, "waiting:claude-auto");
        reply(&mut app, Ok(vec![waiting(1), waiting(2), waiting(3)]));
        app.scope = Scope::Attention;
        let mut screen = split_tests::Screen::with(app, width, 600.);
        let second = Key::of(0, &waiting(2));
        screen
            .app
            .tabs
            .insert(second, Tab::test_client(screen.ctx.clone()));
        if action == "Copy attach" {
            press_label(&mut screen, "More");
        }
        let pos = screen.exact(action).center();
        screen.frame(vec![egui::Event::PointerMoved(pos)]);
        screen.frame(vec![]);
        screen.button(pos, true);
        reply(
            &mut screen.app,
            Ok(vec![pane(1, ""), waiting(2), waiting(3)]),
        );
        screen.frame(vec![]);
        assert_eq!(screen.app.preview_key, Some(second));
        let out = screen.frame(vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }]);
        assert!(screen.app.workspace.focus.is_none(), "{width} {action}");
        assert!(!out
            .platform_output
            .commands
            .iter()
            .any(|c| matches!(c, egui::OutputCommand::CopyText(_))));
        if action == "Copy attach" {
            assert!(screen.visible("Copy attach").is_none());
        }
        press_label(&mut screen, "Open session");
        assert_eq!(screen.app.workspace.focus, Some(second));
    }
}

#[test]
fn adding_a_saved_destination_preserves_its_profile_and_restored_tab() {
    let old = Host {
        tmux_path: Some("/custom/tmux".into()),
        ..host()
    };
    let mut prefs = Preferences::default();
    prefs.remember(&old);
    prefs.set_display_name(&old, "Build");
    prefs.set_group(&old, "Lab".into());
    prefs.tabs.push(SavedKey {
        host: old.clone(),
        pid: 42,
        started: 53,
        session: 1,
    });
    let mut app = App::empty(prefs, vec![], String::new());
    app.form.alias = old.alias.clone();
    let mut screen = split_tests::Screen::with(app, 700., 600.);
    press_label(&mut screen, "fixture.invalid");
    screen.frame(vec![keypress(egui::Key::Enter)]);
    assert!(screen.app.servers.is_empty());
    assert!(screen.app.dialog.is_some());
    screen.frame(vec![keypress(egui::Key::Escape)]);
    assert!(screen.app.dialog.is_none());
    press_label(&mut screen, "Save and connect");
    press_label(&mut screen, "Connect saved profile");
    let saved = screen.app.snapshot();
    assert!(screen.app.servers[0].host == old);
    assert!(saved.saved == [old.clone()]);
    assert_eq!(saved.display_name(&old), Some("Build"));
    assert_eq!(saved.group(&old), "Lab");
    assert_eq!(saved.tabs.len(), 1);
    assert!(saved.tabs[0].host == old);
}

#[test]
fn long_destinations_keep_ports_and_sockets_in_compact_rows_and_split_headers() {
    for socket in [false, true] {
        let mut app = App::empty(Preferences::default(), vec![], String::new());
        for (id, port) in [2201, 2202].into_iter().enumerate() {
            let mut host = Host {
                alias: "deployer@production-long-common-service.internal.example".into(),
                ..host()
            };
            if socket {
                host.socket = Some(format!("lab{port}"));
            } else {
                host.port = std::num::NonZeroU16::new(port);
            }
            assert!(app.add(host, true));
            app.servers[id].receive(vec![pane(1, "waiting:claude-auto")], true);
        }
        app.scope = Scope::All;
        let mut screen = split_tests::Screen::with(app, 480., 600.);
        let compact = screen.texts();
        for id in 0..2 {
            let key = Key::of(id, &pane(1, ""));
            let mut tab = Tab::test_client(screen.ctx.clone());
            tab.name = "deploy".into();
            screen.app.tabs.insert(key, tab);
            if id == 0 {
                screen.app.workspace.open(key);
            } else {
                screen.app.workspace.split(key);
            }
        }
        screen.size = egui::vec2(980., 700.);
        screen.frame(vec![]);
        let split = screen.texts();
        for port in [2201, 2202] {
            let tag = if socket {
                format!("lab{port}")
            } else {
                format!(":{port}")
            };
            assert!(
                compact
                    .iter()
                    .any(|(t, r)| r.top() > 210. && r.bottom() < 340. && t.contains(&tag)),
                "{tag}"
            );
            assert!(
                split
                    .iter()
                    .any(|(t, r)| r.top() > 40. && r.bottom() < 75. && t.contains(&tag)),
                "{tag}"
            );
        }
    }
}

#[test]
fn replacing_the_saved_executable_requires_confirmation() {
    let mut prefs = Preferences::default();
    prefs.remember(&host());
    prefs.set_display_name(&host(), "Build");
    let mut app = App::empty(prefs, vec![], String::new());
    app.form.alias = host().alias;
    let mut screen = split_tests::Screen::with(app, 980., 900.);
    press_label(&mut screen, "Save only");
    press_label(&mut screen, "Edit saved profile");
    assert_eq!(screen.app.form.display_name, "Build");
    screen.app.form.path = "/custom/tmux".into();
    press_label(&mut screen, "Save changes");
    assert!(screen.app.prefs.saved[0].tmux_path.is_none());
    press_label(&mut screen, "Cancel");
    assert_eq!(screen.app.form.path, "/custom/tmux");
    press_label(&mut screen, "Save changes");
    press_label(&mut screen, "Replace profile");
    assert_eq!(
        screen.app.prefs.saved[0].tmux_path.as_deref(),
        Some("/custom/tmux")
    );
    assert!(screen.app.servers.is_empty());
}

#[test]
fn a_new_alert_in_the_same_session_invalidates_the_open_preview_menu() {
    let mut app = app(false);
    let first = pane(1, "waiting:claude-auto");
    let mut second = pane(1, "");
    second.pane = 2;
    reply(&mut app, Ok(vec![first.clone(), second.clone()]));
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 480., 700.);
    press_label(&mut screen, "More");
    assert!(screen.visible("Copy attach").is_some());
    second.event = "error:codex-auto".into();
    reply(&mut screen.app, Ok(vec![first, second]));
    screen.frame(vec![]);
    assert_eq!(screen.app.watch.as_ref().unwrap().pane.pane, 2);
    assert!(screen.visible("Copy attach").is_none());
    press_label(&mut screen, "More");
    assert!(screen.visible("Copy attach").is_some());
}

#[test]
fn refresh_cancels_session_chooser_and_tab_clicks() {
    for chooser in [true, false] {
        let mut app = app(false);
        reply(&mut app, Ok((1..=4).map(|n| pane(n, "")).collect()));
        app.scope = Scope::All;
        let mut screen = split_tests::Screen::with(app, 980., 700.);
        for n in 1..=4 {
            let key = Key::of(0, &pane(n, ""));
            let mut tab = Tab::test_client(screen.ctx.clone());
            tab.name = format!("fixture-{n}");
            screen.app.tabs.insert(key, tab);
            if !chooser {
                screen.app.workspace.open(key);
            }
        }
        let before = screen.app.workspace.focus;
        let label = if chooser {
            press_label(&mut screen, "Open session…");
            "fixture.invalid / fixture-2"
        } else {
            "fixture-2"
        };
        let pos = screen.exact(label).center();
        screen.frame(vec![egui::Event::PointerMoved(pos)]);
        screen.frame(vec![]);
        screen.button(pos, true);
        reply(
            &mut screen.app,
            Ok(vec![pane(1, ""), pane(3, ""), pane(4, "")]),
        );
        screen.frame(vec![]);
        screen.button(pos, false);
        assert_eq!(screen.app.workspace.focus, before, "{label}");
        if chooser && screen.visible("fixture.invalid / fixture-3").is_none() {
            press_label(&mut screen, "Open session…");
        }
        press_label(&mut screen, &label.replace('2', "3"));
        assert_eq!(screen.app.workspace.focus, Some(Key::of(0, &pane(3, ""))));
    }
}

#[test]
fn resume_waits_for_a_new_capture_before_showing_live() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    let w = screen.app.watch.as_mut().unwrap();
    w.at = Some(Instant::now() - Duration::from_secs(300));
    w.snapshot = "retained output".into();
    press_label(&mut screen, "Pause");
    screen.app.update_preview_worker(&screen.ctx, false);
    press_label(&mut screen, "Resume");
    assert!(screen.visible("● LIVE").is_none());
    assert!(screen.visible("Reconnecting…").is_some());
    assert!(screen.visible("retained output").is_some());
    let (tx, latest) = tokio::sync::watch::channel(None);
    let job = screen
        .app
        .runtime
        .spawn(std::future::pending::<()>())
        .abort_handle();
    screen.app.watch.as_mut().unwrap().worker = Some(PreviewWorker { latest, job });
    publish_preview(
        &tx,
        Capture {
            at: Instant::now(),
            text: Ok("retained output".into()),
        },
    );
    screen.app.capture();
    assert!(screen.visible("● LIVE").is_some());
}

#[test]
fn split_headers_identify_sessions_on_one_long_host() {
    let mut app = App::empty(Preferences::default(), vec![], String::new());
    assert!(app.add(
        Host {
            alias: "deployer@production-long-common-service.internal.example".into(),
            ..host()
        },
        true
    ));
    reply(&mut app, Ok(vec![pane(1, ""), pane(2, "")]));
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    for id in [1, 2] {
        let key = Key::of(0, &pane(id, ""));
        let mut tab = Tab::test_client(screen.ctx.clone());
        tab.name = format!("fixture-{id}");
        screen.app.tabs.insert(key, tab);
        if id == 1 {
            screen.app.workspace.open(key);
        } else {
            screen.app.workspace.split(key);
        }
    }
    let headers = screen.texts();
    for id in [1, 2] {
        assert!(headers.iter().any(|(t, r)| r.top() > 40.
            && r.bottom() < 75.
            && t.contains(&format!("fixture-{id}"))));
    }
}

#[test]
fn dashboard_pin_button_tracks_window_state() {
    let mut screen = split_tests::Screen::with(app(false), 980., 700.);
    press_label(&mut screen, "Pin window");
    assert!(screen.app.prefs.pinned);
    press_label(&mut screen, "Unpin window");
    assert!(!screen.app.prefs.pinned);
}

#[test]
fn compact_preview_leads_with_the_session_on_long_hosts() {
    let mut app = app(false);
    app.servers[0].host.alias = "deployer@production-long-common-service.internal.example".into();
    reply(&mut app, Ok(sample()));
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 480., 600.);
    assert!(screen.visible("fixture-1 / ").is_some());
}

#[test]
fn mini_terminal_keeps_session_and_socket_visible_on_long_hosts() {
    let mut app = app(false);
    app.servers[0].host.alias = "deployer@production-long-common-service.internal.example".into();
    app.servers[0].host.socket = Some("build".into());
    reply(&mut app, Ok(vec![pane(1, ""), pane(2, "")]));
    let mut screen = split_tests::Screen::with(app, 640., 396.);
    screen.app.resize(&screen.ctx);
    for n in 1..=2 {
        let pane = pane(n, "");
        let key = Key::of(0, &pane);
        let mut tab = Tab::test_client(screen.ctx.clone());
        tab.name = pane.title.clone();
        screen.app.tabs.insert(key, tab);
        screen.app.open_compact(key, &pane, &screen.ctx);
        let shown = screen.texts();
        assert!(
            shown
                .iter()
                .any(|(s, r)| r.top() < 34. && s.contains(&pane.title) && s.contains("build")),
            "{shown:?}"
        );
    }
}

#[test]
fn accessibility_names_search_and_disambiguates_duplicate_session_controls() {
    let mut app = app(false);
    assert!(app.add(
        Host {
            alias: "second.invalid".into(),
            ..host()
        },
        false
    ));
    for server in &mut app.servers {
        server.receive(vec![pane(1, "")], true);
    }
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    screen.ctx.enable_accesskit();
    let tree = screen
        .frame(vec![])
        .platform_output
        .accesskit_update
        .unwrap();
    let labels: Vec<_> = tree.nodes.iter().filter_map(|(_, n)| n.label()).collect();
    assert!(labels.contains(&"Search sessions and commands"));
    for host in ["fixture.invalid", "second.invalid"] {
        for action in ["Pin", "Actions for"] {
            let label = format!("{action} fixture-1 on {host}");
            assert!(labels.contains(&label.as_str()), "{label}: {labels:?}");
        }
    }
}

#[test]
fn double_click_requires_the_same_session_across_refreshes() {
    for reorder in [false, true] {
        let mut app = app(false);
        reply(&mut app, Ok(vec![pane(1, ""), pane(2, ""), pane(3, "")]));
        app.scope = Scope::All;
        let mut screen = split_tests::Screen::with(app, 980., 700.);
        for n in 1..=3 {
            screen.app.tabs.insert(
                Key::of(0, &pane(n, "")),
                Tab::test_client(screen.ctx.clone()),
            );
        }
        let pos = screen.exact("fixture-2").center();
        screen.frame(vec![egui::Event::PointerMoved(pos)]);
        screen.frame(vec![]);
        screen.click(pos);
        let second = Key::of(0, &pane(2, ""));
        assert_eq!(screen.app.preview_key, Some(second));
        let alert = if reorder { "waiting:codex-auto" } else { "" };
        reply(
            &mut screen.app,
            Ok(vec![pane(1, ""), pane(2, ""), pane(3, alert)]),
        );
        screen.frame(vec![]);
        screen.click(pos);
        if reorder {
            assert_eq!(screen.app.preview_key, Some(Key::of(0, &pane(1, ""))));
            assert!(screen.app.workspace.focus.is_none());
        } else {
            assert_eq!(screen.app.workspace.focus, Some(second));
        }
    }
}

#[test]
fn long_hosts_do_not_hide_preview_sessions_or_split_protection() {
    let mut app = App::empty(Preferences::default(), vec![], String::new());
    for (i, alias) in [
        "deployer@production-long-common-service.internal.example",
        "engineer@development-long-common-service.internal.example",
    ]
    .iter()
    .enumerate()
    {
        assert!(app.add(
            Host {
                alias: (*alias).into(),
                ..host()
            },
            false
        ));
        app.servers[i].receive(vec![pane(1, ""), pane(2, "")], true);
    }
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 980., 700.);
    for n in 1..=2 {
        screen.app.preview_key = Some(Key::of(0, &pane(n, "")));
        assert!(screen
            .texts()
            .iter()
            .any(|(t, _)| t.contains("deployer") && t.contains(&format!("fixture-{n}"))));
    }
    for i in 0..2 {
        let p = pane(i as u64 + 1, "");
        let key = Key::of(i, &p);
        let mut tab = Tab::test_client(screen.ctx.clone());
        tab.name = p.title;
        screen.app.tabs.insert(key, tab);
        screen.app.workspace.protected.insert(key);
        if i == 0 {
            screen.app.workspace.open(key);
        } else {
            screen.app.workspace.split(key);
        }
    }
    let shown = screen.texts();
    for n in 1..=2 {
        assert!(
            shown.iter().any(|(t, r)| r.top() > 40.
                && r.bottom() < 75.
                && t.contains("🔒")
                && t.contains(&format!("fixture-{n}"))),
            "{shown:?}"
        );
    }
}

#[test]
fn long_duplicate_names_keep_destinations_in_mini_and_compact_preview() {
    let mut app = App::empty(Preferences::default(), vec![], String::new());
    let mut p = pane(1, "");
    p.title = "production-reconciliation-service-weekly-job-worker-35".into();
    let sockets = ["build", "stage"];
    for (i, socket) in sockets.iter().enumerate() {
        assert!(app.add(
            Host {
                socket: Some((*socket).into()),
                ..host()
            },
            false
        ));
        app.servers[i].receive(vec![p.clone()], true);
    }
    app.scope = Scope::All;
    let mut screen = split_tests::Screen::with(app, 480., 600.);
    for (i, socket) in sockets.iter().enumerate() {
        screen.app.preview_key = Some(Key::of(i, &p));
        assert!(screen
            .texts()
            .iter()
            .any(|(t, r)| r.top() > 340. && t.contains("prod") && t.contains(socket)));
    }
    screen.size = egui::vec2(640., 396.);
    screen.app.resize(&screen.ctx);
    for (i, socket) in sockets.iter().enumerate() {
        let key = Key::of(i, &p);
        let mut tab = Tab::test_client(screen.ctx.clone());
        tab.name = p.title.clone();
        screen.app.tabs.insert(key, tab);
        screen.app.open_compact(key, &p, &screen.ctx);
        assert!(screen
            .texts()
            .iter()
            .any(|(t, r)| r.top() < 34. && t.contains("prod") && t.contains(socket)));
    }
}

#[test]
fn editing_default_socket_spelling_preserves_restored_tabs() {
    for socket in [None, Some("default".to_owned())] {
        let old = Host { socket, ..host() };
        let mut prefs = Preferences::default();
        prefs.remember(&old);
        prefs.tabs.push(SavedKey {
            host: old.clone(),
            pid: 42,
            started: 53,
            session: 1,
        });
        let mut app = App::empty(prefs, vec![], String::new());
        app.form.alias = old.alias.clone();
        let mut screen = split_tests::Screen::with(app, 980., 900.);
        press_label(&mut screen, "Save only");
        press_label(&mut screen, "Edit saved profile");
        screen.app.form.socket = if old.socket.is_some() {
            String::new()
        } else {
            "default".into()
        };
        screen.app.form.display_name = "Build".into();
        press_label(&mut screen, "Save changes");
        assert!(screen.app.dialog.is_none());
        let saved = screen.app.snapshot();
        assert_eq!(saved.display_name(&old), Some("Build"));
        assert!(saved.saved == [old.clone()]);
        assert_eq!(saved.tabs.len(), 1);
        assert!(saved.tabs[0].host == old);
    }
}
