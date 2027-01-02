use crate::remote::{Host, Pane};
use std::{
    os::unix::process::CommandExt,
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

pub(super) fn program(h: &Host) -> &'static str {
    if h.local() {
        "/bin/sh"
    } else {
        "ssh"
    }
}

pub fn args(h: &Host, p: &Pane) -> Vec<String> {
    attach_args(h, h.attach(p))
}

pub(super) fn attach_args(h: &Host, command: String) -> Vec<String> {
    if h.local() {
        return vec!["-c".into(), command];
    }
    let mut args: Vec<_> = h.ssh_port_args().collect();
    args.extend([
        "-tt".into(),
        "-oRemoteCommand=none".into(),
        "-oStrictHostKeyChecking=yes".into(),
        "--".into(),
        h.alias.clone(),
        command,
    ]);
    args
}

pub fn command(h: &Host, p: &Pane) -> String {
    if h.local() {
        return h.attach(p);
    }
    let parts = args(h, p);
    format!(
        "ssh {}",
        shlex::try_join(parts.iter().map(String::as_str)).expect("validated SSH arguments")
    )
}

fn external_command(h: &Host, p: &Pane, terminal: &str, macos: bool) -> Command {
    let mut cmd = if macos {
        let mut c = Command::new("osascript");
        c.args([
            "-e",
            "on run argv",
            "-e",
            "tell application \"Terminal\" to do script (item 1 of argv)",
            "-e",
            "end run",
            "--",
            &command(h, p),
        ]);
        c
    } else {
        let mut c = Command::new(terminal);
        c.args(["-e", program(h)]).args(args(h, p));
        c
    };
    // A new terminal owns its lifetime and must not keep the launcher's pipes open.
    cmd.env_remove("TMUX")
        .env_remove("TMUX_PANE")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0);
    cmd
}

pub(crate) const HANDOFF_ERROR: &str =
    "External terminal could not open the session. Use Copy attach in the preview to run the command yourself.";

pub fn external(
    h: &Host,
    p: &Pane,
    terminal: &str,
    errors: mpsc::Sender<()>,
) -> std::io::Result<()> {
    let cmd = external_command(h, p, terminal, cfg!(target_os = "macos"));
    launch(cmd, errors)
}

fn launch(mut cmd: Command, errors: mpsc::Sender<()>) -> std::io::Result<()> {
    let mut child = cmd.spawn()?;
    let started = std::time::Instant::now();
    thread::spawn(move || {
        // A terminal can exit nonzero long after a successful handoff.
        // osascript exits once Terminal accepts or rejects the request.
        let success = child.wait().is_ok_and(|status| status.success());
        if !success && (cfg!(target_os = "macos") || started.elapsed().as_secs() < 5) {
            let _ = errors.send(());
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adapters_keep_the_same_guarded_destination_as_copy_attach() {
        let host = Host {
            alias: "dev@fixture".into(),
            port: std::num::NonZeroU16::new(2222),
            socket: Some("work".into()),
            tmux_path: None,
        };
        let pane = Pane {
            server: 21,
            started: 10,
            session: 7,
            window: 3,
            pane: 4,
            activity: 1,
            attached: false,
            title: "untrusted $(title)".into(),
            command: "bash".into(),
            work: Default::default(),
            event: String::new(),
        };
        let embedded = host.embedded_attach(&pane);
        assert!(embedded.contains("-T hyperlinks -V"));
        assert_eq!(embedded.matches("attach-session").count(), 1);
        assert!(!embedded.contains("set-hook"));
        assert!(!embedded.contains("set-option"));
        assert!(!embedded.contains("display-message"));
        assert!(shlex::split(&embedded).unwrap()[2].contains("21:10:$7"));
        assert!(!embedded.contains("untrusted"));
        let copied = command(&host, &pane);
        assert!(!copied.contains("hyperlinks"));
        assert!(!copied.contains("untrusted"));
        assert_eq!(shlex::split(&copied).unwrap()[1..], args(&host, &pane));
        let linux = external_command(&host, &pane, "xterm", false);
        assert_eq!(linux.get_program(), "xterm");
        let argv: Vec<_> = linux.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(&argv[..2], ["-e", "ssh"]);
        assert_eq!(&argv[2..], args(&host, &pane));
        let mac = external_command(&host, &pane, "unused", true);
        assert_eq!(mac.get_program(), "osascript");
        let mut argv: Vec<_> = mac.get_args().collect();
        assert_eq!(argv.pop().unwrap(), copied.as_str());
        assert_eq!(argv.pop().unwrap(), "--");
    }

    #[test]
    fn launcher_reports_spawn_and_early_exit_failures() {
        let (tx, rx) = mpsc::channel();
        assert!(launch(Command::new("/missing/muxroost-terminal"), tx.clone()).is_err());
        let mut failed = Command::new("/bin/sh");
        failed.args(["-c", "exit 1"]);
        launch(failed, tx).unwrap();
        rx.recv_timeout(std::time::Duration::from_secs(3)).unwrap();
    }
}
