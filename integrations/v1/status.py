"""Emit a bounded tmux pane status. Always return success to the invoking hook."""
import os
import re
import subprocess
import sys
import time


def codex_owns_pane(pane):
    """A shared Codex server can inherit another client's TMUX and TMUX_PANE."""
    deadline = time.monotonic() + 0.4

    def query(*args):
        return subprocess.check_output(
            args, text=True, stdin=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
            timeout=max(0, deadline - time.monotonic()),
        ).strip()

    pid = os.getppid()
    # Hooks may run under a shell without a controlling terminal. Stop at
    # the nearest Codex process, even if its parent is a TUI with a tty.
    for _ in range(5):
        if pid <= 1:
            return False
        parent, tty, command = query("ps", "-p", str(pid), "-o", "ppid=,tty=,comm=").split(None, 2)
        if os.path.basename(command) == "codex":
            if tty.startswith("?"):
                return False
            if re.fullmatch(r"s[0-9]+", tty):  # macOS short tty
                tty = "tty" + tty
            return query("tmux", "display-message", "-p", "-t", pane, "#{pane_tty}") == "/dev/" + tty
        pid = int(parent)
    return False


def main():
    if len(sys.argv) != 3:
        return
    source, status = sys.argv[1:]
    if source not in ("codex", "claude", "opencode"):
        return
    if status not in ("working", "waiting", "idle", "error", "clear"):
        return
    pane = os.environ.get("TMUX_PANE", "")
    if not os.environ.get("TMUX") or not re.fullmatch(r"%[0-9]+", pane):
        return
    args = ["tmux", "set-option", "-p", "-t", pane]
    if status == "clear":
        args.extend(["-u", "@muxroost"])
    else:
        args.extend(["@muxroost", f"{status}:{source}-{time.time_ns()}"])
    try:
        if source == "codex" and not codex_owns_pane(pane):
            return
        subprocess.run(args, timeout=0.5, check=False, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, ValueError, subprocess.SubprocessError):
        pass


if __name__ == "__main__":
    main()
