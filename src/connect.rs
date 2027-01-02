use crate::remote::valid;
use std::{env, fs, path::Path};

pub fn default_terminal() -> String {
    if Path::new("/usr/bin/x-terminal-emulator").is_file() {
        "/usr/bin/x-terminal-emulator".into()
    } else {
        "xterm".into()
    }
}

// Offer only literal Host names. OpenSSH remains responsible for all options,
// matching, includes, proxy commands and host-key verification.
pub fn aliases() -> Vec<String> {
    env::var_os("HOME")
        .and_then(|home| fs::read_to_string(Path::new(&home).join(".ssh/config")).ok())
        .map(|data| parse_hosts(&data))
        .unwrap_or_default()
}

fn parse_hosts(data: &str) -> Vec<String> {
    let mut result = Vec::new();
    for line in data.lines() {
        let line = line.trim_start();
        let Some(end) = line.find(|c: char| c.is_whitespace() || c == '=') else {
            continue;
        };
        if !line[..end].eq_ignore_ascii_case("host") {
            continue;
        }
        // Strip the one optional separator only. Never suggest fragments of a
        // quoted pattern or an option value as separate destinations.
        let args = line[end..].trim_start();
        let args = args.strip_prefix('=').unwrap_or(args);
        if let Some(words) = shlex::split(args) {
            result.extend(words.into_iter().filter(|name| valid(name)));
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

pub fn failure(stderr: &str, exit: Option<i32>) -> &'static str {
    let e = stderr.to_ascii_lowercase();
    if e.contains("host key verification")
        || e.contains("identification has changed")
        || e.contains("revoked host key")
    {
        "SSH host key unverified"
    } else if exit == Some(255)
        && (e.trim() == "permission denied"
            || e.contains("permission denied (")
            || e.lines()
                .any(|line| line.trim_end().ends_with("permission denied."))
            || e.contains("too many authentication failures")
            || e.contains("no supported authentication methods"))
    {
        "SSH authentication failed"
    } else if exit == Some(255)
        && (e.contains("bad configuration option")
            || e.contains("bad owner or permissions on")
            || e.contains("terminating,") && e.contains("bad configuration options"))
    {
        "SSH configuration error"
    } else if e.contains("could not resolve hostname") {
        "Unknown SSH host"
    } else if e.contains("connection refused") {
        "SSH connection refused"
    } else if e.contains("timed out") {
        "SSH timed out"
    } else if exit == Some(255) {
        "SSH connection failed"
    } else {
        tmux_failure(&e, exit, false)
    }
}

pub fn tmux_failure(lowercase: &str, exit: Option<i32>, local: bool) -> &'static str {
    // Only a tmux diagnostic can confirm that sessions ended. SSH and the
    // remote shell share stderr and may each describe unrelated failures.
    if exit == Some(127)
        || lowercase
            .lines()
            .any(|line| line.contains("tmux") && line.contains("not found"))
    {
        if local {
            "Local tmux not found"
        } else {
            "Remote tmux not found"
        }
    } else if exit == Some(1)
        && lowercase.lines().any(|line| {
            let line = line.trim();
            line == "no sessions"
                || line.starts_with("no server running on ")
                || (line.starts_with("error connecting to ")
                    && line.ends_with(" (no such file or directory)"))
        })
    {
        "No server"
    } else if local {
        "Local tmux command failed"
    } else {
        "Remote tmux command failed"
    }
}

pub fn hint(status: &str) -> &'static str {
    match status {
        "SSH host key unverified" => "Verify the server fingerprint in a trusted terminal before retrying.",
        "SSH authentication failed" => "Background checks cannot prompt for passwords. Check your SSH agent and key for this host.",
        "SSH configuration error" => "Check SSH configuration and file permissions before retrying.",
        "Unknown SSH host" => "Check the alias in ~/.ssh/config or enter a hostname.",
        "SSH connection refused" => "Check the SSH port and whether the server accepts connections.",
        "Local tmux not found" => "Run command -v tmux on this computer. Install tmux or choose Edit host → Socket and tmux path to set its executable.",
        "Local tmux timed out" | "Local tmux command failed" => "Check the local socket and executable under Edit host → Socket and tmux path. Connection details includes a diagnostic command.",
        "Remote tmux not found" => "SSH reached the host. Run command -v tmux on the server. Install tmux if missing, or set tmux_path in the host config.",
        "Output exceeded 64 KiB" => "Inventory exceeds 64 KiB. Check shell startup output and the number and length of pane entries.",
        "Unexpected inventory" => "Unexpected output from the shell. Check startup messages and the tmux version.",
        "No server" => "No sessions on this socket. Choose New session to start one, or check the socket name in Edit host.",
        "SSH timed out" | "SSH connection failed" => "Check the network, VPN or jump host and test SSH in a terminal.",
        "Connecting" | "Online" => "",
        _ => "Run the copied diagnostic command in a terminal to see the exact error.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_socket_messages_do_not_suggest_ssh() {
        for (error, code, status) in [
            ("no server running on /tmp/fixture", 1, "No server"),
            ("tmux: not found", 127, "Local tmux not found"),
            ("connection refused", 1, "Local tmux command failed"),
        ] {
            assert_eq!(tmux_failure(error, Some(code), true), status);
            assert!(!hint(status).contains("SSH"));
        }
    }

    #[test]
    fn only_literal_aliases() {
        assert_eq!(
            parse_hosts("Host * !dev *.lan\nhost = build web # prod\nHost web\n HostName private"),
            ["build", "web"]
        );
    }
    #[test]
    fn literal_aliases_do_not_leak_parts_of_an_invalid_pattern() {
        assert_eq!(
            parse_hosts(
                r#"Host="build" 'qa' ok
Host "not an alias" !prod *.lan
Host odd=token
 IdentityFile /private/key"#
            ),
            ["build", "ok", "qa"]
        );
    }

    #[test]
    fn permanent_login_errors_and_transient_transport_errors_are_distinct() {
        for (stderr, expected) in [
            (
                "Received disconnect: Too many authentication failures",
                "SSH authentication failed",
            ),
            (
                "No supported authentication methods available",
                "SSH authentication failed",
            ),
            (
                "WARNING: REVOKED HOST KEY DETECTED!",
                "SSH host key unverified",
            ),
            (
                "Bad configuration option: Broken",
                "SSH configuration error",
            ),
            (
                "ssh: connect to host fixture: Network is unreachable",
                "SSH connection failed",
            ),
            (
                "Control socket connect(/tmp/ssh): Permission denied",
                "SSH connection failed",
            ),
            ("proxy reported no sessions", "SSH connection failed"),
        ] {
            assert_eq!(failure(stderr, Some(255)), expected, "{stderr}");
        }
    }

    #[test]
    fn ssh_warning_does_not_hide_an_empty_socket() {
        let stderr =
            "debug1: optional identity not found\nno server running on /tmp/tmux-501/default";
        assert_eq!(failure(stderr, Some(1)), "No server");
    }

    #[test]
    fn distinguish_ssh_from_tmux() {
        assert_eq!(
            failure("Permission denied (publickey)", Some(255)),
            "SSH authentication failed"
        );
        assert_eq!(
            failure("Host key verification failed.", Some(255)),
            "SSH host key unverified"
        );
        assert_eq!(
            failure(
                "error connecting to /tmp/test (No such file or directory)",
                Some(1)
            ),
            "No server"
        );
        assert_eq!(
            failure("bash: tmux: command not found", Some(127)),
            "Remote tmux not found"
        );
    }
}
