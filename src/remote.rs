use serde::Deserialize;
use std::{process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

#[derive(Default, Deserialize)]
pub struct Config {
    pub terminal: Option<String>,
    #[serde(default)]
    pub hosts: Vec<Host>,
}
#[derive(Clone, Deserialize)]
pub struct Host {
    pub alias: String,
    pub socket: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pane {
    pub server: u64,
    pub session: u64,
    pub window: u64,
    pub pane: u64,
    pub title: String,
    pub event: String,
}

impl Pane {
    pub fn state(&self) -> &str {
        match self.event.split_once(':') {
            Some((state @ ("working" | "waiting" | "done" | "error"), id)) if valid(id) => state,
            _ => "",
        }
    }
}

pub fn valid(s: &str) -> bool {
    !s.is_empty() && s.len() <= 128 && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub fn destination(s: &str) -> bool {
    match s.split_once('@') {
        Some((user,host)) => valid(user) && valid(host),
        None => valid(s),
    }
}

fn parse(line: &str) -> Option<Pane> {
    let mut fields = line.splitn(6, ' ');
    Some(Pane {
        server: fields.next()?.parse().ok()?,
        session: fields.next()?.strip_prefix('$')?.parse().ok()?,
        window: fields.next()?.strip_prefix('@')?.parse().ok()?,
        pane: fields.next()?.strip_prefix('%')?.parse().ok()?,
        event: fields.next()?.chars().take(150).collect(),
        title: fields.next()?.chars().filter(|c| !c.is_control()).take(120).collect(),
    })
}

pub const LIST: &str = "list-panes -a -F '#{pid} #{session_id} #{window_id} #{pane_id} #{@muxroost} #{session_name} #{pane_current_command}'";

impl Host {
    pub fn base(&self) -> String {
        assert!(destination(&self.alias));
        match &self.socket {
            Some(s) => { assert!(valid(s)); format!("tmux -L {s}") }
            None => "tmux".into(),
        }
    }

    pub fn attach(&self, p: &Pane) -> String {
        format!("test \"$({} display-message -p -t '${}' '#{{pid}}')\" = {} && {} attach-session -t '${}'", self.base(), p.session, p.server, self.base(), p.session)
    }

    pub async fn run(&self, op: &str) -> Result<String, String> {
        self.execute("ssh", op).await
    }

    async fn execute(&self, executable: &str, op: &str) -> Result<String, String> {
        let request = async {
            let mut child = Command::new(executable)
                .args(["-T","-oRemoteCommand=none","-oBatchMode=yes","-oStrictHostKeyChecking=yes","-oConnectTimeout=5",
                    "-oClearAllForwardings=yes","-oForwardAgent=no","--",&self.alias,
                    &format!("{} {op}",self.base())])
                .kill_on_drop(true).stdin(Stdio::null()).stdout(Stdio::piped())
                .stderr(Stdio::piped()).spawn().map_err(|_| "Cannot start ssh")?;
            let mut out = Vec::new();
            let mut err = Vec::new();
            let mut stdout = child.stdout.take().unwrap().take(65537);
            let mut stderr = child.stderr.take().unwrap().take(4096);
            tokio::try_join!(stdout.read_to_end(&mut out),stderr.read_to_end(&mut err))
                .map_err(|_| "SSH read failed")?;
            drop(stdout);
            drop(stderr);
            if out.len()>65536 { return Err("Output exceeded 64 KiB".to_string()); }
            let status = child.wait().await.map_err(|_| "SSH failed")?;
            if !status.success() {
                let raw = String::from_utf8_lossy(&err);
                let reason = crate::connect::failure(&raw, status.code());
                let details: String = raw.chars()
                    .filter(|c| !c.is_control() || *c == '\n')
                    .take(1024).collect();
                return Err(format!("{reason}\nExit {status}\n{}", details.trim()));
            }
            Ok(String::from_utf8_lossy(&out).into_owned())
        };
        timeout(Duration::from_secs(8),request).await.map_err(|_| "SSH timed out".to_string())?
    }

    pub async fn list(&self) -> Result<Vec<Pane>,String> {
        let data = self.run(LIST).await?;
        if data.trim().is_empty() { return Err("Unexpected inventory".into()); }
        data.lines().map(|l|parse(l).ok_or_else(|| "Unexpected inventory".to_string())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn untrusted_names() {
        for s in ["-oProxyCommand", "a;id", "bad host", "", "a\nb", "$(cmd)"] { assert!(!valid(s)); }
        assert!(destination("dev@build"));
        assert!(!destination("dev@-flag"));
        assert!(!destination("dev@host;id"));
        let h=Host{alias:"dev-host".into(),socket:Some("work".into())};
        let p=parse("123 $2 @1 %3  name with spaces bash").unwrap();
        assert!(h.attach(&p).ends_with("tmux -L work attach-session -t '$2'"));
        assert!(parse("123 $2; @1 %3 shell").is_none());
    }
}

#[cfg(test)]
#[tokio::test]
async fn background_probe() {
    let host = Host { alias: "fixture".into(), socket: None };
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/mock-ssh.sh");
    let mut test = Host { alias: "fixture".into(), socket: None };
    let rows = host.execute(fixture, LIST).await.unwrap();
    assert_eq!(parse(rows.trim()).unwrap().pane, 3);
    test.alias = "offline".into();
    let err = test.execute(fixture, LIST).await.unwrap_err();
    assert!(err.starts_with("Unknown SSH host\n") && err.contains("Could not resolve hostname"));
}
