use super::*;
use egui::{Event, Pos2, Rect};
use trust_tests::{app, pane, reply};

pub(crate) struct Screen {
    pub ctx: egui::Context,
    pub app: App,
    pub size: egui::Vec2,
}

impl Screen {
    fn new(width: f32, height: f32, sessions: u64) -> Self {
        let mut app = app(false);
        reply(&mut app, Ok((1..=sessions).map(|n| pane(n, "")).collect()));
        app.scope = Scope::All;
        let mut screen = Self {
            ctx: egui::Context::default(),
            app,
            size: egui::vec2(width, height),
        };
        theme::install(&screen.ctx);
        screen.frame(vec![]);
        let watch = screen.app.watch.as_mut().unwrap();
        watch.at = Some(Instant::now());
        watch.snapshot = (1..=100).map(|n| format!("output {n}\n")).collect();
        for _ in 0..3 {
            screen.frame(vec![]);
        }
        screen
    }

    pub(crate) fn with(app: App, width: f32, height: f32) -> Self {
        let mut screen = Self {
            ctx: egui::Context::default(),
            app,
            size: egui::vec2(width, height),
        };
        theme::install(&screen.ctx);
        for _ in 0..3 {
            screen.frame(vec![]);
        }
        screen
    }

    // Every visible piece of text with its place, in painting order.
    pub(crate) fn texts(&mut self) -> Vec<(String, Rect)> {
        fn walk(shape: &egui::Shape, clip: Rect, out: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(t) => {
                    let rect = t.galley.rect.translate(t.pos.to_vec2()).intersect(clip);
                    if rect.is_positive() {
                        // Shortened text is painted, not the original.
                        let shown = t.galley.rows.iter().map(|r| r.text()).collect();
                        out.push((shown, rect));
                    }
                }
                egui::Shape::Vec(all) => all.iter().for_each(|s| walk(s, clip, out)),
                _ => {}
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
        let mut out = vec![];
        for s in self.frame(vec![]).shapes {
            walk(&s.shape, s.clip_rect.intersect(screen), &mut out);
        }
        out
    }

    pub(crate) fn click(&mut self, pos: Pos2) {
        self.frame(vec![Event::PointerMoved(pos)]);
        self.button(pos, true);
        self.button(pos, false);
        for _ in 0..3 {
            self.frame(vec![]);
        }
    }

    pub(crate) fn frame(&mut self, events: Vec<Event>) -> egui::FullOutput {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            events,
            ..Default::default()
        };
        self.app.navigation_input(&self.ctx, &mut input);
        let app = &mut self.app;
        self.ctx.run(input, |ctx| app.render(ctx))
    }

    pub(crate) fn exact(&mut self, label: &str) -> Rect {
        self.texts()
            .into_iter()
            .find(|(text, _)| text == label)
            .unwrap_or_else(|| panic!("Missing {label}"))
            .1
    }

    // Visible area of the painted text that contains `needle`.
    pub(crate) fn visible(&mut self, needle: &str) -> Option<Rect> {
        fn find(shape: &egui::Shape, needle: &str) -> Option<Rect> {
            match shape {
                egui::Shape::Text(t) if t.galley.text().contains(needle) => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()))
                }
                egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, needle)),
                _ => None,
            }
        }
        let screen = Rect::from_min_size(Pos2::ZERO, self.size);
        self.frame(vec![]).shapes.iter().find_map(|s| {
            find(&s.shape, needle)
                .map(|r| r.intersect(s.clip_rect).intersect(screen))
                .filter(|r| r.is_positive())
        })
    }

    fn output(&mut self) -> Rect {
        self.visible("output 1\n").unwrap()
    }

    // Find the divider the way a user does, by the changing pointer.
    fn divider(&mut self, icon: egui::CursorIcon) -> Pos2 {
        let vertical = icon == egui::CursorIcon::ResizeVertical;
        let end = if vertical { self.size.y } else { self.size.x };
        let mut at = 0.;
        while at < end {
            let pos = if vertical {
                egui::pos2(self.size.x * 0.6, at)
            } else {
                egui::pos2(at, self.size.y * 0.7)
            };
            self.frame(vec![Event::PointerMoved(pos)]);
            if self.frame(vec![]).platform_output.cursor_icon == icon {
                return pos
                    + if vertical {
                        egui::vec2(0., 2.)
                    } else {
                        egui::vec2(2., 0.)
                    };
            }
            at += 3.;
        }
        panic!("no divider");
    }

    pub(crate) fn button(&mut self, pos: Pos2, pressed: bool) {
        self.frame(vec![Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }]);
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.button(from, true);
        for step in 1..=5 {
            self.frame(vec![Event::PointerMoved(from.lerp(to, step as f32 / 5.))]);
        }
        self.button(to, false);
        self.frame(vec![]);
    }
}

