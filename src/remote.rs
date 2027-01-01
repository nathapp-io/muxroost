use serde::{Deserialize, Serialize};
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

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

    fn parse(source: &str) -> Result<Self, String> {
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

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Host {
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<std::num::NonZeroU16>,
    pub socket: Option<String>,
    pub tmux_path: Option<String>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Work {
    pub agents: usize,
    pub shells: usize,
    pub tasks: usize,
}

impl Work {
    pub fn add(&mut self, other: Self) {
        self.agents += other.agents;
        self.shells += other.shells;
        self.tasks += other.tasks;
    }

    pub fn label(self) -> String {
        [
            (self.agents, "subagent"),
            (self.shells, "shell"),
            (self.tasks, "task"),
        ]
        .into_iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, name)| format!("{count} {name}{}", if count == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub server: u64,
    pub started: u64,
    pub activity: u64,
    pub attached: bool,
    pub command: String,
    pub session: u64,
    pub window: u64,
    pub pane: u64,
    pub title: String,
    pub event: String,
    pub work: Work,
}

impl Pane {
    pub fn same(&self, other: &Self) -> bool {
        (
            self.server,
            self.started,
            self.session,
            self.window,
            self.pane,
        ) == (
            other.server,
            other.started,
            other.session,
            other.window,
            other.pane,
        )
    }

    pub fn source(&self) -> Option<&'static str> {
        if self.state().is_empty() {
            return None;
        }
        let (agent, timestamp) = self.event.split_once(':')?.1.split_once('-')?;
        if timestamp != "auto" && !(agent == "nax" && timestamp == "run-auto") {
            timestamp.parse::<u64>().ok()?;
        }
        match agent {
            "claude" => Some("Claude Code"),
            "codex" => Some("Codex"),
            "nax" => Some("nax"),
            "opencode" => Some("OpenCode"),
            _ => None,
        }
    }

    pub fn status_source(&self) -> String {
        let name = self.source().unwrap_or("Pane event");
        if self.event.ends_with("-auto") {
            format!("{name} · detected")
        } else {
            name.into()
        }
    }

    pub fn agent(&self) -> &str {
        if let Some(agent) = self.source() {
            return agent;
        }
        let name = self.command.rsplit('/').next().unwrap_or("");
        match name {
            "claude" => "Claude Code",
            "opencode" => "OpenCode",
            "codex" => "Codex",
            _ => name,
        }
    }
    pub fn state(&self) -> &str {
        match self.event.split_once(':') {
            Some((
                state @ ("working" | "background" | "waiting" | "done" | "idle" | "error"),
                id,
            )) if valid(id) => state,
            _ => "",
        }
    }
}

pub(crate) fn session_name(s: &str) -> bool {
    valid(s) && !s.contains('.')
}

pub fn valid(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

// Parse the text field and configured destinations through one path.
// Keep validation strict before interpolating a destination into a command.
pub fn parse_destination(raw: &str, username: &str) -> Result<String, String> {
    let trim = |c: char| c.is_whitespace() || matches!(c, '\u{feff}' | '\u{200b}');
    let input = raw.trim_matches(trim);
    let input = match input.strip_prefix("ssh") {
        Some(rest) if rest.starts_with(char::is_whitespace) => rest.trim_start_matches(trim),
        _ => input,
    };
    fn check(part: &str, value: &str) -> Result<(), String> {
        if valid(value) {
            return Ok(());
        }
        if value.is_empty() {
            return Err(format!("Enter an SSH {part}."));
        }
        if value.len() > 128 {
            return Err(format!("SSH {part} exceeds 128 bytes."));
        }
        if let Some((i, c)) = value
            .chars()
            .enumerate()
            .find(|(i, c)| !(c.is_ascii_alphanumeric() || (*i > 0 && "._-".contains(*c))))
        {
            return Err(format!("SSH {part} contains an unsupported character at position {} (U+{:04X}). Use letters or digits first, then letters, digits, dots, underscores or hyphens.", i + 1, c as u32));
        }
        Err(format!("Invalid SSH {part}."))
    }
    let username = username.trim_matches(trim);
    if let Some((user, host)) = input.split_once('@') {
        if !username.is_empty() && user.trim_matches(trim) != username {
            return Err(
                "Two SSH usernames were entered. Clear the optional username or use the same one."
                    .into(),
            );
        }
        if host.contains('@') {
            return Err("Enter only one @ between the username and host.".into());
        }
        check("username", user.trim_matches(trim))?;
        check("host", host.trim_matches(trim))?;
        Ok(format!(
            "{}@{}",
            user.trim_matches(trim),
            host.trim_matches(trim)
        ))
    } else {
        check("host", input)?;
        if username.is_empty() {
            return Ok(input.to_owned());
        }
        check("username", username)?;
        Ok(format!("{username}@{input}"))
    }
}

pub fn destination(s: &str) -> bool {
    parse_destination(s, "").is_ok_and(|normalized| normalized == s)
}

fn parse(line: &str) -> Option<Pane> {
    // Free-text fields must not shift command or hook data into a session
    // title shown on the desktop. Reject rows with unexpected delimiters.
    let mut values = line.split('\t');
    let mut fields = values.next()?.split(' ');
    let event = values.next()?;
    let command = values.next()?;
    let title = values.next()?;
    if values.next().is_some() {
        return None;
    }
    let pane = Pane {
        server: fields.next()?.parse().ok()?,
        session: fields.next()?.strip_prefix('$')?.parse().ok()?,
        window: fields.next()?.strip_prefix('@')?.parse().ok()?,
        pane: fields.next()?.strip_prefix('%')?.parse().ok()?,
        started: fields.next()?.parse().ok()?,
        activity: fields.next()?.parse().ok()?,
        attached: fields.next()?.parse::<u32>().ok()? > 0,
        work: Default::default(),
        event: event.chars().take(150).collect(),
        command: command
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect(),
        title: title
            .chars()
            .filter(|c| !c.is_control())
            .take(128)
            .collect(),
    };
    fields.next().is_none().then_some(pane)
}

const INVENTORY: &str = "#{pane_tty}|#{pane_dead}|#{pane_id}|#{pane_current_command}|#{@muxroost}|#{pid} #{session_id} #{window_id} #{pane_id} #{start_time} #{window_activity} #{session_attached}\t#{@muxroost}\t#{pane_current_command}\t#{session_name}";

fn inventory_script(base: &str) -> String {
    let script = include_str!("detect.sh")
        .replace("__FORMAT__", INVENTORY)
        // The classifier is embedded in a single-quoted awk argument.
        .replace(
            "__CLASSIFIER__",
            &include_str!("detect.awk").replace('\'', "'\\''"),
        )
        .replace("__TMUX__", base);
    format!("sh -c '{}'", script.replace('\'', "'\\''"))
}

fn parse_sample(line: &str) -> Option<Pane> {
    let (sample, row) = line.split_once('|')?;
    let mut pane = parse(row)?;
    let mut parts = sample.split(',');
    let event = parts.next()?;
    // An idle hook describes the foreground turn. Delay the completion
    // transition while the same agent still reports background work.
    let pending = pane.state() == "idle"
        && pane.source().is_some()
        && pane
            .event
            .split_once(':')
            .and_then(|(_, id)| id.split_once('-'))
            .is_some_and(|(agent, _)| event == format!("background:{agent}-auto"));
    if (pane.event.is_empty() || pending) && event.ends_with("-auto") && event.len() < 32 {
        pane.event = event.to_owned();
        let mut count = || {
            parts
                .next()
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|n| *n <= 999)
                .unwrap_or(0)
        };
        pane.work = Work {
            agents: count(),
            shells: count(),
            tasks: count(),
        };
    }
    Some(pane)
}

// Set PATH only on the remote command. Preserve the user's search order and
// never source an interactive profile or retry a mutating tmux command.
const DEFAULT_TMUX: &str = r#"PATH="${PATH:-/usr/bin:/bin}:/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin:/snap/bin:/home/linuxbrew/.linuxbrew/bin:$HOME/.local/bin:$HOME/bin:$HOME/.nix-profile/bin" tmux"#;

pub fn valid_tmux_path(path: &str) -> bool {
    path.starts_with('/')
        && path.ends_with("/tmux")
        && path[1..].split('/').all(|part| {
            !matches!(part, "" | "." | "..")
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b))
        })
}

