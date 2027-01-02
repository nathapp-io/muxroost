use eframe::egui::{self, Key};

pub(super) fn encode_key(
    key: Key,
    modifiers: egui::Modifiers,
    application_cursor: bool,
) -> Option<Vec<u8>> {
    // xterm CSI modifier parameter, also understood by tmux.
    let cursor = match key {
        Key::ArrowUp => Some('A'),
        Key::ArrowDown => Some('B'),
        Key::ArrowRight => Some('C'),
        Key::ArrowLeft => Some('D'),
        Key::Home => Some('H'),
        Key::End => Some('F'),
        _ => None,
    };
    let code =
        1 + u8::from(modifiers.shift) + 2 * u8::from(modifiers.alt) + 4 * u8::from(modifiers.ctrl);
    if let Some(direction) = cursor {
        return Some(
            if code == 1 && application_cursor {
                format!("\x1bO{direction}")
            } else if code == 1 {
                format!("\x1b[{direction}")
            } else {
                format!("\x1b[1;{code}{direction}")
            }
            .into_bytes(),
        );
    }
    let edit = match key {
        Key::Insert => Some(2),
        Key::Delete => Some(3),
        Key::PageUp => Some(5),
        Key::PageDown => Some(6),
        _ => None,
    };
    if let Some(n) = edit {
        return Some(
            if code == 1 {
                format!("\x1b[{n}~")
            } else {
                format!("\x1b[{n};{code}~")
            }
            .into_bytes(),
        );
    }
    if key == Key::Space && modifiers.ctrl && !modifiers.alt {
        return Some(vec![0]);
    }
    Some(if modifiers.ctrl && (Key::A..=Key::Z).contains(&key) {
        vec![key as u8 - Key::A as u8 + 1]
    } else {
        let seq = match key {
            Key::F1 => "\x1bOP",
            Key::F2 => "\x1bOQ",
            Key::F3 => "\x1bOR",
            Key::F4 => "\x1bOS",
            Key::F5 => "\x1b[15~",
            Key::F6 => "\x1b[17~",
            Key::F7 => "\x1b[18~",
            Key::F8 => "\x1b[19~",
            Key::F9 => "\x1b[20~",
            Key::F10 => "\x1b[21~",
            Key::F11 => "\x1b[23~",
            Key::F12 => "\x1b[24~",
            Key::Enter => "\r",
            Key::Tab if modifiers.shift => "\x1b[Z",
            Key::Tab => "\t",
            Key::Backspace => "\x7f",
            Key::Escape => "\x1b",
            _ => return None,
        };
        seq.as_bytes().to_vec()
    })
}
