"""Monitor a real MuxRoost process against a private, disposable tmux server."""
import argparse
import math
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
from tempfile import TemporaryDirectory


def sample(pid):
    # BSD ps includes fractional CPU seconds. Linux ps rounds to whole seconds.
    rss, cpu = subprocess.check_output(
        ["ps", "-p", str(pid), "-o", "rss=", "-o", "time="], text=True
    ).split()
    if Path("/proc/self/stat").exists():
        fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
        seconds = (int(fields[11]) + int(fields[12])) / os.sysconf("SC_CLK_TCK")
    else:
        seconds = 0
        for part in cpu.split(":"):
            seconds = seconds * 60 + float(part)
    return int(rss), seconds


def run(args, root):
    env = dict(os.environ, HOME=str(root), XDG_CONFIG_HOME=str(root / "config"),
               XDG_DATA_HOME=str(root / "data"), XDG_CACHE_HOME=str(root / "cache"),
               XDG_STATE_HOME=str(root / "state"), LC_ALL="C", SHELL="/bin/sh")
    for key in ("TMUX", "TMUX_PANE"):
        env.pop(key, None)
    server = ["tmux", "-f", "/dev/null", "-S", str(root / "socket")]

    def mux(*cmd):
        return subprocess.check_output(server + list(cmd), env=env, text=True, timeout=10)

    def jobs():
        panes = mux("list-panes", "-a", "-F", "#{pane_id} #{pane_pid} #{pane_dead}")
        rows = panes.splitlines()
        if len(rows) != 30 or any(not row.endswith(" 0") for row in rows):
            raise RuntimeError("Expected 30 live jobs")
        return sorted(rows)

    # Log counts only. The app uses this wrapper, fixture commands bypass it.
    wrapper = root / "tmux"
    wrapper.write_text(f"""#!/bin/sh
set -eu
if [ "$1" = -u ] && [ "$2" = list-panes ]; then
    tmux -S {root}/socket "$@" > {root}/rows
    wc -l < {root}/rows >> {root}/counts
    cat {root}/rows
else
    exec tmux -S {root}/socket "$@"
fi
""")
    wrapper.chmod(0o700)
    config = root / "hosts.toml"
    config.write_text(f'[[hosts]]\nalias = ":local"\ntmux_path = "{wrapper}"\n')
    counts = root / "counts"
    counts.touch()
    try:
        job = f"exec sleep {args.seconds + 300}"
        mux("new-session", "-d", "-s", "soak", job)
        for _ in range(29):
            mux("new-window", "-d", "-t", "soak", job)
        before = jobs()
        probe = ["list-panes", "-a", "-F", "#{pane_id}\t#{session_name}"]
        for flags in ([], ["-u"]):
            tabs = mux(*flags, *probe).count("\t")
            print(f"C locale inventory delimiters with {flags or 'default'}: {tabs}", flush=True)
            if flags and tabs != 30:
                raise RuntimeError("tmux lost inventory field separators")
        start = time.monotonic()
        app = subprocess.Popen([args.binary, config], env=env)
        try:
            while "30" not in counts.read_text().split():
                if app.poll() is not None or time.monotonic() - start > 30:
                    raise RuntimeError("App did not query all 30 panes")
                time.sleep(0.05)
            print(f"First inventory query completed in {time.monotonic()-start:.2f}s", flush=True)
            if args.x11:
                subprocess.run(["xdotool", "search", "--sync", "--onlyvisible",
                                "--name", "MuxRoost"], check=True, timeout=30)
            time.sleep(5)
            start = time.monotonic()
            rss, baseline = sample(app.pid)
            print("elapsed_s,rss_kib,cumulative_cpu_pct,inventory_queries", flush=True)
            print(f"0,{rss},0,{len(counts.read_text().split())}", flush=True)
            last_poll = counts.stat().st_mtime_ns
            samples = math.ceil(args.seconds / 60)
            for index in range(1, samples + 1):
                deadline = start + args.seconds * index / samples
                time.sleep(max(0, deadline - time.monotonic()))
                if app.poll() is not None or jobs() != before:
                    raise RuntimeError("App exited or jobs changed")
                rss, cpu = sample(app.pid)
                elapsed = time.monotonic() - start
                if counts.stat().st_mtime_ns == last_poll:
                    print(f"Inventory stalled after {elapsed:.2f}s, CPU seconds {cpu-baseline:.2f}, RSS {rss} KiB", flush=True)
                    if args.x11:
                        subprocess.run(["wmctrl", "-lp"])
                        subprocess.run(["ps", "-p", str(app.pid), "-o", "stat,wchan,etime"])
                    raise RuntimeError("Inventory polling stalled")
                last_poll = counts.stat().st_mtime_ns
                queries = counts.read_text().split()
                if set(queries) != {"30"}:
                    raise RuntimeError("Incomplete inventory")
                print(f"{elapsed:.2f},{rss},{100*(cpu-baseline)/elapsed:.3f},{len(queries)}", flush=True)
        finally:
            app.terminate()
            try:
                app.wait(timeout=5)
            except subprocess.TimeoutExpired:
                app.kill()
                app.wait()
        if jobs() != before:
            raise RuntimeError("Original jobs did not survive app exit")
        print("All 30 jobs survived app termination")
    finally:
        subprocess.run(server + ["kill-server"], env=env, stderr=subprocess.DEVNULL, timeout=10)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--seconds", type=int, default=300)
    parser.add_argument("--x11", action="store_true", help="require a visible window on private Xvfb")
    args = parser.parse_args()
    if args.seconds < 10:
        parser.error("sample for at least 10 seconds")
    signal.signal(signal.SIGTERM, lambda *_: sys.exit(1))
    with TemporaryDirectory(dir="/tmp", prefix="muxroost-") as work:
        run(args, Path(work))
