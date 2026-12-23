use crate::sessions::Key;

#[derive(Default)]
pub(crate) struct Workspace {
    pub protected: std::collections::HashSet<Key>,
    // Forgetting does not close clients or weaken runtime protection.
    pub forgotten_tabs: std::collections::HashSet<Key>,
    pub forgotten_locks: std::collections::HashSet<Key>,
    pub order: Vec<Key>,
    pub primary: Option<Key>,
    pub secondary: Option<Key>,
    pub focus: Option<Key>,
}

impl Workspace {
    pub(crate) fn remember(&mut self, key: Key) {
        if !self.order.contains(&key) {
            self.order.push(key);
        }
    }

    pub(crate) fn open(&mut self, key: Key) {
        self.remember(key);
        self.primary = Some(key);
        self.secondary = None;
        self.focus = Some(key);
    }

    pub(crate) fn split(&mut self, key: Key) {
        if self.primary.is_none() {
            self.open(key);
        } else if self.primary != Some(key) {
            self.remember(key);
            self.secondary = Some(key);
            self.focus = Some(key);
        }
    }

    pub(crate) fn input_target(&self, before: Option<Key>, blocked: bool) -> Option<Key> {
        self.focus.filter(|key| {
            !blocked
                && Some(*key) == before
                && (Some(*key) == self.primary || Some(*key) == self.secondary)
        })
    }

    pub(crate) fn detach(&mut self, key: Key) {
        self.forgotten_tabs.remove(&key);
        self.order.retain(|item| *item != key);
        if self.primary == Some(key) {
            self.primary = self.secondary.take().or_else(|| self.order.last().copied());
            self.focus = self.primary;
        } else if self.secondary == Some(key) {
            self.secondary = None;
            self.focus = self.primary;
        }
    }

    pub(crate) fn dashboard(&mut self) {
        self.primary = None;
        self.secondary = None;
        self.focus = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_identity() {
        let a = Key {
            host: 0,
            pid: 2,
            started: 3,
            session: 4,
        };
        let b = Key { host: 1, ..a };
        let mut w = Workspace::default();
        for k in [a, b, b] {
            w.open(k);
        }
        assert_eq!(w.order, vec![a, b]);
        w.protected.insert(a);
        w.detach(a);
        assert!(w.protected.contains(&a));
        assert_eq!(w.primary, Some(b));
        w.dashboard();
        assert_eq!(w.primary, None);
        assert_eq!(w.order, vec![b]);
    }

    #[test]
    fn detach_preserves_other_focus_and_dashboard() {
        let a = Key {
            host: 0,
            pid: 2,
            started: 3,
            session: 4,
        };
        let b = Key { started: 5, ..a };
        let c = Key { host: 1, ..a };
        let mut w = Workspace::default();
        for k in [a, b, c, a] {
            w.open(k);
        }
        assert_eq!(w.order, vec![a, b, c]);
        w.detach(b);
        assert_eq!(w.primary, Some(a));
        w.detach(a);
        assert_eq!(w.primary, Some(c));
        w.open(b);
        w.dashboard();
        w.detach(b);
        assert_eq!(w.primary, None);
        assert_eq!(w.order, vec![c]);
    }

    #[test]
    fn split_input() {
        let a = Key {
            host: 0,
            pid: 1,
            started: 2,
            session: 3,
        };
        let b = Key { session: 4, ..a };
        let mut w = Workspace::default();
        w.open(a);
        w.split(a);
        assert_eq!(w.secondary, None);
        w.split(b);
        assert_eq!(w.input_target(Some(a), false), None);
        assert_eq!(w.input_target(Some(b), true), None);
        assert_eq!(w.input_target(Some(b), false), Some(b));
        w.detach(a);
        assert_eq!((w.primary, w.secondary, w.focus), (Some(b), None, Some(b)));
    }

    #[test]
    fn split_reuses_tabs_and_preserves_hidden_clients() {
        let a = Key {
            host: 0,
            pid: 1,
            started: 2,
            session: 3,
        };
        let b = Key { host: 1, ..a };
        let c = Key { session: 4, ..a };
        let mut w = Workspace::default();
        w.open(a);
        w.split(b);
        w.open(a);
        assert_eq!((w.secondary, w.focus), (None, Some(a)));
        w.split(c);
        w.split(b);
        assert_eq!(w.order, vec![a, b, c]);
        w.detach(b);
        assert_eq!((w.primary, w.secondary, w.focus), (Some(a), None, Some(a)));
        w.split(c);
        w.dashboard();
        assert_eq!((w.primary, w.secondary, w.focus), (None, None, None));
        assert_eq!(w.order, vec![a, c]);
    }
}
