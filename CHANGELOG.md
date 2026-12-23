# MuxRoost changelog

## 0.3.0-preview.1

This preview adds a compact terminal for responding to a running session without leaving Mini.

- Press **Ctrl+1** through **Ctrl+9** in Mini, or **Ctrl+click** a session. **Ctrl+Shift+B** returns to the list and keeps the terminal attached. Use Command on macOS.
- Toggle Mini with **Ctrl+Shift+M** and pinning with **Ctrl+Shift+P**. Adjust pinned Mini opacity in Settings.
- Save SSH profiles with a display name, username, optional port and group. Search by display name or address. Automatic SSH reconnection remains opt-in.
- Preview sessions from the redesigned dashboard, open terminal tabs and work in split views. Modified arrow keys now reach the focused terminal.
- Track recent tmux activity alongside explicit agent status. An active session may reflect any terminal activity. A quiet session can still be running a job.
- Protect sessions against termination through MuxRoost and restore saved tab references across app restarts.

### Installation and preview limitations

Download the platform archive and its matching SHA256 file. Follow the installation steps in README.md. The macOS app is ad hoc signed and has no notarization. Pinning and transparency depend on the desktop compositor. Fullscreen, display removal, long-running SSH recovery and extended soak testing remain open.