// Drain both pipes concurrently. Stopping at a diagnostic limit can block
// the child before it closes stdout. Preserve early warnings and the final error.
async fn diagnostics(mut pipe: tokio::process::ChildStderr) -> Result<Vec<u8>, &'static str> {
    let mut bytes = Vec::with_capacity(8192);
    let mut chunk = [0; 4096];
    loop {
        let n = pipe
            .read(&mut chunk)
            .await
            .map_err(|_| "Cannot read command output")?;
        if n == 0 {
            return Ok(bytes);
        }
        bytes.extend_from_slice(&chunk[..n]);
        if bytes.len() > 4096 {
            bytes.drain(2048..bytes.len() - 2048);
            bytes[2047] = b'\n';
        }
    }
}

struct LocalGroup(Option<u32>);

impl Drop for LocalGroup {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            // SAFETY: process_group(0) created a private group. Its leader
            // has not been reaped while this cancellation guard is armed.
            unsafe {
                libc::killpg(pid as libc::pid_t, libc::SIGKILL);
            }
        }
    }
}

impl Host {
    pub fn validate(&mut self) -> Result<(), String> {
        if self.local() {
            if self.port.is_some() {
                return Err("Local hosts cannot have an SSH port.".into());
            }
        } else {
            self.alias = parse_destination(&self.alias, "")?;
        }
        if self
            .tmux_path
            .as_deref()
            .is_some_and(|p| !valid_tmux_path(p))
        {
            return Err(
                "Enter an absolute path ending in /tmux, without spaces or shell syntax.".into(),
            );
        }
        if self.socket.as_deref().is_some_and(|s| !valid(s)) {
            return Err("Use a tmux socket name such as work or leave it blank.".into());
        }
        Ok(())
    }

    // A different executable can still address the same tmux server.
    // Keep full profile equality for tab restoration and connection consent.
    pub(crate) fn same_destination(&self, other: &Self) -> bool {
        self.alias == other.alias
            && self.port == other.port
            && self.socket.as_deref().unwrap_or("default")
                == other.socket.as_deref().unwrap_or("default")
    }

    pub fn local(&self) -> bool {
        self.alias == ":local"
    }

    pub fn endpoint(&self) -> String {
        match self.port {
            Some(port) => format!("{}:{port}", self.alias),
            None => self.alias.clone(),
        }
    }

    pub fn ssh_port_args(&self) -> impl Iterator<Item = String> {
        self.port
            .into_iter()
            .flat_map(|port| ["-p".into(), port.to_string()])
    }

