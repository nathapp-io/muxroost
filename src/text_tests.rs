use super::*;
use egui::{Event, ImeEvent, Key as K, Shape};
use trust_tests::{app, pane, reply, sample};

struct Rig {
    ctx: egui::Context,
    app: App,
    key: sessions::Key,
    sent: std::sync::mpsc::Receiver<Vec<u8>>,
}

impl Rig {
    fn new(output: &[u8]) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        fonts::install(&ctx);
        let mut app = app(false);
        reply(&mut app, Ok(sample()));
        let key = sessions::Key::of(0, &pane(1, ""));
        let mut tab = Tab::test_client(ctx.clone());
        let sent = tab.intercept_input();
        app.tabs.insert(key, tab);
        app.workspace.open(key);
        let mut rig = Self {
            ctx,
            app,
            key,
            sent,
        };
        rig.settle();
        rig.app.tabs.get_mut(&key).unwrap().process(output);
        rig.settle();
        rig
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(vec![]);
        }
    }

    fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        self.focused_frame(events, true)
    }

    fn focused_frame(&mut self, events: Vec<Event>, focused: bool) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(980., 700.),
            )),
            focused,
            events,
            ..Default::default()
        };
        let app = &mut self.app;
        self.ctx.run(input, |ctx| app.render(ctx))
    }

    fn sent(&self) -> String {
        let bytes: Vec<u8> = self.sent.try_iter().flatten().collect();
        String::from_utf8(bytes).unwrap()
    }

    // The painted text sections that make up `needle`, with their formats.
    fn format(&mut self, needle: &str) -> egui::TextFormat {
        fn find(shape: &Shape, needle: &str) -> Option<egui::TextFormat> {
            match shape {
                Shape::Text(t) if t.galley.text().contains(needle) => {
                    let mut format = t.galley.job.sections[0].format.clone();
                    if format.color == egui::Color32::PLACEHOLDER {
                        format.color = t.fallback_color;
                    }
                    Some(format)
                }
                Shape::Vec(all) => all.iter().find_map(|s| find(s, needle)),
                _ => None,
            }
        }
        let shapes = self.frame(vec![]).shapes;
        shapes
            .iter()
            .find_map(|s| find(&s.shape, needle))
            .unwrap_or_else(|| panic!("{needle} is not painted"))
    }

    fn painted(&mut self, needle: &str) -> bool {
        fn find(shape: &Shape, needle: &str) -> bool {
            match shape {
                Shape::Text(t) => t.galley.text().contains(needle),
                Shape::Vec(all) => all.iter().any(|s| find(s, needle)),
                _ => false,
            }
        }
        let shapes = self.frame(vec![]).shapes;
        shapes.iter().any(|s| find(&s.shape, needle))
    }
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit(text.into()))
}

fn commit(text: &str) -> Event {
    Event::Ime(ImeEvent::Commit(text.into()))
}

fn key(key: K) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

#[test]
fn text_styles_reach_the_screen() {
    let mut rig = Rig::new(
        b"normal \x1b[1mstrong\x1b[0m \x1b[3mslanted\x1b[0m \x1b[2mfaint\x1b[0m \x1b[4mlined\x1b[0m",
    );
    let normal = rig.format("normal");
    let strong = rig.format("strong");
    assert_eq!(strong.font_id.family, fonts::bold_family(&rig.ctx));
    assert_ne!(strong.font_id.family, normal.font_id.family);
    assert_eq!(strong.color, normal.color);
    assert!(rig.format("slanted").italics && !normal.italics);
    let faint = rig.format("faint").color;
    let sum = |c: egui::Color32| c.to_array()[..3].iter().map(|&v| u32::from(v)).sum::<u32>();
    assert!(sum(faint) < sum(normal.color) * 4 / 5);
    // Dim text stays readable on the terminal background.
    assert!(sum(faint) > 300, "{faint:?}");
}

