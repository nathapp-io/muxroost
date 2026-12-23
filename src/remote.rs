use serde::{Deserialize, Serialize};
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

#[derive(Default, Deserialize)]
pub struct Config {
    pub terminal: Option<String>,
    #[serde(default)]
    pub hosts: Vec<Host>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Host {
    pub alias: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<std::num::NonZeroU16>,
    pub socket: Option<String>,
    pub tmux_path: Option<String>,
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

    pub fn agent(&self) -> &str {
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
            Some((state @ ("working" | "waiting" | "done" | "idle" | "error"), id))
                if valid(id) =>
            {
                state
            }
            _ => "",
        }
    }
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
    let mut fields = line.splitn(10, ' ');
    Some(Pane {
        server: fields.next()?.parse().ok()?,
        session: fields.next()?.strip_prefix('$')?.parse().ok()?,
        window: fields.next()?.strip_prefix('@')?.parse().ok()?,
        pane: fields.next()?.strip_prefix('%')?.parse().ok()?,
        started: fields.next()?.parse().ok()?,
        activity: fields.next()?.parse().ok()?,
        attached: fields.next()?.parse::<u32>().ok()? > 0,
        event: fields.next()?.chars().take(150).collect(),
        command: fields
            .next()?
            .chars()
            .filter(|c| !c.is_control())
            .take(80)
            .collect(),
        title: fields
            .next()?
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect(),
    })
}

pub const LIST: &str = "list-panes -a -F '#{pid} #{session_id} #{window_id} #{pane_id} #{start_time} #{window_activity} #{session_attached} #{@muxroost} #{pane_current_command} #{session_name}'";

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

    // Compare identity immediately before acting. Session names, commands and
    // terminal output are never interpolated into the shell invocation.
    fn guard(&self, p: &Pane) -> String {
        format!("test \"$({} display-message -p -t '${}:' '#{{pid}}:#{{start_time}}:#{{session_id}}')\" = '{}:{}:${}'",
            self.base(), p.session, p.server, p.started, p.session)
    }

    pub(crate) async fn create_session(&self, name: Option<&str>) -> Result<String, String> {
        let mut op = String::from("new-session -d -P -F '#{pid}:#{start_time}:#{session_id}'");
        if let Some(name) = name {
            if !valid(name) || name.contains('.') {
                return Err("Invalid session name".into());
            }
            op.push_str(" -s ");
            op.push_str(name);
        }
        self.run(&op).await
    }

    pub async fn window(&self, p: &Pane) -> Result<String, String> {
        self.execute_raw(
            "ssh",
            &format!(
                "{} && {} new-window -d -t '${}:'",
                self.guard(p),
                self.base(),
                p.session
            ),
        )
        .await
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

    pub async fn preview(&self, p: &Pane) -> Result<String, String> {
        let output = self
            .execute_raw(
                "ssh",
                &format!(
                    "{} && {} capture-pane -p -t %{} -S -100",
                    self.guard(p),
                    self.base(),
                    p.pane
                ),
            )
            .await?;
        let lines: Vec<_> = output.trim_end_matches(['\r', '\n']).lines().collect();
        Ok(lines[lines.len().saturating_sub(100)..]
            .join("\n")
            .chars()
            .filter(|c| !c.is_control() || *c == '\n')
            .collect())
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

    pub fn attach(&self, p: &Pane) -> String {
        format!(
            "{} && {} attach-session -t '${}'",
            self.guard(p),
            self.base(),
            p.session
        )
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
                cmd.env_remove("TMUX")
                    .env_remove("TMUX_PANE")
                    .args(["-c", script]);
                cmd
            } else {
                let mut cmd = Command::new(executable);
                cmd.args(self.ssh_port_args()).args([
                    "-T",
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
                .map_err(|_| "Cannot start ssh")?;
            let mut out = Vec::new();
            let mut err = Vec::new();
            let mut stdout = child.stdout.take().unwrap().take(65537);
            let mut stderr = child.stderr.take().unwrap().take(4096);
            tokio::try_join!(stdout.read_to_end(&mut out), stderr.read_to_end(&mut err))
                .map_err(|_| "SSH read failed")?;
            drop(stdout);
            drop(stderr);
            if out.len() > 65536 {
                return Err("Output exceeded 64 KiB".to_string());
            }
            let status = child.wait().await.map_err(|_| "SSH failed")?;
            if !status.success() {
                let raw = String::from_utf8_lossy(&err);
                let reason = crate::connect::failure(&raw, status.code());
                let details: String = raw
                    .chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(1024)
                    .collect();
                return Err(format!("{reason}\nExit {status}\n{}", details.trim()));
            }
            Ok(String::from_utf8_lossy(&out).into_owned())
        };
        timeout(Duration::from_secs(8), request)
            .await
            .map_err(|_| "SSH timed out".to_string())?
    }

    pub async fn list(&self) -> Result<Vec<Pane>, String> {
        let data = self.run(LIST).await?;
        if data.trim().is_empty() {
            return Err("Unexpected inventory".into());
        }
        data.lines()
            .map(|l| parse(l).ok_or_else(|| "Unexpected inventory".to_string()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let p = parse("123 $2 @1 %3 100 200 0  bash name with spaces").unwrap();
        assert!(h
            .attach(&p)
            .ends_with("tmux -L work attach-session -t '$2'"));
        assert!(parse("123 $2; @1 %3 shell").is_none());
    }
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
    let rows = host.execute(fixture, LIST).await.unwrap();
    assert_eq!(parse(rows.trim()).unwrap().pane, 3);
    test.alias = "dev@fixture".into();
    test.port = std::num::NonZeroU16::new(2222);
    let rows = test.execute(fixture, LIST).await.unwrap();
    assert_eq!(parse(rows.trim()).unwrap().pane, 4);
    test.port = None;
    test.alias = "offline".into();
    let err = test.execute(fixture, LIST).await.unwrap_err();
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
    host.window(&pane).await.unwrap();
    for _ in 0..28 {
        host.window(&pane).await.unwrap();
    }
    let rows = host.list().await.unwrap();
    assert_eq!(rows.len(), 30);
    assert!(host.preview(&pane).await.unwrap().contains("sample"));
    host.run("new-session -d -s other").await.unwrap();
    host.run("link-window -s 'service one:0' -t other:1")
        .await
        .unwrap();
    let linked = host.list().await.unwrap();
    assert_eq!(linked.iter().filter(|p| p.pane == pane.pane).count(), 2);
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
