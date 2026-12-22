"""Emit a bounded tmux pane status. Always return success to the invoking hook."""
import os
import re
import subprocess
import sys
import time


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
        subprocess.run(args, timeout=0.5, check=False, stdin=subprocess.DEVNULL,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except (OSError, subprocess.TimeoutExpired):
        pass


if __name__ == "__main__":
    main()