#[test]
fn underline_covers_exactly_its_cells() {
    let lines = |rig: &mut Rig| {
        rig.frame(vec![])
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::LineSegment { points, stroke }
                    if stroke.width == 1. && points[0].x > 200. && points[0].y == points[1].y =>
                {
                    Some(points[1].x - points[0].x)
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let mut plain = Rig::new("ab中文cd".as_bytes());
    let before = lines(&mut plain).len();
    let mut rig = Rig::new("ab\x1b[4m中文\x1b[0mcd".as_bytes());
    let after = lines(&mut rig);
    assert_eq!(after.len(), before + 1);
    let cell = rig
        .ctx
        .fonts(|f| f.glyph_width(&egui::FontId::monospace(14.), 'M'));
    assert!(
        after.iter().any(|w| (w - 4. * cell).abs() < 0.5),
        "{after:?}"
    );
}

#[test]
fn dim_and_bold_share_a_reset() {
    let mut parser = vt100::Parser::new(2, 20, 0);
    parser.process(b"\x1b[1;2ma\x1b[22mb\x1b[2mc\x1b[1md\x1b[0me");
    let flags = |parser: &vt100::Parser| {
        (0..5)
            .map(|col| {
                let cell = parser.screen().cell(0, col).unwrap();
                (cell.bold(), cell.dim())
            })
            .collect::<Vec<_>>()
    };
    let expected = [
        (true, true),
        (false, false),
        (false, true),
        (true, true),
        (false, false),
    ];
    assert_eq!(flags(&parser), expected);
    // Formatted output must reproduce the same attributes.
    let mut copy = vt100::Parser::new(2, 20, 0);
    copy.process(&parser.screen().contents_formatted());
    assert_eq!(flags(&copy), expected);
}

#[test]
fn only_committed_text_is_sent() {
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![Event::Ime(ImeEvent::Enabled), preedit("ŋi")]);
    assert_eq!(rig.sent(), "");
    assert!(rig.painted("ŋ"));
    // Keys used to choose a candidate stay with the input method.
    rig.frame(vec![
        key(K::ArrowDown),
        key(K::Backspace),
        key(K::Enter),
        Event::Text("x".into()),
        preedit("你好"),
    ]);
    assert_eq!(rig.sent(), "");
    assert!(rig.painted("你"));
    rig.frame(vec![commit("你好"), Event::Ime(ImeEvent::Disabled)]);
    assert_eq!(rig.sent(), "你好");
    assert!(!rig.painted("你"));
    // Ordinary typing works again at once.
    rig.frame(vec![Event::Text("a".into()), key(K::Enter)]);
    assert_eq!(rig.sent(), "a\r");
}

#[test]
fn composing_sits_at_the_cursor_and_stays_inside() {
    let mut rig = Rig::new(b"abc");
    let start = rig.frame(vec![]).platform_output.ime.unwrap().rect;
    assert!(start.width() > 5. && start.height() > 10.);
    rig.app
        .tabs
        .get_mut(&rig.key)
        .unwrap()
        .process(b"defgh\r\n");
    let next = rig.frame(vec![]).platform_output.ime.unwrap().rect;
    assert!(next.top() > start.top() && next.left() < start.left());

    let (cols, _) = rig.app.tabs[&rig.key].grid_size();
    let edge = format!("\x1b[1;{cols}H");
    rig.app
        .tabs
        .get_mut(&rig.key)
        .unwrap()
        .process(edge.as_bytes());
    let cursor = rig.frame(vec![]).platform_output.ime.unwrap().rect;
    rig.frame(vec![preedit("你好世界")]);
    let shifted = rig.frame(vec![]).platform_output.ime.unwrap().rect;
    let cells = (cursor.left() - shifted.left()) / cursor.width();
    assert!((cells - 7.).abs() < 0.1, "{cells}");
}

#[test]
fn unfinished_text_is_dropped_when_input_moves_elsewhere() {
    // The window loses focus.
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![preedit("ni")]);
    let out = rig.focused_frame(vec![], false);
    assert!(out.platform_output.ime.is_none());
    rig.settle();
    rig.frame(vec![Event::Text("a".into())]);
    assert_eq!(rig.sent(), "a");

    // A dialog opens.
    rig.frame(vec![preedit("ni")]);
    rig.app.dialog = Some(dashboard::Dialog::History);
    rig.frame(vec![]);
    rig.frame(vec![commit("你")]);
    assert_eq!(rig.sent(), "");
    rig.app.dialog = None;
    rig.settle();
    rig.sent();

    // Another tab opens while composing.
    let other = sessions::Key::of(0, &pane(2, ""));
    let mut tab = Tab::test_client(rig.ctx.clone());
    let received = tab.intercept_input();
    rig.app.tabs.insert(other, tab);
    rig.frame(vec![preedit("ni")]);
    rig.app.workspace.open(other);
    rig.frame(vec![commit("你")]);
    assert_eq!(rig.sent(), "");
    assert!(received.try_recv().is_err());

    // The connection ends.
    rig.app.workspace.open(rig.key);
    rig.settle();
    rig.frame(vec![preedit("ni")]);
    rig.app
        .tabs
        .get_mut(&rig.key)
        .unwrap()
        .disconnect_for_test();
    let out = rig.frame(vec![commit("你")]);
    assert!(out.platform_output.ime.is_none());
    assert_eq!(rig.sent(), "");
}

