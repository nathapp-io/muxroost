use crate::{remote::Pane, Server};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(crate) struct Key {
    pub host: usize,
    pub pid: u64,
    pub started: u64,
    pub session: u64,
}

impl Key {
    pub(crate) fn of(host: usize, p: &Pane) -> Self {
        Self {
            host,
            pid: p.server,
            started: p.started,
            session: p.session,
        }
    }
}

pub(crate) type Row = std::rc::Rc<Session>;

pub(crate) struct Session {
    indices: Vec<usize>,
    pub key: Key,
    pub panes: Vec<Pane>,
    pub pinned: bool,
    pub needs: bool,
    pub state: String,
}

impl Session {
    // Every session is created from at least one pane.
    pub(crate) fn representative(&self) -> &Pane {
        self.panes
            .iter()
            .find(|p| p.state() == self.state)
            .unwrap_or(&self.panes[0])
    }
}

pub(crate) fn priority(state: &str) -> u8 {
    match state {
        "error" => 6,
        "waiting" => 5,
        "working" => 4,
        "background" => 3,
        "done" => 2,
        "idle" => 1,
        _ => 0,
    }
}

pub(crate) fn activity(server: &Server, key: Key) -> &'static str {
    match server.history.get(&key) {
        Some(samples) if samples.iter().rev().take(2).any(|changed| *changed) => "active",
        Some(samples) if !samples.is_empty() => "quiet",
        _ => "watching",
    }
}

// Sharing immutable rows lets a frame keep its selection while a menu
// changes the next view. Check original indices to preserve pane order.
#[derive(Default)]
pub(crate) struct Inventory {
    pub rows: Vec<Row>,
    pub unique: usize,
    pub attention: usize,
    len: usize,
    muted: HashSet<u64>,
    favorites: HashSet<u64>,
}

impl Inventory {
    fn matches(&self, host: usize, server: &Server) -> bool {
        self.len == server.panes.len()
            && self.muted == server.muted
            && self.favorites == server.favorites
            && self.rows.iter().all(|row| {
                row.key.host == host
                    && row
                        .indices
                        .iter()
                        .zip(&row.panes)
                        .all(|(&i, pane)| server.panes.get(i) == Some(pane))
            })
    }
}

pub(crate) fn inventory(host: usize, server: &Server) -> std::rc::Rc<Inventory> {
    let mut cached = server.inventory.borrow_mut();
    if let Some(view) = cached.as_ref().filter(|v| v.matches(host, server)) {
        return view.clone();
    }
    let mut groups = HashMap::<Key, Session>::new();
    for (index, pane) in server.panes.iter().enumerate() {
        let key = Key::of(host, pane);
        let row = groups.entry(key).or_insert_with(|| Session {
            indices: Vec::new(),
            key,
            panes: Vec::new(),
            pinned: server.favorites.contains(&key.session),
            needs: false,
            state: activity(server, key).into(),
        });
        if priority(pane.state()) > priority(&row.state) {
            row.state = pane.state().into();
        }
        row.indices.push(index);
        row.panes.push(pane.clone());
    }
    let mut rows: Vec<Row> = groups
        .into_values()
        .map(|mut row| {
            row.needs = matches!(row.state.as_str(), "error" | "waiting")
                && !server.muted.contains(&row.key.session);
            Row::new(row)
        })
        .collect();
    rows.sort_by_key(|row| (!row.pinned, row.key.session, row.key.pid, row.key.started));
    let view = std::rc::Rc::new(Inventory {
        unique: unique_panes(&rows),
        attention: rows.iter().filter(|r| r.needs).count(),
        rows,
        len: server.panes.len(),
        muted: server.muted.clone(),
        favorites: server.favorites.clone(),
    });
    *cached = Some(view.clone());
    view
}

