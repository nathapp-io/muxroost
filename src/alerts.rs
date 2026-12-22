use crate::remote::Pane;
use std::collections::HashMap;
use std::process::Command;

#[derive(Default)]
pub struct Alerts {
    seen: HashMap<(u64, u64), String>,
}

impl Alerts {
    pub fn update(&mut self, panes: &[Pane]) -> bool {
        let mut notify = false;
        for p in panes {
            let id = (p.server, p.pane);
            if let Some(old) = self.seen.insert(id, p.event.clone()) {
                notify |= old != p.event && matches!(p.state(), "waiting" | "done" | "error");
            }
        }
        self.seen.retain(|key, _| panes.iter().any(|p| (p.server, p.pane) == *key));
        notify
    }
}

// Use fixed strings so a remote pane cannot inject notification text.
pub fn notify() {
    std::thread::spawn(|| {
        if cfg!(target_os = "macos") {
            let _ = Command::new("osascript")
                .args(["-e", r#"display notification "Session status changed" with title "MuxRoost""#])
                .status();
        } else {
            let _ = Command::new("notify-send")
                .args(["MuxRoost", "Session status changed"])
                .status();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deduplicate_linked_panes() {
        let mut alerts = Alerts::default();
        let mut pane = Pane {
            server: 1, session: 2, window: 3, pane: 4,
            title: "shell".into(), event: "working:1".into(),
        };
        assert!(!alerts.update(&[pane.clone()]));
        pane.event = "waiting:1".into();
        assert!(alerts.update(&[pane.clone(), pane.clone()]));
        assert!(!alerts.update(&[pane.clone()]));
        pane.event = "unknown:2".into();
        assert!(!alerts.update(&[pane]));
    }
}