#[test]
fn multi_line_dictation_is_reviewed_and_control_codes_are_blocked() {
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![commit("rm -r x\nls")]);
    assert_eq!(rig.sent(), "");
    assert!(rig.painted("Pasting multiple lines can run commands."));
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![commit("a\u{1b}[31m")]);
    assert_eq!(rig.sent(), "");
    assert!(rig.painted("Paste blocked"));
    // A composed line is typing, so it is not marked as a paste.
    let mut rig = Rig::new(b"\x1b[?2004h$ ");
    rig.frame(vec![commit("你好")]);
    assert_eq!(rig.sent(), "你好");
}

#[test]
fn text_left_in_a_hidden_terminal_never_blocks_typing() {
    // Reopen the same session from the Mini list.
    let mut rig = Rig::new(b"$ ");
    let target = pane(1, "");
    rig.app.resize(&rig.ctx.clone());
    rig.settle();
    rig.app.open_compact(rig.key, &target, &rig.ctx.clone());
    rig.settle();
    rig.frame(vec![preedit("ŋ")]);
    rig.app.back_to_list(&rig.ctx.clone());
    // The system reports the end while the list is showing.
    rig.frame(vec![Event::Ime(ImeEvent::Disabled)]);
    rig.app.open_compact(rig.key, &target, &rig.ctx.clone());
    for _ in 0..3 {
        rig.frame(vec![Event::Text("l".into())]);
    }
    assert!(rig.sent().ends_with("ll"));
    assert!(!rig.painted("ŋ"));

    // Compose in the full view and open the session in Mini.
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![preedit("ŋ")]);
    rig.app.workspace.dashboard();
    rig.app.resize(&rig.ctx.clone());
    rig.frame(vec![]);
    rig.app.open_compact(rig.key, &target, &rig.ctx.clone());
    for _ in 0..3 {
        rig.frame(vec![Event::Text("l".into())]);
    }
    assert!(rig.sent().ends_with("ll"));

    // Leave for another tab and come back.
    let mut rig = Rig::new(b"$ ");
    let other = sessions::Key::of(0, &pane(2, ""));
    rig.app
        .tabs
        .insert(other, Tab::test_client(rig.ctx.clone()));
    rig.frame(vec![preedit("ŋ")]);
    rig.app.workspace.open(other);
    rig.settle();
    rig.app.workspace.open(rig.key);
    rig.settle();
    rig.frame(vec![Event::Text("l".into())]);
    assert_eq!(rig.sent(), "l");
}

