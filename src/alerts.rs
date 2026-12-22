use crate::remote::Pane;
use std::{
    collections::{HashMap, HashSet},
    process::Command,
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Alerts {
    seen: HashMap<(u64, u64, u64), String>,
    last: Option<Instant>,
}

impl Alerts {
    pub fn update(&mut self, panes: &[Pane], muted: &HashSet<u64>, quiet: bool) -> bool {
        let mut changed = false;
        let mut current = HashMap::new();
        for pane in panes {
            let id = (pane.server, pane.started, pane.pane);
            current.insert(id, pane.event.clone());
            changed |= !muted.contains(&pane.session)
                && self.seen.get(&id).is_some_and(|old| old != &pane.event)
                && matches!(pane.state(), "waiting" | "done" | "error" | "idle");
        }
        self.seen = current;
        if quiet
            || !changed
            || self
                .last
                .is_some_and(|t| t.elapsed() < Duration::from_secs(10))
        {
            return false;
        }
        self.last = Some(Instant::now());
        true
    }
}

// No remote content in notification text.
pub fn notify() {
    std::thread::spawn(|| {
        if cfg!(target_os = "macos") {
            let _ = Command::new("osascript")
                .args([
                    "-e",
                    r#"display notification "Session status changed" with title "MuxRoost""#,
                ])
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
    fn muted_events_and_restart_do_not_replay() {
        let mut alerts = Alerts::default();
        let mut p = Pane {
            server: 9,
            started: 1,
            session: 1,
            window: 1,
            pane: 1,
            activity: 1,
            attached: false,
            title: "test".into(),
            command: "codex".into(),
            event: "working:1".into(),
        };
        let empty = HashSet::new();
        assert!(!alerts.update(&[p.clone()], &empty, false));
        p.event = "waiting:1".into();
        assert!(!alerts.update(&[p.clone()], &HashSet::from([1]), false));
        assert!(!alerts.update(&[p.clone()], &empty, false));
        p.event = "idle:1".into();
        assert!(alerts.update(&[p.clone(), p.clone()], &empty, false));
        p.event = "error:2".into();
        assert!(!alerts.update(&[p.clone()], &empty, false));
        alerts.last = None;
        p.started = 2;
        p.event = "done:3".into();
        assert!(!alerts.update(&[p], &empty, false));
    }
}
