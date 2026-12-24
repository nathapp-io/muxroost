"""Run under a private Xvfb display and D-Bus session, never on a real desktop."""
import os
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory
from contextlib import contextmanager


@contextmanager
def helper(keys):
    with subprocess.Popen(
        [sys.argv[1], "--desktop-bridge", "tray", keys],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True,
    ) as child:
        try:
            child.stdin.write("attention\t!1\t-\t1 alert\tmini\tOpen Mini\tquit\tQuit MuxRoost\n")
            child.stdin.flush()
            yield child
        finally:
            child.stdin.close()
            try:
                assert child.wait(timeout=4) == 0
            except subprocess.TimeoutExpired:
                child.kill()
                raise


def expect(child, prefix):
    for line in child.stdout:
        print(line.strip(), flush=True)
        if line.startswith(prefix):
            return
        if not line.startswith("tray No panel watcher"):
            raise AssertionError(f"Unexpected desktop response: {line!r}")
    raise AssertionError(f"Desktop helper exited before {prefix!r}")


if os.environ.get("MUXROOST_TEST_XVFB") != "1":
    sys.exit("Use the dedicated Xvfb command in the CI workflow.")

with helper("MP") as first:
    expect(first, "keys Global shortcuts registered")
    with helper("MP") as second:
        expect(second, "keys Shortcut already taken")
    for letter, event in [("m", "toggle"), ("p", "pin")]:
        subprocess.run(["xdotool", "key", "ctrl+alt+" + letter], check=True)
        expect(first, event)
with helper("MP") as reopened:
    expect(reopened, "keys Global shortcuts registered")


def wait_for(label, check):
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.1)
    raise AssertionError(f"Timed out waiting for {label}")


def output(*args):
    return subprocess.check_output(args, text=True, timeout=8).strip()


def xdo(*args):
    return output("xdotool", *args)


@contextmanager
def running(*args):
    child = subprocess.Popen(args)
    try:
        yield
    finally:
        child.terminate()
        child.wait(timeout=5)


def check_focus(folder):
    # Make a second client receive actual keystrokes during polling and mode changes.
    typed = folder / "typed"
    config = folder / "local.toml"
    config.write_text('[[hosts]]\nalias = ":local"\nsocket = "p0"\n')
    storage = folder / "muxroost"
    storage.mkdir()
    (storage / "app.ron").write_text(
        '{"prefs-v1":"(global_shortcuts:true,tray:false,interval:2)"}'
    )
    with running(sys.argv[1], config), running(
        "xterm", "-T", "TypingTarget", "-e", "sh", "-c", 'cat > "$1"', "sh", typed
    ):
        panel = xdo("search", "--sync", "--onlyvisible", "--name", "^MuxRoost$").splitlines()[0]
        target = xdo("search", "--sync", "--onlyvisible", "--name", "^TypingTarget$").splitlines()[0]
        wait_for("xterm input", typed.exists)
        xdo("windowactivate", "--sync", target)

        def pinned():
            return "_NET_WM_STATE_ABOVE" in output("xprop", "-id", panel, "_NET_WM_STATE")

        def width():
            geometry = xdo("getwindowgeometry", "--shell", panel)
            return int(dict(line.split("=", 1) for line in geometry.splitlines())["WIDTH"])

        def type_word(word):
            assert xdo("getactivewindow") == target, f"Focus lost before {word}"
            xdo("type", word)
            xdo("key", "Return")

        type_word("before")
        time.sleep(2.5)  # Let a local inventory refresh while the other client has focus.
        xdo("key", "ctrl+alt+m")
        wait_for("Mini", lambda: width() <= 400)
        type_word("mini")
        xdo("key", "ctrl+alt+p")
        wait_for("pin", pinned)
        type_word("pinned")
        output("wmctrl", "-i", "-r", target, "-b", "add,fullscreen")
        wait_for("fullscreen", lambda: "_NET_WM_STATE_FULLSCREEN" in
                 output("xprop", "-id", target, "_NET_WM_STATE"))
        type_word("fullscreen")
        xdo("key", "ctrl+alt+p")
        wait_for("unpin", lambda: not pinned())
        xdo("key", "ctrl+alt+m")
        wait_for("dashboard", lambda: width() > 400)
        type_word("expanded")
        xdo("windowminimize", panel)
        wait_for("minimize", lambda: "_NET_WM_STATE_HIDDEN" in
                 output("xprop", "-id", panel, "_NET_WM_STATE"))
        xdo("windowactivate", "--sync", panel)
        wait_for("restore", lambda: xdo("getactivewindow") == panel)
        wait_for("uninterrupted typing", lambda: typed.read_text().splitlines() ==
                 ["before", "mini", "pinned", "fullscreen", "expanded"])
        print("X11 focus, typing and pinning passed", flush=True)


with TemporaryDirectory() as directory:
    os.environ.update(XDG_DATA_HOME=directory, HOME=directory, TMUX_TMPDIR=directory)
    os.environ.pop("TMUX", None)
    mux = ["tmux", "-L", "p0", "-f", "/dev/null"]
    subprocess.run([*mux, "new-session", "-d", "-s", "fixture", "sleep 60"], check=True)
    try:
        with running("openbox", "--sm-disable"):
            wait_for("window manager", lambda: "window id #" in output("xprop", "-root", "_NET_SUPPORTING_WM_CHECK"))
            check_focus(Path(directory))
    finally:
        subprocess.run([*mux, "kill-server"], check=False)
