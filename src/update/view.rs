// The update rows in Settings, and the dot that marks the Settings buttons.

use super::{Phase, Version};
use crate::{
    dashboard::primary,
    egui::{self, vec2, Response, Ui},
    theme::{MINT, RED},
    App,
};
use std::process::Stdio;

impl App {
    // Mini and an open terminal each take its place without closing it.
    pub(crate) fn settings_shown(&self) -> bool {
        self.settings
            && self.settings_section == crate::dashboard::SettingsSection::General
            && self.mini.is_none()
            && self.workspace.primary.is_none()
    }

    pub(crate) fn update_settings(&mut self, ui: &mut Ui) {
        // A question about a release that is no longer known is dropped.
        if self.updates.phase == Phase::Confirm && self.updates.latest.is_none() {
            self.updates.phase = Phase::Idle;
        }
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(
                &mut self.prefs.check_updates,
                "Check for updates automatically",
            );
            // A check must not replace the restart warning.
            let free = !self.updates.busy() && self.updates.phase != Phase::Confirm;
            if ui
                .add_enabled(free, egui::Button::new("Check now"))
                .clicked()
            {
                self.updates.check(&self.runtime, ui.ctx());
            }
        });
        let latest = self.updates.latest;
        match (self.updates.phase.clone(), latest) {
            (Phase::Idle, Some(version)) => self.available_update(ui, version),
            (Phase::Checking, _) => {
                ui.label("Checking for updates…");
            }
            (Phase::Current, _) => {
                ui.label("MuxRoost is up to date");
            }
            (Phase::Confirm, Some(_)) => self.confirm_update(ui),
            (Phase::Downloading, Some(version)) => {
                ui.label(format!("Downloading {version}…"));
            }
            (Phase::Installing, Some(version)) => {
                ui.label(format!("Installing {version}…"));
            }
            (Phase::Done, _) => {
                ui.label("Restarting…");
            }
            (Phase::Failed(why), _) => self.failed_update(ui, &why, true),
            (Phase::RestoredRestartRequired, _) => {
                self.failed_update(ui, &super::install::Error::Restored.to_string(), false)
            }
            (Phase::Stuck(why), _) => self.failed_update(ui, &why, false),
            _ => {}
        }
    }

    fn available_update(&mut self, ui: &mut Ui, version: Version) {
        let installable = self.updates.installed.is_some();
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{version} is available"));
            self.release_notes(ui, Some(version));
            if installable && ui.add(primary("Update and restart")).clicked() {
                self.updates.phase = Phase::Confirm;
            }
        });
        if !installable {
            ui.label(self.updates.not_installable());
        }
    }

    fn confirm_update(&mut self, ui: &mut Ui) {
        ui.label("Open terminals will detach. Their tmux sessions keep running.");
        ui.label(self.tabs_after_restart());
        ui.horizontal_wrapped(|ui| {
            if ui.add(primary("Restart and update")).clicked() {
                self.updates.start(&self.runtime, ui.ctx());
            }
            if ui.button("Cancel").clicked() {
                self.updates.phase = Phase::Idle;
            }
        });
    }

    // What the restart keeps, going by what `snapshot` is about to save.
    fn tabs_after_restart(&self) -> &'static str {
        const NONE: &str = "Your tabs will not be restored.";
        if !self.prefs.restore_tabs {
            return NONE;
        }
        let saved = self.snapshot().tabs;
        let mut open = self.workspace.order.iter();
        if open.all(|&key| saved.contains(&self.reference(key))) {
            "Your tabs will return after the restart."
        } else if saved.is_empty() {
            NONE
        } else {
            "Tabs on saved hosts and this computer's default connection will return after \
             the restart. Other tabs will not."
        }
    }

    fn failed_update(&mut self, ui: &mut Ui, why: &str, retry: bool) {
        ui.colored_label(RED, why);
        let latest = self.updates.latest;
        ui.horizontal_wrapped(|ui| {
            if let Some(version) = latest {
                ui.label(format!("{version} is available"));
            }
            // With no version known, this still leads to the releases.
            self.release_notes(ui, latest);
            if retry && ui.button("Try again").clicked() {
                // Back to the warning, never straight into an install.
                if latest.is_some() && self.updates.installed.is_some() {
                    self.updates.phase = Phase::Confirm;
                } else {
                    self.updates.check(&self.runtime, ui.ctx());
                }
            }
        });
    }

    fn release_notes(&mut self, ui: &mut Ui, version: Option<Version>) {
        if !ui.button("What's new").clicked() {
            return;
        }
        let page = self.updates.source.page(version);
        let (failed, ctx) = (self.page_errors.0.clone(), ui.ctx().clone());
        let launcher = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        self.runtime.spawn(async move {
            if !opened(launcher, &page).await {
                let _ = failed.send(());
                ctx.request_repaint();
            }
        });
    }

    // Marks a Settings button while an update waits there.
    pub(crate) fn settings_badge(&self, ui: &Ui, response: &Response) {
        if !self.updates.available() {
            return;
        }
        let at = response.rect.right_top() + vec2(-4., 4.);
        ui.painter().circle_filled(at, 3.5, MINT);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                response.enabled(),
                "Settings, update available",
            )
        });
    }
}

// Hands `page` to the desktop opener. Waiting for it leaves no zombie behind.
pub(crate) async fn opened(launcher: &str, page: &str) -> bool {
    tokio::process::Command::new(launcher)
        .arg(page)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .await
        .is_ok_and(|status| status.success())
}
