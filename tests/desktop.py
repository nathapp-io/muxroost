"""Run under a private Xvfb display and D-Bus session, never on a real desktop."""
import os
import subprocess
import sys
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
