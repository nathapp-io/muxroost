use super::*;
use egui::Pos2;
use split_tests::Screen;
use trust_tests::pane;

fn host(name: &str) -> Host {
    Host {
        alias: format!("{name}.invalid"),
        port: None,
        socket: None,
        tmux_path: None,
    }
}

// Saved hosts in two groups. The first `online` of them are connected.
fn fleet(total: usize, online: usize) -> App {
    let mut prefs = Preferences::default();
    for n in 1..=total {
        let host = host(&format!("box-{n:02}"));
        prefs.remember(&host);
        prefs.set_display_name(&host, &format!("Box {n:02}"));
        if n % 2 == 0 {
            prefs.set_group(&host, "Lab".into());
        }
    }
    let mut app = App::empty(prefs, vec![], String::new());
    app.adding = false;
    for n in 1..=online {
        let mut server = Server::new(host(&format!("box-{n:02}")));
        server.slot = n - 1;
        server.receive(vec![pane(1, ""), pane(2, "")], true);
        server.next = Instant::now() + Duration::from_secs(600);
        app.servers.push(server);
    }
    app
}

fn named(screen: &mut Screen, text: &str) -> Vec<egui::Rect> {
    let all = screen.texts();
    all.into_iter()
        .filter(|(t, r)| t == text && r.left() < 222.)
        .map(|(_, r)| r)
        .collect()
}

#[test]
fn every_host_has_one_line_in_one_list() {
    let mut screen = Screen::with(fleet(6, 3), 1200., 900.);
    let mut lines = vec![];
    for n in 1..=6 {
        let found = named(&mut screen, &format!("Box {n:02}"));
        assert_eq!(found.len(), 1, "Box {n:02}");
        lines.push(found[0].center().y);
    }
    lines.sort_by(f32::total_cmp);
    assert!(lines.windows(2).all(|w| w[1] - w[0] >= 24.), "{lines:?}");
    let same_group = lines.windows(2).filter(|w| w[1] - w[0] <= 34.).count();
    assert!(same_group >= 4, "{lines:?}");
    assert!(named(&mut screen, "SAVED").is_empty());
}

#[test]
fn ten_hosts_fit_the_default_window_and_the_footer_stays_visible() {
    for (width, height, total) in [(980., 700., 12), (980., 700., 40), (1200., 420., 12)] {
        let mut screen = Screen::with(fleet(total, 4), width, height);
        for label in ["History", "Quiet mode", "Settings", "Quit"] {
            let found = named(&mut screen, label);
            assert_eq!(found.len(), 1, "{label} at {height}");
            assert!(found[0].height() > 10. && found[0].bottom() < height);
        }
        let shown = screen.texts();
        let shown = shown
            .iter()
            .filter(|(t, r)| t.starts_with("Box ") && r.left() < 222. && r.height() > 10.)
            .count();
        assert!(shown >= if height > 600. { 10 } else { 2 }, "{shown}");
    }
}

#[test]
fn problems_are_written_out_and_alerts_are_counted() {
    let mut app = fleet(6, 5);
    app.servers[0].receive(vec![pane(1, "waiting:claude-auto"), pane(2, "")], true);
    app.servers[1].status = "SSH timed out".into();
    app.servers[2].panes.clear();
    app.servers[2].status = "No server".into();
    app.disconnect(3);
    app.servers[4].status = "Connecting".into();
    let mut screen = Screen::with(app, 1200., 900.);
    let texts = screen.texts();
    let beside = |name: &str| {
        let row = texts
            .iter()
            .find(|(t, r)| t == name && r.left() < 222.)
            .unwrap()
            .1;
        let mut found: Vec<_> = texts
            .iter()
            .filter(|(t, r)| {
                t != name && r.left() < 222. && (r.center().y - row.center().y).abs() < 6.
            })
            .collect();
        found.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        let words: Vec<_> = found.iter().map(|(t, _)| t.as_str()).collect();
        words.join(" ")
    };
    assert_eq!(beside("Box 01"), "1 alert 2");
    assert_eq!(beside("Box 02"), "offline");
    assert_eq!(beside("Box 03"), "empty");
    assert_eq!(beside("Box 04"), "off");
    assert_eq!(beside("Box 05"), "connecting");
    assert_eq!(beside("Box 06"), "off");
}

#[test]
fn long_host_names_never_cover_the_status() {
    let mut app = fleet(1, 1);
    let long = "A very long display name for the build machine";
    app.prefs.set_display_name(&host("box-01"), long);
    app.servers[0].receive(vec![pane(1, "waiting:claude-auto")], true);
    let mut screen = Screen::with(app, 980., 700.);
    let texts = screen.texts();
    let name = texts.iter().find(|(t, _)| t.starts_with("A very")).unwrap();
    let alert = texts
        .iter()
        .find(|(t, r)| t == "1 alert" && r.left() < 195. && r.top() > 150.)
        .unwrap();
    assert!(name.0.ends_with('…'));
    assert!(name.1.right() <= alert.1.left());
}

