use crate::{
    preferences::SavedKey,
    remote::{Host, Pane},
    sessions::Key,
};

pub(crate) fn startup(local: bool, configured: bool, saved: bool, reconnect: bool) -> bool {
    local || configured || (saved && reconnect)
}

pub(crate) fn matches_session(saved: &SavedKey, host: &Host, p: &Pane) -> bool {
    &saved.host == host
        && saved.pid == p.server
        && saved.started == p.started
        && saved.session == p.session
}

pub(crate) fn creation_lock(requested: bool, returned: Option<Key>, candidate: Key) -> bool {
    requested && (returned.is_none() || returned == Some(candidate))
}

pub(crate) fn created_key(host: usize, output: &str) -> Option<Key> {
    let (pid, rest) = output.trim().split_once(':')?;
    let (started, session) = rest.split_once(":$")?;
    Some(Key {
        host,
        pid: pid.parse().ok()?,
        started: started.parse().ok()?,
        session: session.parse().ok()?,
    })
}

pub(crate) fn allowed(confirmed: Option<Key>, live: Key, protected: bool, online: bool) -> bool {
    confirmed == Some(live) && !protected && online
}

#[derive(Clone, Copy)]
pub(crate) struct Confirmation {
    pub key: Key,
    pub epoch: u64,
}