    // The label in two parts, with what separates hosts of the same name last.
    pub fn label_parts(&self) -> (String, String) {
        let label = self.label();
        let name = if self.local() {
            "This computer"
        } else {
            &self.alias
        };
        match label.strip_prefix(name) {
            Some(tail) => (name.to_owned(), tail.to_owned()),
            None => (label, String::new()),
        }
    }

    pub fn label(&self) -> String {
        let name = if self.local() {
            "This computer".to_string()
        } else {
            self.endpoint()
        };
        match &self.socket {
            Some(socket) => format!("{name} / {socket}"),
            None => name,
        }
    }

    // Both the condition and the selected command run on one tmux connection.
    // Only internal commands and parsed numeric identities belong here.
    fn guarded(p: &Pane, action: &str) -> String {
        format!(
            r#"if-shell -F -t '${id}:' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}},{pid}:{started}:${id}}}' "{action}""#,
            id = p.session,
            pid = p.server,
            started = p.started
        )
    }

    pub(crate) async fn create_session(
        &self,
        host_id: usize,
        name: Option<&str>,
        expected: Option<(u64, u64)>,
    ) -> Result<crate::sessions::Key, String> {
        let mut op = String::from("new-session -d -P -F '#{pid}:#{start_time}:#{session_id}'");
        if let Some(name) = name {
            if !session_name(name) {
                return Err("Invalid session name".into());
            }
            op.push_str(" -s ");
            op.push_str(name);
        }
        // Only an explicitly empty socket may bootstrap a server. Never
        // fall back to an unguarded write after a restart or lost reply.
        if let Some((pid, started)) = expected {
            op =
                format!(r#"if-shell -F '#{{==:#{{pid}}:#{{start_time}},{pid}:{started}}}' "{op}""#);
        }
        let reply = self.run(&op).await?;
        let key = crate::lifecycle::created_key(host_id, &reply)
            .ok_or("Missing session creation acknowledgement")?;
        if expected.is_some_and(|server| server != (key.pid, key.started)) {
            return Err("Unexpected tmux server in creation reply".into());
        }
        Ok(key)
    }

    pub async fn window(&self, p: &Pane) -> Result<String, String> {
        // Let tmux check and enqueue the write on one connection. A separate
        // display-message followed by new-window could cross a server restart.
        let op = format!(
            r#"if-shell -F -t '${id}:' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}},{pid}:{started}:${id}}}' "new-window -d -P -F '#{{window_id}}' -t '\${id}:'""#,
            id = p.session,
            pid = p.server,
            started = p.started,
        );
        let reply = self.run(&op).await?;
        reply
            .trim()
            .strip_prefix('@')
            .and_then(|id| id.parse::<u64>().ok())
            .ok_or("Missing window creation acknowledgement")?;
        Ok(reply)
    }

    pub(crate) async fn rename_session(&self, p: &Pane, name: &str) -> Result<(), String> {
        if !session_name(name) {
            return Err("Invalid session name".into());
        }
        // Validate the numeric target and rename on the same tmux connection.
        let op = format!(
            r#"if-shell -F -t '${id}:' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}},{pid}:{started}:${id}}}' "rename-session -t '\${id}' {name} ; display-message -p -t '\${id}:' '#{{session_name}}'""#,
            id = p.session,
            pid = p.server,
            started = p.started
        );
        let reply = self.run(&op).await?;
        if reply.trim() != name {
            return Err("Session changed or rename was not acknowledged".into());
        }
        Ok(())
    }

    pub async fn kill_session(&self, p: &Pane) -> Result<String, String> {
        // if-shell -F evaluates the guard and queues its branch on the same
        // server. Quote the numeric ID for both the shell and tmux's parser.
        let script = format!(
            r#"{} if-shell -F -t '${id}:' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}},{pid}:{started}:${id}}}' "kill-session -t '\${id}' ; display-message -p muxroost-killed" 'display-message -p muxroost-stale'"#,
            self.base(),
            id = p.session,
            pid = p.server,
            started = p.started,
        );
        let result = self.execute_raw("ssh", &script).await?;
        match result.trim() {
            "muxroost-killed" => Ok(result),
            "muxroost-stale" => Err("Session identity changed".into()),
            _ => Err("Missing tmux acknowledgement".into()),
        }
    }

    // The session may have switched windows since attach. Resolve the active
    // pane now, using the same server/session guard as the interactive client.
    pub(crate) async fn local_directory(&self, pane: &Pane) -> Result<std::path::PathBuf, String> {
        if !self.local() {
            return Err("Remote path".into());
        }
        let action = format!(
            r#"display-message -p -t '\${}:' '#{{pane_current_path}}'"#,
            pane.session
        );
        let out = self.run(&Self::guarded(pane, &action)).await?;
        let path = out.strip_suffix('\n').unwrap_or(&out);
        if !path.starts_with('/') || path.chars().any(char::is_control) {
            return Err("Invalid pane directory".into());
        }
        Ok(path.into())
    }

    pub(crate) async fn history(&self, pane: &Pane) -> Result<Vec<String>, String> {
        // A reconnect must not capture output from a replacement server
        // that reuses the same numeric session ID.
        let op = format!(
            r#"if-shell -F -t '${id}:' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}},{pid}:{started}:${id}}}' "capture-pane -p -t '\${id}:' -S -1000" | tail -c 65536"#,
            id = pane.session,
            pid = pane.server,
            started = pane.started,
        );
        let output = self.run(&op).await?;
        if output.is_empty() {
            return Err("History unavailable".into());
        }
        Ok(output
            .lines()
            .map(|s| s.chars().filter(|c| !c.is_control()).collect())
            .collect())
    }

    pub async fn preview(&self, p: &Pane) -> Result<String, String> {
        // A pane can survive in a different session after its window is unlinked.
        // Resolve its entire path and check every ID on the capturing server.
        let op = format!(
            "if-shell -F -t '${session}:@{window}.%{pane}' '#{{==:#{{pid}}:#{{start_time}}:#{{session_id}}:#{{window_id}}:#{{pane_id}},{pid}:{started}:${session}:@{window}:%{pane}}}' 'capture-pane -p -t %{pane} -S -100' | tail -c 65536",
            session = p.session, window = p.window, pane = p.pane, pid = p.server, started = p.started,
        );
        let output = self.run(&op).await?;
        // A valid blank pane still emits newlines. The false branch emits nothing.
        if output.is_empty() {
            return Err("Pane changed or unavailable. Refresh the session list.".into());
        }
        let lines: Vec<_> = output.trim_end_matches(['\r', '\n']).lines().collect();
        let preview: String = lines[lines.len().saturating_sub(100)..]
            .join("\n")
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect();
        // Lossy decoding of a split UTF-8 sequence can add replacement bytes.
        let mut start = preview.len().saturating_sub(65536);
        while !preview.is_char_boundary(start) {
            start += 1;
        }
        Ok(preview[start..].to_owned())
    }

    pub fn base(&self) -> String {
        assert!(self.local() || destination(&self.alias));
        let executable = match self.tmux_path.as_deref() {
            Some(path) => {
                assert!(valid_tmux_path(path));
                path
            }
            None => DEFAULT_TMUX,
        };
        match &self.socket {
            Some(s) => {
                assert!(valid(s));
                format!("{executable} -L {s}")
            }
            None => executable.into(),
        }
    }

    fn attach_action(p: &Pane) -> String {
        Self::guarded(p, &format!(r#"attach-session -t '\${}'"#, p.session))
    }

    // Probe client features before selecting the server for the guarded attach.
    pub fn embedded_attach(&self, p: &Pane) -> String {
        format!("if {base} -T hyperlinks -V >/dev/null 2>&1; then {base} -T hyperlinks {action}; else {base} {action}; fi",
            base=self.base(), action=Self::attach_action(p))
    }

    pub fn attach(&self, p: &Pane) -> String {
        format!("{} {}", self.base(), Self::attach_action(p))
    }

    pub async fn run(&self, op: &str) -> Result<String, String> {
        self.execute("ssh", op).await
    }

    async fn execute(&self, executable: &str, op: &str) -> Result<String, String> {
        self.execute_raw(executable, &format!("{} {op}", self.base()))
            .await
    }

    async fn execute_raw(&self, executable: &str, script: &str) -> Result<String, String> {
        let request = async {
            let mut cmd = if self.local() {
                let mut cmd = Command::new("/bin/sh");
                cmd.process_group(0)
                    .env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .args(["-c", script]);
                cmd
            } else {
                let mut cmd = Command::new(executable);
                cmd.env("SSH_ASKPASS_REQUIRE", "never")
                    .args(self.ssh_port_args())
                    .args([
                        "-T",
                        "-x",
                        "-oRemoteCommand=none",
                        "-oBatchMode=yes",
                        "-oStrictHostKeyChecking=yes",
                        "-oConnectTimeout=5",
                        "-oClearAllForwardings=yes",
                        "-oForwardAgent=no",
                        "--",
                        &self.alias,
                        script,
                    ]);
                cmd
            };
            let mut child = cmd
                .kill_on_drop(true)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|_| {
                    if self.local() {
                        "Cannot start local shell"
                    } else {
                        "Cannot start ssh"
                    }
                })?;
            // Declared after child so cancellation kills the local group before
            // Tokio drops and reaps its leader. Never signal an SSH group.
            let mut group = LocalGroup(child.id().filter(|_| self.local()));
            let mut stdout = child.stdout.take().unwrap().take(65537);
            let read_output = async {
                let mut out = Vec::new();
                stdout
                    .read_to_end(&mut out)
                    .await
                    .map_err(|_| "Cannot read command output")?;
                if out.len() > 65536 {
                    return Err("Output exceeded 64 KiB");
                }
                Ok(out)
            };
            // Return immediately on overflow so kill_on_drop stops a blocked producer.
            let (out, err) =
                tokio::try_join!(read_output, diagnostics(child.stderr.take().unwrap()))?;
            let status = child
                .wait()
                .await
                .map_err(|_| "Cannot read command exit status")?;
            group.0 = None;
            if !status.success() {
                let raw = String::from_utf8_lossy(&err);
                let reason = if self.local() {
                    crate::connect::tmux_failure(&raw.to_ascii_lowercase(), status.code(), true)
                } else {
                    crate::connect::failure(&raw, status.code())
                };
                let clean: String = raw
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .collect();
                let len = clean.chars().count();
                let details = if len > 1024 {
                    let head: String = clean.chars().take(510).collect();
                    let tail: String = clean.chars().skip(len - 509).collect();
                    format!("{head}\n...\n{tail}")
                } else {
                    clean
                };
                return Err(format!("{reason}\nExit {status}\n{}", details.trim()));
            }
            Ok(String::from_utf8_lossy(&out).into_owned())
        };
        timeout(Duration::from_secs(8), request)
            .await
            .map_err(|_| {
                if self.local() {
                    "Local tmux timed out"
                } else {
                    "SSH timed out"
                }
            })?
    }

    pub async fn list(&self) -> Result<Vec<Pane>, String> {
        let data = self
            .execute_raw("ssh", &inventory_script(&self.base()))
            .await?;
        if data.trim().is_empty() {
            return Err("Unexpected inventory".into());
        }
        data.lines()
            .map(|l| parse_sample(l).ok_or_else(|| "Unexpected inventory".to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_config_errors_identify_location_without_echoing_input() {
        let example = Config::parse(include_str!("../example.toml")).unwrap();
        assert_eq!(example.hosts.len(), 1);
        for (source,hint) in [
            ("[[hosts]]\nalias = 'private-host'\nport = [", "line 3"),
            ("[[hosts]]\nalias = 'private-host'\nport = 70000", "host 1"),
            ("[[hosts]]\nalias = 'private-host'\nsoket = 'private-socket'", "host 1"),
            ("[[hosts]]\nalias = 'valid'\n[[hosts]]\nalias = 'private-host'\ntmux_path = 'private-path'", "Host 2"),
            ("terminal = '  '", "terminal"),
        ] {
            let reason=Config::parse(source).err().unwrap();
            assert!(reason.contains(hint),"{reason}");
            assert!(!reason.contains("private"));
        }
        let missing = Config::read(std::path::Path::new(
            "/missing-muxroost-test/private-config.toml",
        ))
        .err()
        .unwrap();
        assert!(missing.contains("not found") && !missing.contains("private"));
    }

    #[test]
    fn inventory_keeps_command_and_hook_text_out_of_session_names() {
        let p =
            parse_sample("|321 $0 @1 %3 10 20 0\twaiting:codex-12\tprivate command\tbuild | one")
                .unwrap();
        assert_eq!(p.command, "private command");
        assert_eq!(p.title, "build | one");
        assert_eq!(p.source(), Some("Codex"));
        let malformed =
            parse_sample("|321 $0 @1 %3 10 20 0\twaiting:1 private\tbash\tdemo").unwrap();
        assert_eq!(malformed.title, "demo");
        assert_eq!(malformed.state(), "");
        assert!(parse_sample("|321 $0 @1 %3 10 20 0\t\tcmd\tprivate\tdemo").is_none());
    }

    #[test]
    fn host_classifies_visible_prompts_without_returning_content() {
        let script = inventory_script("fixture");
        let fixture = include_str!("../tests/agent-panes.sh");
        // Define the mock host commands inside the same POSIX shell.
        let script = script.replacen(
            "sh -c '",
            &format!("sh -c '{}\n", fixture.replace('\'', "'\\''")),
            1,
        );
        let out = std::process::Command::new("/bin/sh")
            .args(["-c", &format!("exec 3>&2; {script}")])
            .output()
            .unwrap();
        assert!(out.status.success());
        assert_eq!(out.stderr, b"ps\ncapture\n");
        let inventory = String::from_utf8(out.stdout).unwrap();
        assert!(!inventory.contains("private"));
        let mut panes: Vec<_> = inventory
            .lines()
            .map(|s| parse_sample(s).unwrap())
            .collect();
        let linked = panes.pop().unwrap();
        assert_eq!(linked.session, 9);
        assert_eq!(linked.event, panes[0].event);
        assert_eq!(linked.work, panes[0].work);
        assert!(panes.iter().all(|p| p.title == "dev|test"));
        assert_eq!(
            panes.iter().map(|p| p.event.as_str()).collect::<Vec<_>>(),
            [
                "working:codex-auto",
                "waiting:claude-auto",
                "idle:nax-auto",
                "",
                "working:nax-run-auto",
                "",
                "",
                "idle:claude-123",
                "idle:claude-auto",
                "waiting:nax-auto",
                "waiting:codex-auto",
                "error:claude-auto",
                "working:nax-auto",
                "idle:codex-auto",
                "",
                "working:claude-auto",
                "error:codex-auto",
                "waiting:nax-auto",
                "",
                "",
                "background:nax-auto",
                "background:claude-auto",
                "background:codex-auto",
                "waiting:claude-auto",
                "working:codex-auto",
                "error:nax-auto",
                "idle:claude-auto",
                "background:nax-auto",
                "background:nax-auto",
                "background:codex-auto",
                "background:claude-auto",
                "idle:claude-auto",
                "background:claude-auto",
                "idle:claude-auto",
                "idle:claude-auto",
                "idle:claude-auto",
                "background:claude-auto",
                "background:claude-auto",
                "background:claude-auto",
                "background:claude-auto",
                "idle:opencode-auto",
                "waiting:opencode-auto",
                "working:opencode-auto",
                "error:opencode-auto",
                "",
                "background:opencode-auto",
                "waiting:opencode-auto",
                "working:codex-auto",
                "working:claude-auto",
                "working:nax-auto",
                "background:codex-auto",
                "background:claude-auto",
                "waiting:opencode-789",
                "working:opencode-auto",
                "error:nax-auto",
                "idle:codex-901",
                "waiting:opencode-auto",
                "working:opencode-auto",
                "waiting:codex-auto",
                "idle:codex-auto",
                "idle:codex-auto",
                "working:nax-run-auto",
                "working:nax-run-auto",
                "idle:claude-auto",
                "idle:claude-567",
                "background:claude-auto",
                "background:claude-auto",
                "idle:claude-auto",
                "waiting:nax-auto",
                "waiting:nax-auto",
                "waiting:nax-auto",
                "working:nax-auto",
                "background:claude-auto",
                "background:claude-auto",
                "idle:claude-auto",
                "idle:claude-auto",
                "background:claude-auto",
                "working:claude-auto",
                "background:claude-auto",
                "waiting:claude-auto",
                "working:claude-auto"
            ]
        );
        assert_eq!(panes[20].work.label(), "2 subagents · 1 shell");
        assert_eq!(panes[21].work.label(), "2 tasks");
        assert_eq!(panes[22].work.label(), "1 shell");
        assert_eq!(panes[23].work.label(), "2 subagents · 1 task");
        assert_eq!(panes[24].work.label(), "2 subagents");
        assert_eq!(panes[27].work.label(), "3 shells · 1 task");
        assert_eq!(panes[28].work.label(), "2 subagents · 4 tasks");
        assert_eq!(panes[29].work.label(), "2 subagents · 1 shell");
        assert_eq!(panes[30].work.label(), "1 subagent");
        assert_eq!(panes[31].work, Work::default());
        assert_eq!(panes[32].work.label(), "2 subagents");
        assert_eq!(panes[33].work, Work::default());
        assert_eq!(panes[34].work, Work::default());
        assert_eq!(panes[35].work, Work::default());
        assert_eq!(panes[36].work.label(), "1 shell");
        assert_eq!(panes[37].work.label(), "1 subagent");
        assert_eq!(panes[38].work.label(), "1 shell");
        assert_eq!(panes[39].work.label(), "2 shells");
        assert_eq!(panes[40].status_source(), "OpenCode · detected");
        assert_eq!(panes[45].work.label(), "2 subagents · 1 shell");
        assert_eq!(panes[50].work.label(), "2 shells");
        assert_eq!(panes[51].work.label(), "2 subagents");
        assert_eq!(panes[63].work, Work::default());
        assert_eq!(panes[64].work, Work::default());
        assert_eq!(panes[65].work.label(), "1 subagent");
        assert_eq!(panes[66].work.label(), "2 subagents");
        assert_eq!(panes[67].work, Work::default());
        assert_eq!(panes[68].work.label(), "1 shell");
        assert_eq!(panes[72].work.label(), "1 subagent");
        assert_eq!(panes[73].work.label(), "2 subagents");
        assert_eq!(panes[74].work, Work::default());
        assert_eq!(panes[75].work, Work::default());
        assert_eq!(panes[76].work.label(), "1 subagent · 1 task");
        assert_eq!(panes[77].work.label(), "1 subagent · 1 task");
        assert_eq!(panes[78].work.label(), "1 shell");
        assert_eq!(panes[4].source(), Some("nax"));
        assert_eq!(panes[7].status_source(), "Claude Code");
        assert_eq!(panes[0].status_source(), "Codex · detected");
    }

    #[tokio::test]
    async fn rename_requires_an_exact_guarded_acknowledgement() {
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into()),
        };
        let mut pane = parse("321 $0 @1 %3 10 20 0\t\tbash\ttest").unwrap();
        host.rename_session(&pane, "renamed").await.unwrap();
        assert!(host.rename_session(&pane, "no-ack").await.is_err());
        assert!(host.rename_session(&pane, "bad;name").await.is_err());
        pane.started += 1;
        assert!(host.rename_session(&pane, "renamed").await.is_err());
    }

    #[tokio::test]
    async fn selected_preview_is_bounded_and_missing_replies_fail_closed() {
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into()),
        };
        let mut pane = parse("321 $0 @1 %3 10 20 0\t\tbash\ttest").unwrap();
        let short = host.preview(&pane).await.unwrap();
        assert_eq!(short.lines().count(), 100);
        assert!(short.ends_with("last line"));
        pane.pane = 4;
        let long = host.preview(&pane).await.unwrap();
        assert!(long.len() <= 65536 && long.ends_with(" final"));
        pane.window = 2;
        assert!(host.preview(&pane).await.is_err());
        assert!(host.window(&pane).await.is_err());
        assert!(host.create_session(0, None, Some((321, 10))).await.is_err());
    }

    #[tokio::test]
    async fn history_reads_only_the_current_session_and_bounds_the_snapshot() {
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: Some(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/history/tmux").into()),
        };
        let mut pane = parse("321 $0 @1 %3 10 20 0\t\tbash\ttest").unwrap();
        assert_eq!(
            host.local_directory(&pane).await.unwrap(),
            std::path::Path::new("/tmp/project with spaces")
        );
        let lines = host.history(&pane).await.unwrap();
        assert_eq!(lines.last().unwrap(), "last line");
        assert!(lines.len() > 600 && lines.len() < 700);
        pane.started += 1;
        assert!(host.history(&pane).await.is_err());
        assert!(host.local_directory(&pane).await.is_err());
    }

    #[test]
    fn resolve_tmux_without_interactive_profiles() {
        let mut h = Host {
            alias: "fixture".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        for shell in ["/bin/sh", "/bin/zsh"] {
            if !std::path::Path::new(shell).exists() {
                continue;
            }
            let out = std::process::Command::new(shell)
                .env("PATH", "/nonexistent")
                .arg("-c")
                .arg(format!("{} -V", h.base()))
                .output()
                .unwrap();
            assert!(out.status.success(), "{shell}: {:?}", out.stderr);
            assert!(out.stdout.starts_with(b"tmux "));
        }
        for bad in [
            "tmux",
            "/tmp/../tmux",
            "/tmp/$(id)/tmux",
            "/tmp/a;id/tmux",
            "/bin/sh",
        ] {
            assert!(!valid_tmux_path(bad));
        }
        h.tmux_path = Some("/custom/tools/tmux".to_string());
        assert_eq!(h.base(), "/custom/tools/tmux");
    }

    #[test]
    fn connect_field() {
        let expected = "exampleuser@192.0.2.201";
        for raw in [
            expected,
            "ssh exampleuser@192.0.2.201",
            " \u{feff}exampleuser @ 192.0.2.201\u{200b}",
        ] {
            assert_eq!(parse_destination(raw, "").unwrap(), expected);
        }
        assert_eq!(
            parse_destination("192.0.2.201", "exampleuser").unwrap(),
            expected
        );
        assert!(parse_destination(expected, "different").is_err());
        assert!(parse_destination("x@y@z", "").is_err());
        assert!(parse_destination("bad\u{200b}host", "")
            .unwrap_err()
            .contains("U+200B"));
        assert!(parse_destination("192.0.2.201", "-bad").is_err());
        assert!(parse_destination("server;id", "").is_err());
    }

    #[tokio::test]
    async fn aborting_a_local_probe_stops_its_pipeline() {
        let dir = std::env::temp_dir().join(format!("muxroost-local-probe-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let root = shlex::try_quote(dir.to_str().unwrap()).unwrap();
        let script =
            format!("cd {root} && (echo ready > ready; sleep 0.4; echo leaked > leaked) | cat");
        let host = Host {
            alias: ":local".into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        let probe = tokio::spawn(async move { host.execute_raw("unused", &script).await });
        timeout(Duration::from_secs(3), async {
            while !dir.join("ready").exists() {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
        probe.abort();
        assert!(probe.await.unwrap_err().is_cancelled());
        tokio::time::sleep(Duration::from_millis(550)).await;
        assert!(!dir.join("leaked").exists());
        std::fs::remove_file(dir.join("ready")).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn untrusted_names() {
        for s in ["-oProxyCommand", "a;id", "bad host", "", "a\nb", "$(cmd)"] {
            assert!(!valid(s));
        }
        assert!(destination("dev@build"));
        assert!(!destination("dev@-flag"));
        assert!(!destination("dev@host;id"));
        let h = Host {
            alias: "dev-host".into(),
            port: None,
            socket: Some("work".into()),
            tmux_path: None,
        };
        let p = parse("123 $2 @1 %3 100 200 0\t\tbash\tname with spaces").unwrap();
        let attach = shlex::split(&h.attach(&p)).unwrap();
        assert!(attach.ends_with(&[
            "if-shell".into(),
            "-F".into(),
            "-t".into(),
            "$2:".into(),
            "#{==:#{pid}:#{start_time}:#{session_id},123:100:$2}".into(),
            "attach-session -t '$2'".into()
        ]));
        assert!(parse("123 $2; @1 %3 shell").is_none());
    }
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires the private OpenSSH fixture from tests/ssh-probe.sh"]
async fn openssh_recovery() {
    let dir = std::env::var("MUXROOST_SSH_FIXTURE").unwrap();
    let probe = |alias: &str| {
        let host = Host {
            alias: alias.into(),
            port: None,
            socket: None,
            tmux_path: None,
        };
        let executable = format!("{dir}/probe");
        async move {
            host.execute_raw(&executable, &inventory_script(&host.base()))
                .await
        }
    };
    let offline = std::path::Path::new(&dir).join("offline");
    std::fs::write(&offline, "").unwrap();
    let (outage, changed, unknown, denied, healthy) = tokio::join!(
        probe("fixture"),
        probe("changed"),
        probe("unknown"),
        probe("denied"),
        probe("healthy")
    );
    assert_eq!(parse_sample(healthy.unwrap().trim()).unwrap().pane, 3);
    for (result, expected) in [
        (outage, "SSH connection failed"),
        (changed, "SSH host key unverified"),
        (unknown, "SSH host key unverified"),
        (denied, "SSH authentication failed"),
    ] {
        let error = result.unwrap_err();
        assert_eq!(error.lines().next(), Some(expected), "{error}");
    }
    std::fs::remove_file(offline).unwrap();
    let rows = probe("fixture").await.unwrap();
    assert_eq!(parse_sample(rows.trim()).unwrap().pane, 3);
}

#[cfg(test)]
#[tokio::test]
async fn verbose_ssh_does_not_block_or_hide_authentication_errors() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock-ssh.sh");
    let mut host = Host {
        alias: "noisy".into(),
        port: None,
        socket: None,
        tmux_path: None,
    };
    assert_eq!(host.execute_raw(fixture, "probe").await.unwrap(), "ready\n");
    host.alias = "noisy-denied".into();
    let err = host.execute_raw(fixture, "probe").await.unwrap_err();
    assert_eq!(err.lines().next(), Some("SSH authentication failed"));
    assert!(err.contains("Permission denied") && err.len() < 1200);
}

#[cfg(test)]
#[tokio::test]
async fn oversized_ssh_output_stops_without_waiting_for_stderr() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock-ssh.sh");
    let mut host = Host {
        alias: "exact".into(),
        port: None,
        socket: None,
        tmux_path: None,
    };
    assert_eq!(
        host.execute_raw(fixture, "probe").await.unwrap().len(),
        65536
    );
    host.alias = "oversized".into();
    assert_eq!(
        host.execute_raw(fixture, "probe").await.unwrap_err(),
        "Output exceeded 64 KiB"
    );
}

#[cfg(test)]
#[tokio::test]
async fn background_probe() {
    let host = Host {
        alias: "fixture".into(),
        port: None,
        socket: None,
        tmux_path: None,
    };
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock-ssh.sh");
    let mut test = Host {
        alias: "fixture".into(),
        port: None,
        socket: None,
        tmux_path: None,
    };
    let rows = host
        .execute_raw(fixture, &inventory_script(&host.base()))
        .await
        .unwrap();
    assert_eq!(parse_sample(rows.trim()).unwrap().pane, 3);
    test.alias = "dev@fixture".into();
    test.port = std::num::NonZeroU16::new(2222);
    let rows = test
        .execute_raw(fixture, &inventory_script(&test.base()))
        .await
        .unwrap();
    assert_eq!(parse_sample(rows.trim()).unwrap().pane, 4);
    test.port = None;
    test.alias = "offline".into();
    let err = test
        .execute_raw(fixture, &inventory_script(&test.base()))
        .await
        .unwrap_err();
    assert!(err.starts_with("Unknown SSH host\n") && err.contains("Could not resolve hostname"));
}

#[cfg(test)]
#[tokio::test]
async fn disposable_local_server() {
    // The CI runner gives this process a fresh socket root.
    if std::env::var_os("MUXROOST_DISPOSABLE").is_none()
        || std::env::var_os("TMUX_TMPDIR").is_none()
    {
        return;
    }
    let host = Host {
        alias: ":local".into(),
        port: None,
        socket: Some(format!("fixture-{}", std::process::id())),
        tmux_path: None,
    };
    host.run("new-session -d -s 'service one' 'echo sample; sleep 90'")
        .await
        .unwrap();
    let mut pane = host.list().await.unwrap().remove(0);
    assert_eq!(pane.title, "service one");
    assert!(!pane.attached);
    // Keep a control-mode client attached while creating detached work.
    let mut client = Command::new("tmux")
        .env_remove("TMUX")
        .args(["-L", host.socket.as_deref().unwrap(), "-C"])
        .args(shlex::split(&Host::attach_action(&pane)).unwrap())
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let active = "list-clients -F '#{session_id}:#{window_id}:#{pane_id}'";
    let initial = timeout(Duration::from_secs(5), async {
        loop {
            let current = host.run(active).await.unwrap();
            if !current.trim().is_empty() {
                break current;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(initial.trim(), "$0:@0:%0");
    host.window(&pane).await.unwrap();
    assert_eq!(host.run(active).await.unwrap(), initial);
    for _ in 0..28 {
        host.window(&pane).await.unwrap();
    }
    let rows = host.list().await.unwrap();
    assert_eq!(rows.len(), 30);
    assert!(host.preview(&pane).await.unwrap().contains("sample"));
    let history = host.history(&pane).await.unwrap();
    assert!(!history.is_empty());
    let identity = (pane.server, pane.started);
    let other = host
        .create_session(0, Some("other"), Some(identity))
        .await
        .unwrap();
    assert_eq!(host.run(active).await.unwrap(), initial);
    drop(client.stdin.take());
    timeout(Duration::from_secs(5), client.wait())
        .await
        .unwrap()
        .unwrap();
    assert!(host
        .list()
        .await
        .unwrap()
        .iter()
        .any(|p| p.session == other.session && !p.attached));
    assert!(host
        .create_session(0, Some("stale"), Some((pane.server, pane.started + 1)))
        .await
        .is_err());
    host.run("link-window -s 'service one:0' -t other:1")
        .await
        .unwrap();
    let linked = host.list().await.unwrap();
    assert_eq!(linked.iter().filter(|p| p.pane == pane.pane).count(), 2);
    let shared = linked
        .iter()
        .find(|p| p.session == other.session && p.pane == pane.pane)
        .unwrap();
    assert!(host.preview(shared).await.unwrap().contains("sample"));
    host.run("unlink-window -t other:1").await.unwrap();
    assert!(host.preview(shared).await.is_err());
    assert!(host.preview(&pane).await.unwrap().contains("sample"));
    host.run("link-window -s 'service one:0' -t other:1")
        .await
        .unwrap();

    let second = Host {
        socket: Some(format!("fixture-second-{}", std::process::id())),
        ..host.clone()
    };
    let duplicate = second.create_session(1, Some("other"), None).await.unwrap();
    let separate = second.list().await.unwrap().remove(0);
    assert_eq!(separate.title, "other");
    assert_eq!(crate::sessions::Key::of(1, &separate), duplicate);
    assert!(second.preview(&pane).await.is_err());
    assert!(second.window(&pane).await.is_err());
    assert!(second.rename_session(&pane, "wrong-server").await.is_err());
    second.rename_session(&separate, "renamed").await.unwrap();
    let renamed = second.list().await.unwrap().remove(0);
    assert_eq!(renamed.title, "renamed");
    assert!(renamed.same(&separate));
    assert_eq!(second.list().await.unwrap().len(), 1);
    second.run("kill-server").await.unwrap();

    pane.started += 1;
    assert!(host.window(&pane).await.is_err());
    assert!(host.preview(&pane).await.is_err());
    assert_eq!(host.list().await.unwrap().len(), 32);
    assert!(host.kill_session(&pane).await.is_err());
    assert_eq!(host.list().await.unwrap().len(), 32);
    pane.started -= 1;
    host.kill_session(&pane).await.unwrap();
    let remaining = host.list().await.unwrap();
    assert!(!remaining.is_empty());
    assert!(remaining.iter().all(|p| p.title == "other"));
    host.run("kill-server").await.unwrap();
}
