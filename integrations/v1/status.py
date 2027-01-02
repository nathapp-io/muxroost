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
    if len(sys.argv) not in (3, 4):
        return
    source, status = sys.argv[1:3]
    token = sys.argv[3] if len(sys.argv) == 4 else None
    if token is not None and (source != "opencode" or status != "clear"):
        return
    if source == "opencode" and status != "clear":
        token = os.environ.get("MUXROOST_OPENCODE_ID")
    if source not in ("codex", "claude", "opencode"):
        return
    if status not in ("working", "waiting", "idle", "error", "clear"):
        return
    pane = os.environ.get("TMUX_PANE", "")
    if not os.environ.get("TMUX") or not re.fullmatch(r"%[0-9]+", pane):
        return
    args = ["tmux", "set-option", "-p", "-t", pane]
    if status == "clear" and token is not None:
        if not re.fullmatch(r"(working|waiting|idle|error):opencode-[0-9]{1,20}", token):
            return
        # Compare and clear on the same tmux connection. Another instance
        # may have taken over the pane since our last event.
        args = ["tmux", "if-shell", "-F", "-t", pane,
                "#{==:#{@muxroost}," + token + "}",
                f"set-option -pu -t {pane} @muxroost"]
    elif status == "clear":
        args.extend(["-u", "@muxroost"])
    else:
        if token is not None and not re.fullmatch(r"[0-9]{1,20}", token):
            return
        args.extend(["@muxroost", f"{status}:{source}-{token or time.time_ns()}"])
    try:
        if source == "codex" and not codex_owns_pane(pane):
            return
        subprocess.run(args, timeout=0.5, check=False, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, ValueError, subprocess.SubprocessError):
        pass


if __name__ == "__main__":
    main()