impl Confirmation {
    pub(crate) fn confirm(self, affirmative: bool, epoch: u64) -> Option<Key> {
        (affirmative && self.epoch == epoch).then_some(self.key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preferences::Preferences;

    #[test]
    fn restore_policy() {
        let prefs: Preferences = toml::from_str("quiet = false").unwrap();
        assert!(prefs.restore_tabs && !prefs.reconnect && !prefs.protect_new && !prefs.quiet);
        assert!(!startup(false, false, true, false));
        assert!(!startup(false, false, false, true));
        assert!(startup(false, true, false, false));
        assert!(startup(false, false, true, true));
        assert!(startup(true, false, false, false));
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        let saved = SavedKey {
            host: host.clone(),
            pid: 3,
            started: 7,
            session: 2,
        };
        let mut p = Pane {
            server: 3,
            started: 7,
            session: 2,
            window: 4,
            pane: 5,
            title: String::new(),
            command: String::new(),
            activity: 0,
            attached: false,
            work: Default::default(),
            event: String::new(),
        };
        assert!(matches_session(&saved, &host, &p));
        let other = Host {
            tmux_path: Some("/usr/bin/tmux".into()),
            ..host.clone()
        };
        assert!(!matches_session(&saved, &other, &p));
        p.started += 1;
        assert!(!matches_session(&saved, &host, &p));
    }

    fn fixture() -> SavedKey {
        SavedKey {
            host: Host {
                alias: "fixture.invalid".into(),
                port: None,
                socket: Some("fixture-restore".into()),
                tmux_path: None,
            },
            pid: 3,
            started: 7,
            session: 2,
        }
    }

    #[test]
    fn offline_records_require_trust_and_locks_are_independent() {
        let saved = fixture();
        let mut prefs = Preferences::default();
        prefs.remember(&saved.host);
        prefs.restore_tabs = false;
        prefs.tabs.push(saved.clone());
        prefs.locks.push(saved.clone());
        let mut app = crate::App::empty(prefs, vec![], String::new());
        app.startup(vec![]);
        assert!(app.servers.is_empty());
        assert!(app.snapshot().tabs.is_empty());
        assert!(app.snapshot().locks == [saved.clone()]);

        app.add(saved.host.clone(), false);
        let key = saved.key(0);
        let pane = Pane {
            server: 3,
            started: 7,
            session: 2,
            window: 4,
            pane: 5,
            title: "private".into(),
            command: "private".into(),
            activity: 0,
            attached: false,
            work: Default::default(),
            event: String::new(),
        };
        let ctx = eframe::egui::Context::default();
        for rows in [Err("SSH timed out".into()), Ok(vec![pane])] {
            app.tx
                .send(crate::Reply {
                    id: 0,
                    generation: app.servers[0].generation,
                    rows,
                    message: None,
                    created: None,
                })
                .unwrap();
            app.sync(&ctx);
            assert!(app.servers[0].pending.is_none());
            assert!(app.snapshot().locks == [saved.clone()]);
        }
        assert!(app.workspace.protected.contains(&key));
        assert!(app.tabs.is_empty() && app.workspace.focus.is_none());
        app.workspace.protected.remove(&key);
        assert!(app.snapshot().locks.is_empty());
    }

    #[test]
    fn saved_order_detach_forget_and_profile_replacement() {
        let saved = fixture();
        let second = SavedKey {
            session: 8,
            ..saved.clone()
        };
        let mut prefs = Preferences {
            reconnect: true,
            ..Default::default()
        };
        prefs.remember(&saved.host);
        prefs.tabs = vec![saved.clone(), second.clone()];
        prefs.locks.push(saved.clone());
        let mut app = crate::App::empty(prefs, vec![], String::new());
        app.startup(vec![saved.host.clone()]);
        assert_eq!(app.servers.len(), 1);
        assert!(app.tabs.is_empty() && app.workspace.order.is_empty());
        app.workspace.open(second.key(0));
        app.workspace.open(saved.key(0));
        assert!(app.snapshot().tabs == [saved.clone(), second.clone()]);
        app.detach(saved.key(0));
        assert!(app.snapshot().tabs == [second.clone()]);
        let mut replaced = app.snapshot();
        replaced.remember(&Host {
            tmux_path: Some("/usr/bin/tmux".into()),
            ..saved.host.clone()
        });
        assert!(replaced.tabs.is_empty() && replaced.locks.is_empty());
        app.workspace.protected.insert(saved.key(0));
        app.forget(&saved.host);
        app.prefs.remember(&saved.host);
        assert!(app.snapshot().tabs.is_empty() && app.snapshot().locks.is_empty());
    }

    #[test]
    fn unsaved_custom_references_cannot_authorize_startup() {
        let mut prefs = Preferences {
            reconnect: true,
            ..Default::default()
        };
        prefs.tabs.push(fixture());
        prefs.locks.push(fixture());
        let mut app = crate::App::empty(prefs, vec![], String::new());
        app.startup(vec![]);
        assert!(app.servers.is_empty());
        app.add(fixture().host, false);
        app.workspace.open(fixture().key(0));
        app.workspace.protected.insert(fixture().key(0));
        assert!(app.snapshot().tabs.is_empty() && app.snapshot().locks.is_empty());
    }

    #[test]
    fn creation_safety() {
        let a = Key {
            host: 0,
            pid: 1,
            started: 2,
            session: 3,
        };
        let b = Key { session: 4, ..a };
        assert!(creation_lock(true, Some(a), a));
        assert!(!creation_lock(true, Some(a), b));
        assert!(creation_lock(true, None, b));
        assert!(!creation_lock(false, None, a));
        assert_eq!(created_key(0, "1:2:$3\n"), Some(a));
        assert_eq!(created_key(0, "1:2:3"), None);
        assert_eq!(created_key(0, "1:2:$3\n1:2:$4"), None);
    }

    #[test]
    fn kill_authorization() {
        let a = Key {
            host: 1,
            pid: 2,
            started: 3,
            session: 4,
        };
        assert!(!allowed(None, a, false, true));
        assert!(!allowed(Some(a), a, true, true));
        assert!(!allowed(Some(a), a, false, false));
        assert!(!allowed(Some(a), Key { started: 5, ..a }, false, true));
        assert!(allowed(Some(a), a, false, true));
    }

    #[test]
    fn cancel_and_reconnect_reject_confirmation() {
        let key = Key {
            host: 1,
            pid: 2,
            started: 3,
            session: 4,
        };
        let request = Confirmation { key, epoch: 7 };
        assert_eq!(request.confirm(false, 7), None);
        assert_eq!(request.confirm(true, 8), None);
        assert_eq!(request.confirm(true, 7), Some(key));
    }
}