#[test]
fn clicking_a_line_opens_a_known_host_or_connects_a_saved_one() {
    let mut screen = Screen::with(fleet(3, 1), 1200., 900.);
    let known = named(&mut screen, "Box 01")[0].center();
    screen.click(known);
    assert!(screen.app.scope == Scope::Host(0));
    assert_eq!(screen.app.servers.len(), 1);

    let saved = named(&mut screen, "Box 03")[0].center();
    screen.click(saved);
    assert_eq!(screen.app.servers.len(), 2);
    assert!(screen.app.servers[1].host == host("box-03"));
    assert!(screen.app.scope == Scope::Host(1));

    // A failed host shows its page and error. It is not reset by a click.
    screen.app.servers[0].status = "SSH timed out".into();
    let generation = screen.app.servers[0].generation;
    screen.click(known);
    assert!(screen.app.scope == Scope::Host(0));
    assert_eq!(screen.app.servers[0].generation, generation);
}

#[test]
fn group_menu_connects_and_disconnects_only_its_group() {
    let mut screen = Screen::with(fleet(4, 0), 1200., 900.);
    // An app without servers shows the form. Keep one unrelated host.
    let mut other = Server::new(host("other"));
    other.next = Instant::now() + Duration::from_secs(600);
    screen.app.servers.push(other);
    screen.app.adding = false;
    let open_menu = |screen: &mut Screen| {
        let heading = named(screen, "Lab")[0].center();
        let menu = named(screen, "•••")
            .into_iter()
            .find(|r| (r.center().y - heading.y).abs() < 6.)
            .unwrap();
        screen.click(menu.center());
    };
    let choose = |screen: &mut Screen, label: &str| {
        let all = screen.texts();
        let at = all.iter().find(|(t, _)| t == label).unwrap().1.center();
        screen.click(at);
    };
    open_menu(&mut screen);
    choose(&mut screen, "Connect all");
    let mut names: Vec<_> = screen.app.servers.iter().map(|s| &s.host.alias).collect();
    names.sort();
    assert_eq!(names, ["box-02.invalid", "box-04.invalid", "other.invalid"]);
    for server in &mut screen.app.servers {
        server.busy = false;
    }
    open_menu(&mut screen);
    choose(&mut screen, "Disconnect all");
    let off = |s: &&Server| s.status == "Disconnected";
    assert_eq!(screen.app.servers.iter().filter(off).count(), 2);
    assert_ne!(screen.app.servers[0].status, "Disconnected");
}

#[test]
fn narrow_windows_show_the_same_list_in_the_drawer() {
    for (height, hosts) in [(420., 20), (700., 20), (700., 1), (1100., 20)] {
        let mut screen = Screen::with(fleet(hosts, 1), 600., height);
        screen.app.host_drawer = true;
        for _ in 0..4 {
            screen.frame(vec![]);
        }
        assert_eq!(named(&mut screen, "Box 01").len(), 1);
        for label in ["History", "Settings", "Quit"] {
            // The toolbar has its own Settings button above the drawer list.
            let found: Vec<_> = named(&mut screen, label)
                .into_iter()
                .filter(|r| r.top() > height / 2.)
                .collect();
            assert_eq!(found.len(), 1, "{label} at {height} with {hosts}");
            assert!(found[0].height() > 10. && found[0].bottom() < height);
        }
    }
}

fn mini(modifiers: egui::Modifiers, stale: bool) -> Screen {
    let mut app = fleet(1, 1);
    let key = sessions::Key::of(0, &pane(2, ""));
    app.tabs
        .insert(key, Tab::test_client(egui::Context::default()));
    let mut screen = Screen::with(app, 380., 400.);
    let ctx = screen.ctx.clone();
    screen.app.resize(&ctx);
    if stale {
        screen.app.servers[0].status = "SSH timed out".into();
    }
    for _ in 0..3 {
        screen.frame(vec![]);
    }
    let all = screen.texts();
    let at: Pos2 = all
        .iter()
        .find(|(t, _)| t == "fixture-2")
        .unwrap()
        .1
        .center();
    for pressed in [true, false] {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, screen.size)),
            modifiers,
            events: vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                },
            ],
            ..Default::default()
        };
        let app = &mut screen.app;
        let _ = ctx.run(input, |ctx| app.render(ctx));
    }
    screen
}

#[test]
fn a_mini_click_stays_in_mini_and_command_click_opens_the_preview() {
    let key = sessions::Key::of(0, &pane(2, ""));
    let screen = mini(egui::Modifiers::NONE, false);
    assert_eq!(screen.app.mini.as_ref().unwrap().terminal, Some(key));

    let screen = mini(egui::Modifiers::COMMAND, false);
    assert!(screen.app.mini.is_none());
    assert_eq!(screen.app.preview_key, Some(key));
    assert!(screen.app.workspace.primary.is_none());

    let screen = mini(egui::Modifiers::NONE, true);
    let desktop = screen.app.mini.as_ref().unwrap();
    assert!(desktop.terminal.is_none());
    assert!(screen.app.notice.text().contains("offline"));
}

