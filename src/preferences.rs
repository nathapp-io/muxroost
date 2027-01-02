use crate::{remote::Host, sessions::Key};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct SavedKey {
    pub host: Host,
    pub pid: u64,
    pub started: u64,
    pub session: u64,
}

impl SavedKey {
    pub(crate) fn key(&self, host: usize) -> crate::sessions::Key {
        crate::sessions::Key {
            host,
            pid: self.pid,
            started: self.started,
            session: self.session,
        }
    }
}

// The server slot can change across restarts. Bind numeric identities to
// the trusted profile once and reconstruct slot keys only after connection.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub(crate) struct Identity {
    pid: u64,
    started: u64,
    session: u64,
}

impl From<Key> for Identity {
    fn from(key: Key) -> Self {
        Self {
            pid: key.pid,
            started: key.started,
            session: key.session,
        }
    }
}

impl Identity {
    pub(crate) fn key(self, host: usize) -> Key {
        Key {
            host,
            pid: self.pid,
            started: self.started,
            session: self.session,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct SavedCreation {
    pub host: Host,
    pub before: Vec<Identity>,
    pub returned: Option<Identity>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub saved: Vec<Host>,
    pub(crate) groups: BTreeMap<String, String>,
    pub(crate) display_names: BTreeMap<String, String>,
    pub restore_tabs: bool,
    pub reconnect: bool,
    pub tabs: Vec<SavedKey>,
    pub locks: Vec<SavedKey>,
    pub pins: Vec<SavedKey>,
    pub mutes: Vec<SavedKey>,
    pub creations: Vec<SavedCreation>,
    pub pinned: bool,
    pub expanded_on_launch: Option<([f32; 2], bool)>,
    #[serde(alias = "shift_tab")]
    pub cycle_tabs: bool,
    pub mini_dense: bool,
    pub mini_height: Option<f32>,
    pub mini_opacity: u8,
    pub quiet: bool,
    pub notifications: crate::alerts::Policy,
    pub shortcuts: [char; 3],
    pub global_shortcuts: bool,
    pub tray: bool,
    pub check_updates: bool,
    pub protect_new: bool,
    pub interval: u64,
    pub font_size: f32,
    // Share of the dashboard given to the list, stacked and side by side.
    pub split: [f32; 2],
    pub terminal: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            saved: vec![],
            groups: BTreeMap::new(),
            display_names: BTreeMap::new(),
            restore_tabs: true,
            reconnect: false,
            tabs: vec![],
            locks: vec![],
            pins: vec![],
            mutes: vec![],
            creations: vec![],
            pinned: false,
            expanded_on_launch: None,
            cycle_tabs: true,
            mini_dense: false,
            mini_height: None,
            mini_opacity: 85,
            quiet: true,
            notifications: Default::default(),
            shortcuts: ['M', 'P', 'B'],
            global_shortcuts: false,
            tray: true,
            check_updates: true,
            protect_new: false,
            interval: 3,
            font_size: 14.,
            split: [0.38, 0.45],
            terminal: crate::connect::default_terminal(),
        }
    }
}

impl Preferences {
    // Use the same identity as Host::same_destination. Changing the tmux path
    // keeps the name and group without authorizing the new executable for startup.
    fn profile_key(host: &Host) -> String {
        format!(
            "{} / {}",
            host.endpoint(),
            host.socket.as_deref().unwrap_or("default")
        )
    }

    pub(crate) fn display_name(&self, host: &Host) -> Option<&str> {
        self.display_names
            .get(&Self::profile_key(host))
            .map(String::as_str)
    }

    // Desktop alerts can appear on a lock screen. Never fall back to an SSH
    // endpoint, port or socket path when a profile has no display name.
    pub(crate) fn notification_host(&self, host: &Host, slot: usize) -> String {
        match self.display_name(host) {
            Some(name) => name.to_owned(),
            None if host.local() => "This computer".into(),
            None => format!("Host {}", slot + 1),
        }
    }

    pub(crate) fn host_label(&self, host: &Host) -> String {
        self.display_name(host)
            .map_or_else(|| host.label(), str::to_owned)
    }

    pub(crate) fn set_display_name(&mut self, host: &Host, name: &str) {
        if !self.saved.contains(host) {
            return;
        }
        let key = Self::profile_key(host);
        let name = name.trim();
        if name.is_empty() {
            self.display_names.remove(&key);
        } else {
            self.display_names.insert(key, name.into());
        }
    }

    pub(crate) fn group(&self, host: &Host) -> &str {
        self.groups
            .get(&Self::profile_key(host))
            .map_or("", String::as_str)
    }

    pub(crate) fn set_group(&mut self, host: &Host, name: String) {
        if !self.saved.contains(host) {
            return;
        }
        let key = Self::profile_key(host);
        if name.is_empty() {
            self.groups.remove(&key);
        } else {
            self.groups.insert(key, name);
        }
    }

    pub(crate) fn grouped_saved(&self) -> BTreeMap<&str, Vec<&Host>> {
        let mut groups = BTreeMap::new();
        for host in &self.saved {
            groups
                .entry(self.group(host).trim())
                .or_insert_with(Vec::new)
                .push(host);
        }
        groups
    }

    pub fn load(cc: &eframe::CreationContext<'_>) -> Self {
        let mut prefs: Self = cc
            .storage
            .and_then(|s| eframe::get_value(s, "prefs-v1"))
            .unwrap_or_default();
        prefs.normalize();
        prefs
    }

    #[cfg(test)]
    pub(crate) fn normalized(mut self) -> Self {
        self.normalize();
        self
    }

