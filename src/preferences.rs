use crate::remote::Host;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub saved: Vec<Host>,
    pub pinned: bool,
    pub quiet: bool,
    pub interval: u64,
    pub font_size: f32,
    pub terminal: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            saved: vec![],
            pinned: false,
            quiet: true,
            interval: 3,
            font_size: 14.,
            terminal: crate::connect::default_terminal(),
        }
    }
}

impl Preferences {
    pub fn load(cc: &eframe::CreationContext<'_>) -> Self {
        let mut prefs: Self = cc
            .storage
            .and_then(|s| eframe::get_value(s, "prefs-v1"))
            .unwrap_or_default();
        prefs.interval = prefs.interval.clamp(2, 30);
        prefs.font_size = prefs.font_size.clamp(11., 24.);
        prefs
    }
    pub fn remember(&mut self, host: &Host) {
        self.forget(host);
        self.saved.push(host.clone());
    }
    pub fn forget(&mut self, host: &Host) {
        self.saved
            .retain(|h| h.alias != host.alias || h.socket != host.socket);
    }
}