pub(crate) fn rows(host: usize, server: &Server, query: &str) -> Vec<Row> {
    let view = inventory(host, server);
    let query = query.to_lowercase();
    if query.is_empty() || server.host.label().to_lowercase().contains(&query) {
        return view.rows.clone();
    }
    view.rows
        .iter()
        .filter(|row| {
            row.state.contains(&query)
                || row.panes.iter().any(|pane| {
                    [
                        pane.title.as_str(),
                        pane.command.as_str(),
                        pane.agent(),
                        pane.state(),
                    ]
                    .iter()
                    .any(|value| value.to_lowercase().contains(&query))
                        || format!("%{}", pane.pane).contains(&query)
                })
        })
        .cloned()
        .collect()
}

pub(crate) fn work_counts(rows: &[Row]) -> crate::remote::Work {
    let mut total = crate::remote::Work::default();
    let mut seen = HashSet::new();
    for row in rows {
        for pane in &row.panes {
            if pane.work != Default::default()
                && seen.insert((row.key.host, pane.server, pane.started, pane.pane))
            {
                total.add(pane.work);
            }
        }
    }
    total
}

pub(crate) fn unique_panes(rows: &[Row]) -> usize {
    rows.iter()
        .flat_map(|row| {
            row.panes
                .iter()
                .map(move |pane| (row.key.host, pane.server, pane.started, pane.pane))
        })
        .collect::<HashSet<_>>()
        .len()
}