#[test]
fn a_repeated_pass_keeps_the_composition_and_sends_once() {
    let mut rig = Rig::new(b"$ ");
    let twice = |rig: &mut Rig, events: Vec<Event>| {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(980., 700.),
            )),
            events,
            ..Default::default()
        };
        let app = &mut rig.app;
        let mut passes = 0;
        let out = rig.ctx.run(input, |ctx| {
            passes += 1;
            app.render(ctx);
            if passes == 1 {
                ctx.request_discard("fixture");
            }
        });
        assert_eq!(passes, 2);
        out
    };
    let out = twice(&mut rig, vec![preedit("ŋ")]);
    assert!(out.platform_output.ime.is_some());
    assert!(twice(&mut rig, vec![]).platform_output.ime.is_some());
    assert!(rig.painted("ŋ"));
    twice(&mut rig, vec![commit("你")]);
    assert_eq!(rig.sent(), "你");
}

#[test]
fn composing_ignores_cut_and_copy_and_returns_to_live_output() {
    let mut rig = Rig::new(b"$ ");
    rig.frame(vec![preedit("ŋ")]);
    // Linux turns Ctrl+X and Ctrl+C into these. They would reach the shell.
    let input = egui::RawInput {
        modifiers: egui::Modifiers::CTRL,
        events: vec![Event::Cut, Event::Copy],
        ..Default::default()
    };
    let app = &mut rig.app;
    let _ = rig.ctx.run(input, |ctx| app.render(ctx));
    assert_eq!(rig.sent(), "");
    assert!(rig.painted("ŋ"));

    let mut rig = Rig::new(b"live output");
    let history = (0..200).map(|n| format!("old {n}")).collect();
    rig.app
        .tabs
        .get_mut(&rig.key)
        .unwrap()
        .read_history(history, 100);
    assert!(rig.painted("old ") && !rig.painted("live output"));
    rig.frame(vec![preedit("ŋ")]);
    assert!(rig.painted("live output"));
}

#[test]
fn underline_colour_does_not_change_the_text() {
    let mut parser = vt100::Parser::new(1, 20, 0);
    parser.process(b"\x1b[4;58;2;255;1;2ma\x1b[58;5;2mb\x1b[59mc\x1b[58:2::1:2:3md");
    for col in 0..4 {
        let cell = parser.screen().cell(0, col).unwrap();
        assert!(cell.underline(), "{col}");
        assert!(!cell.dim() && !cell.bold(), "{col}");
        assert_eq!(cell.fgcolor(), vt100::Color::Default);
    }
}

#[test]
fn typing_never_reaches_the_shell_while_a_menu_is_open() {
    // Session actions, the new tab menu, Split and a sidebar group.
    for (label, nth) in [("•••", 1), ("Open…", 0), ("Split", 0), ("•••", 0)] {
        let mut rig = Rig::new(b"$ ");
        let host = rig.app.servers[0].host.clone();
        rig.app.prefs.remember(&host);
        rig.app.workspace.dashboard();
        rig.app.workspace.open(rig.key);
        rig.settle();
        rig.sent();
        let find = |rig: &mut Rig| {
            let mut found: Vec<_> = rig
                .frame(vec![])
                .shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() / 2.)
                    }
                    _ => None,
                })
                .collect();
            found.sort_by(|a, b| a.x.total_cmp(&b.x));
            found[nth]
        };
        let at = find(&mut rig);
        for pressed in [true, false] {
            rig.frame(vec![
                Event::PointerMoved(at),
                Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ]);
        }
        rig.settle();
        rig.sent();
        rig.frame(vec![Event::Text("x".into()), key(K::Enter)]);
        rig.frame(vec![commit("你"), Event::Paste("y".into())]);
        assert_eq!(rig.sent(), "", "{label} {nth}");
        // Escape closes the menu and does not reach the shell either.
        rig.frame(vec![key(K::Escape)]);
        rig.settle();
        assert_eq!(rig.sent(), "", "{label} {nth}");
        rig.frame(vec![Event::Text("z".into())]);
        assert_eq!(rig.sent(), "z", "{label} {nth}");
    }
}
