use crate::{
    dashboard::{tone, Scope},
    theme, App, Task,
};
use eframe::egui::{Button, RichText, Ui};

pub(crate) fn plural(count: usize, noun: &str) -> String {
    format!("{count} {noun}{}", if count == 1 { "" } else { "s" })
}

impl App {
    pub(crate) fn can_create(&self, id: usize) -> bool {
        let s = &self.servers[id];
        s.online() && !s.busy && s.creation.is_none()
    }

    // Say why the list is empty. An unreachable host must never read as
    // "all clear", so failures are listed whatever the filter.
    pub(crate) fn empty_state(&mut self, ui: &mut Ui) {
        let query = self.filter.trim().to_owned();
        let hosts: Vec<usize> = (0..self.servers.len())
            .filter(|id| self.scope.host().is_none_or(|host| host == *id))
            .collect();
        // Reconnecting keeps the status "Disconnected" until the first reply.
        let is_connecting = |id: usize| {
            let s = &self.servers[id];
            s.status == "Connecting" || (s.status == "Disconnected" && s.busy)
        };
        let connecting: Vec<String> = hosts
            .iter()
            .filter(|&&id| is_connecting(id))
            .map(|&id| self.prefs.host_label(&self.servers[id].host))
            .collect();
        let failed: Vec<usize> = hosts
            .iter()
            .copied()
            .filter(|&id| {
                let s = &self.servers[id];
                !s.online() && s.status != "Disconnected" && !is_connecting(id)
            })
            .collect();
        let online = hosts.iter().any(|&id| self.servers[id].online());
        let all_online = hosts.iter().all(|&id| self.servers[id].online());

        let (title, hint) = if !query.is_empty() {
            (format!("No sessions match “{query}”"), "")
        } else {
            match self.scope {
                Scope::Attention if all_online => ("Nothing needs attention".into(), ""),
                Scope::Attention if online => {
                    ("Nothing needs attention on connected hosts".into(), "")
                }
                Scope::Pinned if online => (
                    "No pinned sessions".into(),
                    "Choose the star beside a session to keep it here.",
                ),
                _ if online => (
                    "No tmux sessions yet".into(),
                    if hosts.iter().any(|&id| self.can_create(id)) {
                        "Choose New session to start one."
                    } else {
                        ""
                    },
                ),
                _ if !failed.is_empty() => (
                    "No sessions to show".into(),
                    "Sessions appear here when a host responds.",
                ),
                _ if !connecting.is_empty() => ("No sessions to show yet".into(), ""),
                Scope::Host(_) => (
                    "This host is disconnected".into(),
                    "Choose Reconnect to list its sessions.",
                ),
                _ => (
                    "No connected hosts".into(),
                    "Reconnect a host or choose a saved profile.",
                ),
            }
        };
        ui.add_space(8.);
        ui.label(RichText::new(title).size(16.).strong());
        if !hint.is_empty() {
            ui.colored_label(theme::DIM, hint);
        }
        if !connecting.is_empty() {
            ui.colored_label(
                theme::DIM,
                format!("Connecting to {}…", connecting.join(", ")),
            );
        }
        // The page for one host already shows its error and Retry above.
        if self.scope.host().is_none() {
            for id in failed {
                let s = &self.servers[id];
                let label = format!("{} · {}", self.prefs.host_label(&s.host), s.status);
                let color = tone(&s.status);
                let ready = !s.busy;
                let mut retry = false;
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(color, label);
                    retry = ui.add_enabled(ready, Button::new("Retry")).clicked();
                });
                if retry {
                    self.start(id, Task::Refresh, ui.ctx());
                }
            }
        }
        if self.scope.can_clear(&self.filter) && ui.button("Show all sessions").clicked() {
            self.home(None);
        }
    }
}
