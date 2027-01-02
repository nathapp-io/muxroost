use super::*;
use notice::Kind;
use sessions::Key;

pub(crate) fn host() -> Host {
    Host {
        alias: "fixture.invalid".into(),
        port: None,
        socket: None,
        tmux_path: None,
    }
}

pub(crate) fn pane(session: u64, event: &str) -> Pane {
    Pane {
        server: 42,
        started: 53,
        session,
        window: session,
        pane: session,
        attached: false,
        activity: 0,
        title: format!("fixture-{session}"),
        command: "sh".into(),
        work: Default::default(),
        event: event.into(),
    }
}

pub(crate) fn reply(app: &mut App, rows: Result<Vec<Pane>, &str>) {
    app.tx
        .send(Reply {
            id: 0,
            generation: app.servers[0].generation,
            rows: rows.map_err(Into::into),
            message: None,
            created: None,
        })
        .unwrap();
    app.sync(&egui::Context::default());
}

pub(crate) fn app(save: bool) -> App {
    let mut app = App::empty(Preferences::default(), vec![], String::new());
    app.add(host(), save);
    app
}

pub(crate) fn sample() -> Vec<Pane> {
    vec![
        pane(1, "waiting:claude-auto"),
        Pane {
            work: remote::Work {
                shells: 2,
                ..Default::default()
            },
            ..pane(2, "working:codex-auto")
        },
        pane(3, ""),
        pane(4, ""),
    ]
}

fn counts(app: &App) -> (usize, usize) {
    let view = sessions::inventory(0, &app.servers[0]);
    (view.rows.len(), view.attention)
}

#[test]
fn failed_poll_keeps_the_last_inventory_and_blocks_actions() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    assert_eq!(counts(&app), (4, 1));
    let target = pane(1, "waiting:claude-auto");
    let key = Key::of(0, &target);
    assert!(app.kill_target(Some(key)).is_some());

    reply(&mut app, Err("SSH timed out"));
    assert!(app.servers[0].stale());
    assert_eq!(counts(&app), (4, 1));
    assert!(app.servers[0].timers.is_empty());
    assert!(app.kill_target(Some(key)).is_none());
    assert!(!app.can_preview(0, &target));
    assert!(!app.servers[0].can_rename(&target, "other"));
    let ctx = egui::Context::default();
    assert!(app.ensure_terminal(0, &target, &ctx).is_none());
    assert!(app.tabs.is_empty());
    for task in [
        Task::Create(None),
        Task::NewSession("new".into()),
        Task::Create(Some(target.clone())),
        Task::Rename(target.clone(), "other".into()),
    ] {
        app.start(0, task, &ctx);
        assert!(app.servers[0].pending.is_none());
    }

    reply(&mut app, Ok(sample()));
    assert!(!app.servers[0].stale());
    assert_eq!(counts(&app), (4, 1));
    // Only transitions seen while connected belong in history.
    assert!(app.notifications.is_empty());
    assert_eq!(sessions::activity(&app.servers[0], key), "watching");
}

#[test]
fn recovery_does_not_report_changes_from_the_outage() {
    let mut app = app(false);
    reply(&mut app, Ok(vec![pane(1, "working:codex-auto")]));
    reply(&mut app, Err("SSH connection failed"));
    let mut changed = pane(1, "waiting:codex-auto");
    changed.activity = 99;
    reply(&mut app, Ok(vec![changed.clone()]));
    assert!(app.notifications.is_empty());
    assert_eq!(counts(&app), (1, 1));
    // The timer restarts because the gap was not observed.
    let since = app.servers[0].timers[&Key::of(0, &changed)].1;
    assert!(since.elapsed() < Duration::from_secs(5));
}

#[test]
fn empty_or_disconnected_hosts_do_not_keep_stale_rows() {
    for disconnect in [false, true] {
        let mut app = app(false);
        reply(&mut app, Ok(sample()));
        reply(&mut app, Err("SSH timed out"));
        if disconnect {
            app.disconnect(0);
        } else {
            reply(&mut app, Err("No server"));
        }
        assert_eq!(counts(&app), (0, 0));
        assert!(!app.servers[0].stale());
    }
}

