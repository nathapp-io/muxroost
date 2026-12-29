use super::egui::{Color32, Ui};
use crate::theme;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Info,
    Warning,
    Error,
}

// One message at a time. Every view shows it, so an action that fails inside
// a terminal or Mini is never silent.
#[derive(Default)]
pub(crate) struct Notice(Option<(Kind, String)>);

impl Notice {
    pub(crate) fn info(&mut self, text: impl Into<String>) {
        self.set(Kind::Info, text);
    }

    pub(crate) fn warn(&mut self, text: impl Into<String>) {
        self.set(Kind::Warning, text);
    }

    pub(crate) fn error(&mut self, text: impl Into<String>) {
        self.set(Kind::Error, text);
    }

    fn set(&mut self, kind: Kind, text: impl Into<String>) {
        let text = text.into();
        self.0 = (!text.is_empty()).then_some((kind, text));
    }

    pub(crate) fn clear(&mut self) {
        self.0 = None;
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    #[cfg(test)]
    pub(crate) fn kind(&self) -> Option<Kind> {
        self.0.as_ref().map(|(kind, _)| *kind)
    }

    #[cfg(test)]
    pub(crate) fn text(&self) -> &str {
        self.0.as_ref().map_or("", |(_, text)| text)
    }

    pub(crate) fn show(&mut self, ui: &mut Ui) {
        let Some((kind, text)) = &self.0 else { return };
        let (label, color): (_, Color32) = match kind {
            Kind::Info => ("", theme::MINT),
            Kind::Warning => ("", theme::GOLD),
            Kind::Error => ("Error · ", theme::RED),
        };
        let mut dismissed = false;
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color, format!("{label}{text}"));
            dismissed = ui.button("Dismiss").clicked();
        });
        if dismissed {
            self.clear();
        }
    }
}