#[test]
fn long_mini_names_end_with_an_ellipsis() {
    for dense in [false, true] {
        let mut app = fleet(1, 1);
        app.prefs.mini_dense = dense;
        let mut long = pane(1, "waiting:claude-auto");
        long.title = "payments-refactor-with-a-very-long-session-name".into();
        app.servers[0].receive(vec![long], true);
        let mut screen = Screen::with(app, 380., 300.);
        let ctx = screen.ctx.clone();
        screen.app.resize(&ctx);
        for _ in 0..3 {
            screen.frame(vec![]);
        }
        let texts = screen.texts();
        let title = texts
            .iter()
            .find(|(t, _)| t.starts_with("payments"))
            .unwrap();
        assert!(title.0.ends_with('…'), "{dense}: {}", title.0);
    }
}

#[test]
fn version_is_shown_only_in_settings() {
    let version = env!("CARGO_PKG_VERSION");
    let mut screen = Screen::with(fleet(1, 1), 980., 700.);
    assert!(!screen.texts().iter().any(|(t, _)| t.contains(version)));
    screen.app.settings = true;
    assert!(screen.texts().iter().any(|(t, _)| t.contains(version)));
}

#[test]
fn input_borders_stand_out_from_both_backgrounds() {
    let light = |c: egui::Color32| {
        let part = |v: u8| {
            let v = f32::from(v) / 255.;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
    };
    for back in [theme::BG, theme::CARD] {
        let ratio = (light(theme::INPUT_EDGE) + 0.05) / (light(back) + 0.05);
        assert!(ratio >= 3., "{ratio}");
    }
}

#[test]
fn ports_and_sockets_of_one_host_stay_visible() {
    let mut app = App::empty(Preferences::default(), vec![], String::new());
    app.adding = false;
    for (port, socket) in [(None, "alpha"), (None, "beta"), (Some(2222), "alpha")] {
        let host = Host {
            alias: "deploy@build.internal.example".into(),
            port: port.and_then(std::num::NonZeroU16::new),
            socket: Some(socket.into()),
            tmux_path: None,
        };
        app.prefs.remember(&host);
    }
    app.servers.push(Server::new(host("other")));
    app.servers[0].next = Instant::now() + Duration::from_secs(600);
    let mut screen = Screen::with(app, 980., 700.);
    for tail in [" / alpha", " / beta", ":2222 / alpha"] {
        assert_eq!(named(&mut screen, tail).len(), 1, "{tail}");
    }
}

#[test]
fn keyboard_focus_scrolls_hidden_hosts_into_view() {
    let mut screen = Screen::with(fleet(40, 1), 1200., 500.);
    let tab = |pressed| egui::Event::Key {
        key: egui::Key::Tab,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Default::default(),
    };
    screen.app.prefs.cycle_tabs = false;
    let mut reached = false;
    for _ in 0..60 {
        screen.frame(vec![tab(true), tab(false)]);
        for _ in 0..40 {
            screen.frame(vec![]);
        }
        reached |= named(&mut screen, "Box 40")
            .iter()
            .any(|r| r.height() > 10.);
    }
    assert!(reached);
}

#[test]
fn escape_closes_the_menu_before_the_drawer() {
    let mut screen = Screen::with(fleet(4, 1), 600., 700.);
    screen.app.host_drawer = true;
    for _ in 0..4 {
        screen.frame(vec![]);
    }
    let menu = named(&mut screen, "•••")[0].center();
    screen.click(menu);
    let shows_menu =
        |screen: &mut Screen| screen.texts().iter().any(|(t, _)| t == "Disconnect all");
    assert!(shows_menu(&mut screen));
    let escape = |screen: &mut Screen| {
        for pressed in [true, false] {
            screen.frame(vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            }]);
        }
    };
    escape(&mut screen);
    assert!(!shows_menu(&mut screen) && screen.app.host_drawer);
    escape(&mut screen);
    assert!(!screen.app.host_drawer);
}

#[test]
fn painted_input_borders_use_the_clear_color() {
    let mut screen = Screen::with(fleet(1, 1), 980., 700.);
    let hint = screen.texts();
    let hint = hint
        .iter()
        .find(|(t, _)| t.starts_with("Search"))
        .unwrap()
        .1;
    for pointer in [Pos2::ZERO, hint.center()] {
        screen.frame(vec![egui::Event::PointerMoved(pointer)]);
        let found = screen.frame(vec![]).shapes.iter().any(|s| match &s.shape {
            egui::Shape::Rect(r) => {
                r.rect.contains(hint.center())
                    && r.rect.height() < 40.
                    && r.stroke.color == theme::INPUT_EDGE
            }
            _ => false,
        });
        assert!(found, "{pointer:?}");
    }
}