#[test]
fn preview_freezes_while_stale_and_resumes_after_recovery() {
    let mut app = app(false);
    let target = pane(1, "waiting:claude-auto");
    reply(&mut app, Ok(vec![target.clone()]));
    app.watch(0, target.clone());
    let watch = app.watch.as_mut().unwrap();
    watch.snapshot = "last output".into();
    watch.at = Some(Instant::now());
    // The capture can fail before the inventory poll notices the outage.
    watch.failed = true;
    reply(&mut app, Err("SSH timed out"));
    app.scope = Scope::All;
    let ctx = egui::Context::default();
    app.update_preview_worker(&ctx, false);
    let watch = app.watch.as_ref().unwrap();
    assert_eq!(watch.snapshot, "last output");
    assert!(watch.worker.is_none() && !watch.paused);

    reply(&mut app, Ok(vec![target]));
    let watch = app.watch.as_ref().unwrap();
    assert!(watch.failed && !watch.paused);
    assert!(painted(&mut app).contains("NOT UPDATING"));
    app.update_preview_worker(&ctx, false);
    assert!(app.watch.as_ref().unwrap().worker.is_some());
}

#[test]
fn restart_prunes_closed_sessions_only_for_the_refreshed_host() {
    let mut app = app(true);
    let other = Host {
        alias: "other.invalid".into(),
        ..host()
    };
    assert!(app.add(other.clone(), true));
    let closed = Key::of(0, &pane(1, ""));
    let kept = Key::of(0, &pane(2, ""));
    let offline = Key { host: 1, ..closed };
    for key in [closed, kept, offline] {
        app.workspace.open(key);
    }
    let text = toml::to_string(&app.snapshot()).unwrap();
    let mut next = App::empty(toml::from_str(&text).unwrap(), vec![], String::new());
    next.startup(vec![host()]);
    assert_eq!(next.snapshot().tabs.len(), 3);
    reply(&mut next, Ok(vec![pane(2, "")]));
    assert!(next.snapshot().tabs == [app.reference(kept), app.reference(offline)]);

    assert!(next.add(other, false));
    next.servers[1].paused = true;
    next.workspace.open(offline);
    next.tabs
        .insert(offline, Tab::test_client(egui::Context::default()));
    reply(&mut next, Err("No server"));
    assert!(next.snapshot().tabs == [app.reference(offline)]);
    assert_eq!(next.workspace.focus, Some(offline));
    assert!(next.tabs.contains_key(&offline));
}

#[test]
fn saved_hosts_restore_pins_and_mutes_after_restart() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    app.servers[0].favorites.insert(2);
    app.servers[0].muted.insert(1);
    let text = toml::to_string(&app.snapshot()).unwrap();
    assert!(!text.contains("fixture-1"));
    for restarted_server in [false, true] {
        let mut next = App::empty(toml::from_str(&text).unwrap(), vec![], String::new());
        next.startup(vec![]);
        next.add(host(), false);
        // Saving before the first good poll must not lose the records.
        assert_eq!(next.snapshot().pins.len(), 1);
        let mut rows = sample();
        if restarted_server {
            rows.iter_mut().for_each(|p| p.started += 1);
        }
        reply(&mut next, Ok(rows));
        assert_eq!(next.servers[0].favorites.contains(&2), !restarted_server);
        assert_eq!(next.servers[0].muted.contains(&1), !restarted_server);
        assert_eq!(next.snapshot().mutes.len(), usize::from(!restarted_server));
    }
}

#[test]
fn pins_survive_disconnect_only_for_saved_hosts_and_forget_removes_them() {
    for saved in [true, false] {
        let mut app = app(saved);
        reply(&mut app, Ok(sample()));
        app.servers[0].favorites.insert(2);
        app.disconnect(0);
        assert_eq!(app.snapshot().pins.len(), usize::from(saved));
        reply(&mut app, Ok(sample()));
        assert_eq!(app.servers[0].favorites.contains(&2), saved);
        app.forget(&host());
        assert!(app.snapshot().pins.is_empty());
    }
}

