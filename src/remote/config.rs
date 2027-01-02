use super::Host;
use serde::Deserialize;

#[derive(Default)]
pub struct Config {
    pub terminal: Option<String>,
    pub hosts: Vec<Host>,
}

impl Config {
    pub fn read(path: &std::path::Path) -> Result<Self, String> {
        let source = std::fs::read_to_string(path).map_err(|error| match error.kind() {
            std::io::ErrorKind::NotFound => "Configuration file not found. Check the path passed at launch.",
            std::io::ErrorKind::PermissionDenied => "Cannot read the configuration file. Check its permissions.",
            std::io::ErrorKind::InvalidData => "Save the configuration file as UTF-8 text.",
            _ => "Cannot read the requested configuration file. Check that the path points to a readable TOML file.",
        })?;
        Self::parse(&source)
    }

    pub(super) fn parse(source: &str) -> Result<Self, String> {
        // Keep launch-file validation separate from persisted profile migrations.
        // Never render a TOML error verbatim: it includes the source line.
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Launch {
            terminal: Option<String>,
            #[serde(default)]
            hosts: Vec<toml::Table>,
        }
        let launch: Launch = toml::from_str(source).map_err(|err: toml::de::Error| {
            let location = err.span().map(|span| {
                let line = source.bytes().take(span.start).filter(|b| *b == b'\n').count() + 1;
                format!(" near line {line}")
            }).unwrap_or_default();
            format!("Invalid configuration{location}. Check TOML syntax, terminal and [[hosts]] against example.toml.")
        })?;
        if launch
            .terminal
            .as_ref()
            .is_some_and(|t| t.trim().is_empty() || t.chars().any(char::is_control))
        {
            return Err(
                "Set terminal to an executable name or path, or omit it to use Settings.".into(),
            );
        }
        let mut hosts = Vec::new();
        for (index, fields) in launch.hosts.into_iter().enumerate() {
            let number = index + 1;
            if fields
                .keys()
                .any(|k| !matches!(k.as_str(), "alias" | "port" | "socket" | "tmux_path"))
            {
                return Err(format!(
                    "Unknown setting in host {number}. Use alias, port, socket or tmux_path."
                ));
            }
            let mut host: Host = fields.try_into().map_err(|_| {
                format!("Invalid host {number}. Check alias, optional numeric port (1–65535), socket and tmux_path.")
            })?;
            host.validate()
                .map_err(|why| format!("Host {number} · {why}"))?;
            hosts.push(host);
        }
        Ok(Self {
            terminal: launch.terminal,
            hosts,
        })
    }
}
