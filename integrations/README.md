# Optional pane status integration v1

Install only on a host where you run an agent inside tmux. Requires Python 3 and tmux on the agent's PATH. From this integrations directory, copy the status helper with `mkdir -p ~/.config/muxroost/v1 && cp -n v1/status.py ~/.config/muxroost/v1/`. Inspect an existing helper before replacing it.

In MuxRoost 0.4, **Settings → Agent status and setup** also offers copy buttons for these files. Choose one adapter per agent. Review the example first and keep existing hooks intact.

- **Codex** — Merge the event arrays from [codex.json](v1/codex.json) into the hooks section of your user hooks file. Follow the [Codex hook configuration](https://developers.openai.com/codex/hooks/) for your installed version.
- **Claude Code** — Merge [claude.json](v1/claude.json) into the hooks section in the user settings. See the [hooks reference](https://code.claude.com/docs/en/hooks). Omit unsupported event names.
- **OpenCode** — Copy [muxroost.mjs](v1/muxroost.mjs) to the user plugin directory as `muxroost.js` on releases supporting the event plugin interface. See [plugin discovery](https://opencode.ai/docs/plugins/).

Session start reports idle for Codex and Claude Code. Permission requests report waiting, later tool use reports working, and session end clears the pane marker. Claude Code also reports supported elicitation prompts and turn failures. OpenCode tracks outstanding permissions and questions across sessions within one plugin instance. A child session starting or finishing leaves the parent’s pending request visible. The plugin writes state changes in order and skips repeats. It sends only the agent name and state to the helper.

Restart the agent, review any trust prompts, and run a small turn. Open a preview only if you want to read output. The adapter sends a state and timestamp through a pane option. It does not inspect prompts or terminal output. Stop indicates idle and carries no assertion of success. Very short events may fall between polls. Simultaneous agents in one pane share the last state.

To remove, delete the added hook entries or plugin and restart the agent. Run `tmux set-option -pu @muxroost` in the affected pane to clear stale state. Remove the helper when nothing references it.