#[test]
fn unpinning_is_not_undone_by_the_next_poll_or_restart() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    app.servers[0].favorites.insert(2);
    app.prefs = app.snapshot();
    reply(&mut app, Ok(sample()));
    app.servers[0].favorites.clear();
    reply(&mut app, Ok(sample()));
    assert!(app.servers[0].favorites.is_empty());
    assert!(app.snapshot().pins.is_empty());
}

#[test]
fn settings_saved_by_older_versions_still_load() {
    let prefs: Preferences = toml::from_str("quiet = false").unwrap();
    assert!(prefs.pins.is_empty() && prefs.mutes.is_empty() && !prefs.quiet);
}

pub(crate) fn painted(app: &mut App) -> String {
    let ctx = egui::Context::default();
    let mut text = String::new();
    for _ in 0..3 {
        text.clear();
        let out = ctx.run(Default::default(), |ctx| app.render(ctx));
        for shape in out.shapes {
            collect(&shape.shape, &mut text);
        }
    }
    text
}

fn collect(shape: &egui::Shape, out: &mut String) {
    match shape {
        egui::Shape::Text(t) => {
            out.push_str(t.galley.text());
            out.push('\n');
        }
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

#[test]
fn notices_are_visible_in_every_view() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.notice.error("Cannot start terminal.");
    assert_eq!(app.notice.kind(), Some(Kind::Error));
    assert!(painted(&mut app).contains("Cannot start terminal."));
    let key = Key::of(0, &pane(1, ""));
    app.tabs
        .insert(key, Tab::test_client(egui::Context::default()));
    app.workspace.open(key);
    assert!(painted(&mut app).contains("Cannot start terminal."));
    app.workspace.dashboard();
    app.resize(&egui::Context::default());
    assert!(painted(&mut app).contains("Cannot start terminal."));
    app.mini.as_mut().unwrap().terminal = Some(key);
    assert!(painted(&mut app).contains("Cannot start terminal."));
}

#[test]
fn stale_rows_are_labelled_in_both_lists() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    assert!(!painted(&mut app).contains("stale"));
    reply(&mut app, Err("SSH timed out"));
    assert!(painted(&mut app).contains("stale · just now"));
    app.resize(&egui::Context::default());
    let mini = painted(&mut app);
    assert!(mini.contains("stale · just now"));
    assert!(mini.contains("1 alert · 0 active\n"));
    // Row details keep the last known count. The header total does not.
    assert_eq!(mini.matches("2 shells").count(), 1);
}

#[test]
fn reconnect_is_offered_only_for_the_original_live_session() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(1, ""));
    let mut tab = Tab::test_client(egui::Context::default());
    assert!(tab.live());
    app.tabs.insert(key, tab);
    app.workspace.open(key);
    assert!(app.resume_label(key).is_none());
    app.tabs.get_mut(&key).unwrap().disconnect_for_test();
    assert!(app.resume_label(key).unwrap().1);
    assert!(painted(&mut app).contains("Reconnect"));
    reply(&mut app, Err("SSH timed out"));
    assert!(!app.resume_label(key).unwrap().1);
    // Another session with the same number after a tmux restart is not it.
    let mut other = pane(1, "");
    other.started += 1;
    reply(&mut app, Ok(vec![other]));
    assert!(app.resume_label(key).is_none());
    app.reattach(key, &egui::Context::default());
    assert!(!app.tabs.contains_key(&key));
    assert!(app.workspace.order.is_empty());
}

