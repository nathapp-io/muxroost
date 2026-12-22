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
        let line = line.split('#').next().unwrap_or("").replace('=', " ");
        let mut words = line.split_whitespace();
        if words.next().is_some_and(|k| k.eq_ignore_ascii_case("host")) {
            for name in words.filter(|n| valid(n)) {
                result.push(name.to_owned());
            }
        }
    }
    result.sort_unstable();
    result.dedup();
    result
}

pub fn failure(stderr: &str, exit: Option<i32>) -> &'static str {
    let e = stderr.to_ascii_lowercase();
    if e.contains("host key verification") || e.contains("identification has changed") {
        "SSH host key unverified"
    } else if e.contains("permission denied") && exit == Some(255) {
        "SSH authentication failed"
    } else if e.contains("could not resolve hostname") {
        "Unknown SSH host"
    } else if e.contains("connection refused") {
        "SSH connection refused"
    } else if e.contains("timed out") {
        "SSH timed out"
    } else if e.contains("no server running")
        || e.contains("no sessions")
        || (e.contains("connecting to") && e.contains("no such file"))
    {
        "No server"
    } else if exit == Some(127) || (e.contains("tmux") && e.contains("not found")) {
        "Remote tmux not found"
    } else if exit == Some(255) {
        "SSH connection failed"
    } else {
        "Remote tmux command failed"
    }
}

pub fn hint(status: &str) -> &'static str {
    match status {
        "SSH host key unverified" => "Verify the server fingerprint in a trusted terminal before retrying.",
        "SSH authentication failed" => "Background checks cannot prompt for passwords. Check your SSH agent and key for this host.",
        "Unknown SSH host" => "Check the alias in ~/.ssh/config or enter a hostname.",
        "SSH connection refused" => "Check the SSH port and whether the server accepts connections.",
        "Remote tmux not found" => "SSH reached the host. Run command -v tmux on the server. Install tmux if missing, or set tmux_path in the host config.",
        "Unexpected inventory" => "Unexpected output from the remote shell. Check startup messages and the tmux version.",
        "No server" => "SSH connected. No sessions on this socket. Start one or check your tmux socket name.",
        "SSH timed out" | "SSH connection failed" => "Check the network, VPN or jump host and test SSH in a terminal.",
        "Connecting" | "Online" => "",
        _ => "Run the copied diagnostic command in a terminal to see the exact error.",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_literal_aliases() {
        assert_eq!(
            parse_hosts("Host * !dev *.lan\nhost = build web # prod\nHost web\n HostName private"),
            ["build", "web"]
        );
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