#[test]
fn preview_fills_the_height_below_the_list() {
    let mut small = Screen::new(980., 700., 30);
    let small = small.output();
    // The previous layout showed about 110 points here.
    assert!(small.height() > 180., "{small:?}");
    let mut tall = Screen::new(980., 1200., 30);
    let tall = tall.output();
    assert!(tall.height() > 500., "{tall:?}");
    assert!(tall.bottom() > 1160., "{tall:?}");
}

#[test]
fn a_short_list_gives_its_space_to_the_preview() {
    let long = Screen::new(980., 900., 30).output();
    let short = Screen::new(980., 900., 2).output();
    assert!(short.height() > long.height() + 100.);
}

#[test]
fn wide_windows_place_the_preview_beside_the_list() {
    let mut screen = Screen::new(1440., 900., 30);
    let row = screen.visible("fixture-1").unwrap();
    let output = screen.output();
    assert!(output.left() > row.right() + 100.);
    assert!(output.height() > 580., "{output:?}");
    // The host stays readable in the narrower table.
    assert!(screen.visible("Host").is_some());
    assert!(screen.visible("fixture.invalid").is_some());
}

#[test]
fn small_windows_scroll_instead_of_squeezing_the_preview_away() {
    let mut screen = Screen::new(420., 360., 30);
    for _ in 0..12 {
        screen.frame(vec![
            Event::PointerMoved(egui::pos2(200., 300.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -400.),
                modifiers: Default::default(),
            },
        ]);
    }
    for _ in 0..30 {
        screen.frame(vec![]);
    }
    assert!(screen.exact("Open session").is_positive());
    assert!(screen.output().height() > 30.);
}

#[test]
fn dragging_the_divider_is_saved_limited_and_reset_by_double_click() {
    use egui::CursorIcon as C;
    for (width, icon) in [(980., C::ResizeVertical), (1440., C::ResizeHorizontal)] {
        let vertical = icon == C::ResizeVertical;
        let mut screen = Screen::new(width, 900., 30);
        let before = screen.output();
        let start = screen.divider(icon);
        let shift = |by: f32| {
            if vertical {
                egui::vec2(0., by)
            } else {
                egui::vec2(by, 0.)
            }
        };
        screen.drag(start, start + shift(-60.));
        let after = screen.output();
        let grown = if vertical {
            after.height() - before.height()
        } else {
            before.left() - after.left()
        };
        assert!((grown - 60.).abs() < 8., "{width}: {grown}");

        // The choice survives a restart.
        let saved: Preferences =
            toml::from_str(&toml::to_string(&screen.app.snapshot()).unwrap()).unwrap();
        assert_eq!(saved.split, screen.app.prefs.split);
        assert_ne!(saved.split, Preferences::default().split);

        // Neither side can disappear.
        for by in [-2000., 2000.] {
            let at = screen.divider(icon);
            screen.drag(at, at + shift(by));
            assert!(screen.visible("fixture-1").is_some());
            assert!(screen.output().height() > 60.);
        }

        let at = screen.divider(icon);
        for _ in 0..2 {
            screen.button(at, true);
            screen.button(at, false);
        }
        screen.frame(vec![]);
        assert_eq!(screen.app.prefs.split, Preferences::default().split);
    }
}

#[test]
fn a_short_list_never_saves_a_size_the_user_did_not_see() {
    use egui::CursorIcon::ResizeVertical;
    let default = Preferences::default().split;
    let mut screen = Screen::new(980., 900., 3);
    let at = screen.divider(ResizeVertical);
    screen.drag(at, at + egui::vec2(0., 300.));
    assert_eq!(screen.app.prefs.split, default);
    // Upwards there is room, so that choice counts.
    let before = screen.output().height();
    screen.drag(at, at - egui::vec2(0., 40.));
    assert!((screen.output().height() - before - 40.).abs() < 8.);
    assert_ne!(screen.app.prefs.split, default);

    // Two rows cannot be resized, so the line does not offer it.
    let mut screen = Screen::new(980., 900., 2);
    let y = screen.output().top() - 100.;
    for step in 0..40 {
        let pos = egui::pos2(600., y - 60. + step as f32 * 3.);
        screen.frame(vec![Event::PointerMoved(pos)]);
        let icon = screen.frame(vec![]).platform_output.cursor_icon;
        assert_ne!(icon, ResizeVertical);
    }
}

#[test]
fn wide_short_windows_show_the_newest_output_without_scrolling() {
    let mut screen = Screen::new(1400., 420., 30);
    let output = screen.output();
    assert!(output.bottom() < 420., "{output:?}");
    // The text ends at its frame, not at the edge of a clipped page.
    assert!(
        output.bottom() > 380. && output.height() > 60.,
        "{output:?}"
    );
    let end = screen
        .frame(vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("output 1\n") => {
                Some(t.pos.y + t.galley.rect.bottom())
            }
            _ => None,
        });
    assert!(end.unwrap() < 440., "{end:?}");
}