#[test]
fn refresh_removes_ended_tabs_and_saved_placeholders_only_on_confirmation() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    let [closed, kept, placeholder] = [1, 2, 3].map(|id| Key::of(0, &pane(id, "")));
    for key in [closed, kept, placeholder] {
        app.prefs.tabs.push(app.reference(key));
    }
    for key in [closed, kept] {
        app.tabs
            .insert(key, Tab::test_client(egui::Context::default()));
    }
    app.workspace.open(closed);
    app.workspace.split(kept);
    reply(&mut app, Err("SSH timed out"));
    assert_eq!(app.snapshot().tabs.len(), 3);
    assert_eq!(app.tabs.len(), 2);

    reply(&mut app, Ok(vec![pane(2, "")]));
    assert_eq!(app.workspace.order, [kept]);
    assert_eq!(app.workspace.primary, Some(kept));
    assert_eq!(app.workspace.secondary, None);
    assert_eq!(app.workspace.focus, Some(kept));
    assert!(!app.tabs.contains_key(&closed));
    assert!(app.snapshot().tabs == [app.reference(kept)]);

    reply(&mut app, Err("No server"));
    assert!(app.tabs.is_empty());
    assert!(app.snapshot().tabs.is_empty());
    assert!(app.workspace.focus.is_none());
}

pub(crate) fn position(ctx: &egui::Context, app: &mut App, label: &str) -> egui::Pos2 {
    fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() / 2.),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, label)),
            _ => None,
        }
    }
    let out = ctx.run(Default::default(), |ctx| app.render(ctx));
    out.shapes
        .iter()
        .find_map(|s| find(&s.shape, label))
        .unwrap()
}

#[test]
fn reconnect_never_sends_earlier_or_same_frame_input() {
    use egui::Event;
    use std::os::unix::fs::PermissionsExt;
    // Stands in for tmux and records every byte the new client receives.
    let dir = std::env::temp_dir().join(format!("muxroost-reconnect-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (script, log) = (dir.join("tmux"), dir.join("input"));
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nstty raw -echo\nexec cat >> '{}'\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();

    let mut app = App::empty(Preferences::default(), vec![], String::new());
    let mut local = host();
    local.alias = ":local".into();
    local.tmux_path = Some(script.to_str().unwrap().into());
    app.add(local, false);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(1, ""));
    let ctx = egui::Context::default();
    app.tabs.insert(key, Tab::test_client(ctx.clone()));
    app.workspace.open(key);
    app.tabs.get_mut(&key).unwrap().disconnect_for_test();

    let pos = position(&ctx, &mut app, "Reconnect");
    let frame = |app: &mut App, events: Vec<Event>| {
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| app.render(ctx));
    };
    let click = |pressed| Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    frame(&mut app, vec![Event::Text("old".into())]);
    frame(&mut app, vec![Event::PointerMoved(pos), click(true)]);
    frame(&mut app, vec![click(false), Event::Text("same".into())]);
    assert_eq!(app.tabs[&key].name, "fixture-1");
    assert_eq!(app.workspace.order, [key]);
    assert_eq!(app.workspace.focus, Some(key));

    let deadline = Instant::now() + Duration::from_secs(5);
    let mut received = String::new();
    while !received.contains("fresh") && Instant::now() < deadline {
        // Sent only once the replacement is running and focused.
        if log.exists() {
            frame(&mut app, vec![Event::Text("fresh".into())]);
        }
        std::thread::sleep(Duration::from_millis(20));
        received = std::fs::read_to_string(&log).unwrap_or_default();
    }
    drop(app);
    std::fs::remove_dir_all(&dir).unwrap();
    assert!(received.contains("fresh"), "{received:?}");
    assert!(!received.contains("old") && !received.contains("same"));
}

#[test]
fn temporary_tmux_path_keeps_the_saved_profile_marks() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    app.servers[0].favorites.insert(2);
    app.servers[0].muted.insert(1);
    let mut other = host();
    other.tmux_path = Some("/opt/other/tmux".into());
    assert!(app.add(other, false));
    let mut rows = sample();
    rows.iter_mut().for_each(|p| p.started += 1);
    reply(&mut app, Ok(rows));
    assert!(app.servers[0].favorites.is_empty());
    assert!(app.add(host(), false));
    reply(&mut app, Ok(sample()));
    assert!(app.servers[0].favorites.contains(&2));
    assert!(app.servers[0].muted.contains(&1));
    // The restored mute applies to this first sample.
    assert_eq!(counts(&app), (4, 0));
}