pub(crate) fn update_history(
    host: usize,
    old: &[Pane],
    current: &[Pane],
    history: &mut HashMap<Key, VecDeque<bool>>,
) {
    let previous: HashMap<_, _> = old
        .iter()
        .map(|pane| ((Key::of(host, pane), pane.window), pane.activity))
        .collect();
    let previous_keys: HashSet<_> = old.iter().map(|pane| Key::of(host, pane)).collect();
    let mut changes = HashMap::<Key, bool>::new();
    for pane in current {
        let key = Key::of(host, pane);
        let changed = previous
            .get(&(key, pane.window))
            .is_some_and(|activity| *activity != pane.activity);
        *changes.entry(key).or_default() |= changed;
    }
    history.retain(|key, _| changes.contains_key(key));
    for (key, changed) in changes {
        let samples = history.entry(key).or_default();
        if previous_keys.contains(&key) {
            if samples.len() == 32 {
                samples.pop_front();
            }
            samples.push_back(changed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::remote::Host;

    fn server(socket: &str) -> Server {
        Server::new(Host {
            alias: ":local".into(),
            port: None,
            socket: Some(socket.into()),
            tmux_path: None,
        })
    }

    fn pane() -> Pane {
        Pane {
            server: 7,
            started: 8,
            session: 1,
            window: 3,
            pane: 4,
            activity: 10,
            attached: false,
            title: "API".into(),
            command: "bash".into(),
            work: Default::default(),
            event: "waiting:a".into(),
        }
    }

    #[test]
    fn elapsed_tracks_continuous_session_state() {
        let mut s = server("timers");
        let mut p = pane();
        let key = Key::of(0, &p);
        s.receive(vec![p.clone()], true);
        let earlier = std::time::Instant::now() - std::time::Duration::from_secs(30);
        s.timers.get_mut(&key).unwrap().1 = earlier;
        p.activity += 1;
        s.receive(vec![p.clone()], true);
        assert_eq!(s.timers[&key].1, earlier);
        p.event = "working:b".into();
        s.receive(vec![p.clone()], true);
        assert!(s.timers[&key].1 > earlier);
        p.started += 1;
        s.receive(vec![p], true);
        assert!(!s.timers.contains_key(&key));
        s.receive(vec![], true);
        assert!(s.timers.is_empty());
    }

    #[test]
    fn linked_panes_contribute_background_counts_once() {
        let mut s = server("linked");
        let mut p = pane();
        p.event = "background:nax-auto".into();
        p.work.agents = 2;
        p.work.shells = 1;
        s.receive(vec![p.clone(), Pane { session: 2, ..p }], true);
        let sessions = rows(0, &s, "");
        assert!(sessions.iter().all(|row| row.state == "background"));
        assert_eq!(work_counts(&sessions).label(), "2 subagents · 1 shell");
    }

    #[test]
    fn grouped_inventory_is_shared_until_inputs_change() {
        let mut s = server("cache");
        s.receive(vec![pane()], true);
        let old = inventory(0, &s);
        assert!(std::rc::Rc::ptr_eq(&old.rows[0], &rows(0, &s, "api")[0]));
        s.muted.insert(1);
        assert!(!std::rc::Rc::ptr_eq(&old, &inventory(0, &s)));
        let before = inventory(0, &s);
        s.receive(vec![pane()], true);
        assert!(!std::rc::Rc::ptr_eq(&before, &inventory(0, &s)));
    }

    #[test]
    fn inventory_identity() {
        let mut s = server("one");
        let p = pane();
        s.receive(
            vec![
                p.clone(),
                Pane {
                    session: 2,
                    ..p.clone()
                },
            ],
            true,
        );
        let r = rows(0, &s, "api");
        assert_eq!((r.len(), unique_panes(&r)), (2, 1));
        assert_ne!(Key::of(0, &p), Key::of(1, &p));
        assert!(r[0].needs);
        s.muted.insert(1);
        assert!(!rows(0, &s, "bash")[0].needs);
        assert!(rows(0, &s, "absent").is_empty());

        let mut second = server("two");
        second.receive(vec![p], true);
        let mut both = rows(0, &s, "");
        both.extend(rows(1, &second, ""));
        assert_eq!(unique_panes(&both), 2);
        assert!(rows(1, &second, "one").is_empty());
    }

    #[test]
    fn group_search_preserves_panes_and_status() {
        let mut s = server("one");
        s.receive(
            vec![
                pane(),
                Pane {
                    pane: 5,
                    event: "error:b".into(),
                    command: "codex".into(),
                    ..pane()
                },
                Pane {
                    session: 2,
                    event: "done:c".into(),
                    ..pane()
                },
            ],
            true,
        );
        s.favorites.insert(2);
        assert_eq!(rows(0, &s, "")[0].key.session, 2);
        for query in ["%5", "CODEX", "ERROR"] {
            let matches = rows(0, &s, query);
            assert_eq!(matches.len(), 1);
            assert_eq!(matches[0].panes.len(), 2);
            assert_eq!(matches[0].state, "error");
            assert!(matches[0].needs);
        }
    }

    #[test]
    fn activity_is_evidence_only_and_explicit_events_win() {
        let mut s = server("one");
        let mut p = Pane {
            event: String::new(),
            ..pane()
        };
        s.receive(vec![p.clone()], true);
        assert_eq!(rows(0, &s, "")[0].state, "watching");
        p.activity += 1;
        s.receive(vec![p.clone()], true);
        assert!(!rows(0, &s, "active")[0].needs);
        p.event = "waiting:prompt".into();
        s.receive(vec![p.clone()], true);
        assert_eq!(rows(0, &s, "")[0].state, "waiting");
        p.started += 1;
        p.event.clear();
        s.receive(vec![p], true);
        assert_eq!(rows(0, &s, "")[0].state, "watching");
    }

    #[test]
    fn activity_history_is_bounded_and_identity_scoped() {
        let mut s = server("one");
        let mut p = Pane {
            event: String::new(),
            ..pane()
        };
        let key = Key::of(0, &p);
        s.receive(vec![p.clone()], true);
        assert!(s.history[&key].is_empty());
        for _ in 0..40 {
            p.activity += 1;
            s.receive(vec![p.clone()], true);
        }
        assert_eq!(s.history[&key].len(), 32);
        assert!(s.history[&key].iter().all(|changed| *changed));
        s.receive(vec![p.clone()], true);
        assert_eq!(s.history[&key].back(), Some(&false));
        assert_eq!(rows(0, &s, "")[0].state, "active");
        s.receive(vec![p.clone()], true);
        assert_eq!(rows(0, &s, "")[0].state, "quiet");
        p.started += 1;
        s.receive(vec![p.clone()], true);
        assert!(!s.history.contains_key(&key));
        assert!(s.history[&Key::of(0, &p)].is_empty());
        s.receive(vec![], true);
        assert!(s.history.is_empty());
        s.receive(vec![p], true);
        s.reset();
        assert!(s.history.is_empty());
    }
}