#[test]
fn very_narrow_windows_can_scroll_to_the_newest_output() {
    let mut screen = Screen::new(310., 420., 30);
    // An agent label wraps the preview controls onto more rows.
    let mut rows: Vec<_> = (1..=30).map(|n| pane(n, "")).collect();
    rows[0].event = "waiting:claude-auto".into();
    reply(&mut screen.app, Ok(rows));
    for _ in 0..40 {
        // The list scrolls first and then hands the wheel to the page.
        screen.frame(vec![
            Event::PointerMoved(egui::pos2(150., 300.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0., -200.),
                modifiers: Default::default(),
            },
        ]);
    }
    for _ in 0..30 {
        screen.frame(vec![]);
    }
    let output = screen.output();
    assert!(output.height() > 30., "{output:?}");
    let end = screen
        .frame(vec![])
        .shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("output 1\n") => {
                Some((t.pos.y + t.galley.rect.bottom(), s.clip_rect.bottom()))
            }
            _ => None,
        });
    let (end, clip) = end.unwrap();
    assert!(end <= clip + 2., "{end} {clip}");
}

#[test]
fn arrow_keys_keep_the_selected_row_and_newest_output_visible() {
    for width in [980., 1440.] {
        let mut screen = Screen::new(width, 800., 30);
        for _ in 0..20 {
            for pressed in [true, false] {
                screen.frame(vec![Event::Key {
                    key: egui::Key::ArrowDown,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }]);
            }
        }
        assert_eq!(screen.app.preview_key.unwrap().session, 21);
        let row = screen.visible("fixture-21").unwrap();
        assert!(row.height() > 10., "{row:?}");
        let watch = screen.app.watch.as_mut().unwrap();
        watch.at = Some(Instant::now());
        watch.snapshot = (1..=100).map(|n| format!("output {n}\n")).collect();
        for _ in 0..4 {
            screen.frame(vec![]);
        }
        let shapes = screen.frame(vec![]).shapes;
        let newest_visible = shapes.iter().any(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text().contains("output 1\n") => {
                let bottom = t.pos.y + t.galley.rect.bottom();
                bottom <= s.clip_rect.bottom() + 20.
            }
            _ => false,
        });
        assert!(newest_visible);
    }
}

#[test]
fn damaged_split_settings_fall_back_to_the_default() {
    for bad in ["nan", "-1.0", "7.5"] {
        let text = format!("split = [{bad}, {bad}]");
        let prefs: Preferences = toml::from_str(&text).unwrap();
        let split = prefs.normalized().split;
        assert!(split.iter().all(|v| (0.1..=0.9).contains(v)), "{split:?}");
    }
    let old: Preferences = toml::from_str("quiet = false").unwrap();
    assert_eq!(old.split, Preferences::default().split);
}

#[test]
fn keyboard_resizes_and_resets_both_layouts_without_changing_session() {
    for (width, index, arrow) in [
        (980., 0, egui::Key::ArrowDown),
        (1440., 1, egui::Key::ArrowRight),
    ] {
        let mut screen = Screen::new(width, 800., 20);
        screen.ctx.enable_accesskit();
        let before = screen.app.prefs.split;
        let selection = screen.app.preview_key;
        let press = |screen: &mut Screen, key| {
            for pressed in [true, false] {
                screen.frame(vec![Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }]);
            }
        };
        for _ in 0..50 {
            press(&mut screen, egui::Key::Tab);
            let tree = screen
                .frame(vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            if tree.nodes.iter().any(|(id, n)| {
                *id == tree.focus && n.label().is_some_and(|s| s.contains("arrows resize"))
            }) {
                break;
            }
        }
        press(&mut screen, arrow);
        assert!(screen.app.prefs.split[index] > before[index]);
        press(&mut screen, egui::Key::Home);
        assert_eq!(screen.app.prefs.split, before);
        assert_eq!(screen.app.preview_key, selection);
    }
}

#[test]
fn accessibility_sets_divider_position_in_both_layouts() {
    use egui::accesskit::{Action, ActionData, ActionRequest, Role};
    for width in [980., 1440.] {
        let mut screen = Screen::new(width, 800., 20);
        screen.ctx.enable_accesskit();
        let tree = screen
            .frame(vec![])
            .platform_output
            .accesskit_update
            .unwrap();
        let (id, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Slider)
            .unwrap();
        assert!(node.supports_action(Action::SetValue));
        let min = node.min_numeric_value().unwrap();
        let max = node.max_numeric_value().unwrap();
        let middle = (min + max) / 2.;
        for (value, expected) in [
            (max + 100., max),
            (middle, middle),
            (f64::NAN, middle),
            (min - 100., min),
        ] {
            screen.frame(vec![Event::AccessKitActionRequest(ActionRequest {
                action: Action::SetValue,
                target: *id,
                data: Some(ActionData::NumericValue(value)),
            })]);
            let tree = screen
                .frame(vec![])
                .platform_output
                .accesskit_update
                .unwrap();
            let (_, node) = tree.nodes.iter().find(|(key, _)| key == id).unwrap();
            assert!((node.numeric_value().unwrap() - expected).abs() < 0.1);
        }
    }
}