#[test]
fn saving_an_offline_host_keeps_its_marks() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    app.servers[0].muted.insert(1);
    reply(&mut app, Err("SSH timed out"));
    assert!(app.add(host(), true));
    reply(&mut app, Ok(sample()));
    assert!(app.servers[0].muted.contains(&1));
}

#[test]
fn a_failed_first_capture_is_retried_after_a_good_poll() {
    let mut app = app(false);
    let target = pane(1, "");
    reply(&mut app, Ok(vec![target.clone()]));
    app.watch(0, target.clone());
    let (tx, latest) = tokio::sync::watch::channel(None);
    app.watch.as_mut().unwrap().worker = Some(PreviewWorker {
        latest,
        job: app
            .runtime
            .spawn(std::future::pending::<()>())
            .abort_handle(),
    });
    publish_preview(
        &tx,
        Capture {
            at: Instant::now(),
            text: Err("offline".into()),
        },
    );
    app.capture();
    let watch = app.watch.as_ref().unwrap();
    assert!(watch.snapshot.starts_with("Preview unavailable"));
    assert!(watch.failed && !watch.paused && watch.worker.is_some());
    reply(&mut app, Ok(vec![target]));
    let watch = app.watch.as_ref().unwrap();
    assert!(watch.failed && watch.worker.is_none());
    let (tx, latest) = tokio::sync::watch::channel(None);
    app.watch.as_mut().unwrap().worker = Some(PreviewWorker {
        latest,
        job: app
            .runtime
            .spawn(std::future::pending::<()>())
            .abort_handle(),
    });
    // A second inventory must not cancel an in-flight retry.
    reply(&mut app, Ok(vec![pane(1, "")]));
    assert!(app.watch.as_ref().unwrap().worker.is_some());
    publish_preview(
        &tx,
        Capture {
            at: Instant::now(),
            text: Ok("fresh".into()),
        },
    );
    app.capture();
    let watch = app.watch.as_ref().unwrap();
    assert!(!watch.failed);
    assert_eq!(watch.snapshot, "fresh");
}

#[test]
fn a_new_notice_does_not_swallow_typing() {
    let mut app = app(false);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(1, ""));
    let ctx = egui::Context::default();
    let mut tab = Tab::test_client(ctx.clone());
    let typed = tab.intercept_input();
    app.tabs.insert(key, tab);
    app.workspace.open(key);
    for _ in 0..4 {
        let _ = ctx.run(Default::default(), |ctx| app.render(ctx));
    }
    app.notice.warn("Something changed elsewhere.");
    let input = egui::RawInput {
        events: vec![egui::Event::Text("x".into())],
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| app.render(ctx));
    assert_eq!(typed.try_recv().unwrap(), b"x");
}

#[test]
fn typing_never_reaches_the_shell_while_a_menu_is_open() {
    use egui::Event;
    for label in ["•••", "Open…", "Split"] {
        let mut app = app(false);
        reply(&mut app, Ok(sample()));
        let ctx = egui::Context::default();
        let key = Key::of(0, &pane(1, ""));
        let mut tab = Tab::test_client(ctx.clone());
        let sent = tab.intercept_input();
        app.tabs.insert(key, tab);
        app.workspace.open(key);
        let frame = |app: &mut App, events: Vec<Event>| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| app.render(ctx));
        };
        for _ in 0..4 {
            frame(&mut app, vec![]);
        }
        let pos = position(&ctx, &mut app, label);
        for pressed in [true, false] {
            let button = egui::PointerButton::Primary;
            let modifiers = Default::default();
            frame(
                &mut app,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button,
                        pressed,
                        modifiers,
                    },
                ],
            );
        }
        for _ in 0..3 {
            frame(&mut app, vec![]);
        }
        frame(
            &mut app,
            vec![Event::Text("x".into()), Event::Paste("y".into())],
        );
        assert!(sent.try_recv().is_err(), "{label}");
        // Close the menu. Typing works again and Escape was not sent.
        frame(
            &mut app,
            vec![Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        for _ in 0..4 {
            frame(&mut app, vec![]);
        }
        frame(&mut app, vec![Event::Text("z".into())]);
        assert_eq!(sent.try_recv().unwrap(), b"z", "{label}");
        assert!(sent.try_recv().is_err(), "{label}");
    }
}

