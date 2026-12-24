import importlib.util
import json
import os
import unittest
from pathlib import Path
from unittest.mock import patch

root = Path(__file__).resolve().parents[1] / "integrations" / "v1"
spec = importlib.util.spec_from_file_location("adapter",root / "status.py")
adapter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(adapter)


class StatusTest(unittest.TestCase):
    def test_hooks(self):
        for source in ["codex","claude"]:
            hooks = json.loads((root / (source+".json")).read_text())["hooks"]
            for event, expected in [("SessionStart","idle"),("Stop","idle"),("PostToolUse","working"),("PermissionRequest","waiting"),("UserPromptSubmit","working")]:
                command = hooks[event][0]["hooks"][0]["command"]
                self.assertIn(f" {source} {expected} ", command)
                with patch.dict(os.environ,TMUX="test",TMUX_PANE="%4"), patch("sys.argv",["status",source,expected]), patch("subprocess.run") as run:
                    adapter.main()
                    self.assertEqual(run.call_args.args[0][1:6],["set-option","-p","-t","%4","@muxroost"])
                    self.assertTrue(run.call_args.args[0][-1].startswith(expected+":"+source+"-"))
    def test_untrusted_pane(self):
        with patch.dict(os.environ,TMUX="test",TMUX_PANE="-a"), patch("sys.argv",["status","opencode","waiting"]), patch("subprocess.run") as run:
            adapter.main()
            run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
