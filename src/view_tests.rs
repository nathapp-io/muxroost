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