#[test]
fn verbose_ssh_missing_executable_preserves_tabs() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    let key = Key::of(0, &pane(1, ""));
    app.workspace.open(key);
    app.prefs.tabs.push(app.reference(key));
    let status = connect::failure(
        "debug1: Connecting to fixture port 22.\nbash: /opt/bin/tmux: No such file or directory",
        Some(127),
    );
    reply(&mut app, Err(status));
    assert_eq!(app.workspace.order, [key]);
    assert!(app.prefs.tabs == [app.reference(key)]);
    assert_eq!(status, "Remote tmux not found");
    assert_ne!(
        connect::failure("Connecting to fixture\nNo such file", Some(1)),
        "No server"
    );
}

#[test]
fn temporary_path_preserves_marks_across_identity_changes() {
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    app.servers[0].muted.insert(1);
    app.servers[0].favorites.insert(2);
    assert!(app.add(
        Host {
            tmux_path: Some("/opt/bin/tmux".into()),
            ..host()
        },
        false
    ));
    reply(&mut app, Ok(sample()));
    assert!(app.servers[0].muted.contains(&1));
    let mut other = sample();
    for p in &mut other {
        p.started += 1;
    }
    reply(&mut app, Ok(other));
    assert!(app.servers[0].muted.is_empty() && app.servers[0].favorites.is_empty());
    let mut restored = App::empty(app.snapshot(), vec![], String::new());
    restored.startup(vec![]);
    restored.add(host(), false);
    reply(&mut restored, Ok(sample()));
    assert!(restored.servers[0].muted.contains(&1));
    assert!(restored.servers[0].favorites.contains(&2));
}

#[test]
fn releasing_close_after_prune_keeps_the_next_tab() {
    use egui::{Event, Pos2};
    let ctx = egui::Context::default();
    let mut app = app(true);
    reply(&mut app, Ok(sample()));
    let [a, b] = [1, 2].map(|n| Key::of(0, &pane(n, "")));
    for key in [a, b] {
        let mut tab = Tab::test_client(ctx.clone());
        tab.name = format!("fixture-{}", key.session);
        app.tabs.insert(key, tab);
        app.workspace.open(key);
    }
    app.workspace.open(a);
    let frame = |app: &mut App, events| {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1100., 720.),
            )),
            events,
            ..Default::default()
        };
        app.navigation_input(&ctx, &mut raw);
        ctx.run(raw, |ctx| app.render(ctx))
    };
    let close = |app: &mut App| {
        frame(app, vec![])
            .shapes
            .into_iter()
            .find_map(|s| match s.shape {
                egui::Shape::LineSegment {
                    points: [from, to], ..
                } if to - from == egui::vec2(7., 7.) => Some(from.lerp(to, 0.5)),
                _ => None,
            })
            .expect("tab close icon")
    };
    let button = |pos, pressed| {
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            },
        ]
    };
    frame(&mut app, vec![]);
    let pos = close(&mut app);
    frame(&mut app, button(pos, true));
    reply(&mut app, Ok(vec![pane(2, "")]));
    frame(&mut app, button(pos, false));
    assert_eq!(app.workspace.order, [b]);
    let pos = close(&mut app);
    frame(&mut app, button(pos, true));
    frame(&mut app, button(pos, false));
    assert!(app.tabs.is_empty());
}