    fn normalize(&mut self) {
        for (i, key) in self.shortcuts.iter().enumerate() {
            if !key.is_ascii_uppercase() || self.shortcuts[..i].contains(key) {
                self.shortcuts = Self::default().shortcuts;
                break;
            }
        }
        self.mini_opacity = self.mini_opacity.clamp(60, 100);
        self.interval = self.interval.clamp(2, 30);
        self.font_size = if self.font_size.is_finite() {
            self.font_size.clamp(11., 24.)
        } else {
            Self::default().font_size
        };
        for (split, default) in self.split.iter_mut().zip(Self::default().split) {
            *split = if split.is_finite() {
                split.clamp(0.1, 0.9)
            } else {
                default
            };
        }
        self.notifications.cooldown = self.notifications.cooldown.clamp(1, 300);
        if self.terminal.trim().is_empty() {
            self.terminal = crate::connect::default_terminal();
        }
    }

    pub(crate) fn terminal_executable<'a>(&'a self, launch: Option<&'a str>) -> &'a str {
        launch.unwrap_or(&self.terminal)
    }
    pub(crate) fn trusted(&self, host: &Host) -> bool {
        (host.local() && host.socket.is_none() && host.tmux_path.is_none())
            || self.saved.contains(host)
    }

    // Never persist a temporary executable or infer an SSH connection grant.
    pub(crate) fn protection_host(&self, host: &Host) -> Option<Host> {
        if self.trusted(host) {
            return Some(host.clone());
        }
        self.saved
            .iter()
            .find(|h| h.same_destination(host))
            .cloned()
            .or_else(|| {
                let local = Host {
                    alias: ":local".into(),
                    port: None,
                    socket: None,
                    tmux_path: None,
                };
                local.same_destination(host).then_some(local)
            })
    }

    // Keep only records for hosts that may still persist state.
    pub(crate) fn allowed_records(&self, records: Vec<SavedKey>) -> Vec<SavedKey> {
        records
            .into_iter()
            .filter_map(|mut r| {
                r.host = self.protection_host(&r.host)?;
                Some(r)
            })
            .collect()
    }

    pub(crate) fn remember_host(&mut self, host: &Host) {
        // A saved replacement must not discard locks still awaiting inventory.
        for saved in self
            .locks
            .iter_mut()
            .chain(&mut self.pins)
            .chain(&mut self.mutes)
        {
            if host.same_destination(&saved.host) {
                saved.host = host.clone();
            }
        }
        self.remember(host);
    }

    pub fn remember(&mut self, host: &Host) {
        let replaced = |h: &Host| h.same_destination(host) && h != host;
        self.saved.retain(|h| !replaced(h));
        self.tabs.retain(|r| !replaced(&r.host));
        self.locks.retain(|r| !replaced(&r.host));
        self.pins.retain(|r| !replaced(&r.host));
        self.mutes.retain(|r| !replaced(&r.host));
        if self.saved.contains(host) {
            return;
        }
        self.saved.push(host.clone());
    }
    pub fn forget(&mut self, host: &Host) {
        if self.saved.contains(host) {
            self.groups.remove(&Self::profile_key(host));
            self.display_names.remove(&Self::profile_key(host));
        }
        self.saved.retain(|h| h != host);
        self.tabs.retain(|r| &r.host != host);
        self.locks.retain(|r| &r.host != host);
        self.pins.retain(|r| &r.host != host);
        self.mutes.retain(|r| &r.host != host);
        self.creations.retain(|r| &r.host != host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_settings_respect_editor_limits() {
        let mut prefs = Preferences {
            interval: 0,
            font_size: f32::NAN,
            terminal: " ".into(),
            mini_opacity: 101,
            shortcuts: ['F', 'F', 'B'],
            ..Default::default()
        };
        prefs.notifications.cooldown = 999;
        prefs.normalize();
        assert_eq!(prefs.interval, 2);
        assert_eq!(prefs.font_size, 14.);
        assert_eq!(prefs.terminal, crate::connect::default_terminal());
        assert_eq!(prefs.mini_opacity, 100);
        assert_eq!(prefs.shortcuts, Preferences::default().shortcuts);
        assert_eq!(prefs.notifications.cooldown, 300);
    }

    #[test]
    fn existing_users_get_update_checks() {
        let prefs: Preferences = toml::from_str("quiet = false").unwrap();
        assert!(prefs.check_updates);
    }

    #[test]
    fn saved_groups_are_opt_in_and_scoped_to_destination() {
        let mut prefs: Preferences = toml::from_str("saved = []").unwrap();
        let mut host = Host {
            alias: "dev".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        prefs.set_group(&host, "private".into());
        assert!(prefs.groups.is_empty());
        prefs.remember(&host);
        prefs.set_group(&host, "Build".into());
        let other = Host {
            socket: Some("two".into()),
            ..host.clone()
        };
        prefs.remember(&other);
        host.tmux_path = Some("/usr/local/bin/tmux".into());
        prefs.remember_host(&host);
        let mut restored: Preferences = toml::from_str(&toml::to_string(&prefs).unwrap()).unwrap();
        assert!(!restored.reconnect);
        assert_eq!(restored.grouped_saved().len(), 2);
        assert_eq!(restored.group(&host), "Build");
        restored.set_group(&other, "Build ".into());
        assert_eq!(restored.grouped_saved()["Build"].len(), 2);
        restored.set_group(&other, String::new());
        restored.forget(&host);
        assert!(restored.groups.is_empty());
        assert_eq!(restored.saved.len(), 1);
    }
}
