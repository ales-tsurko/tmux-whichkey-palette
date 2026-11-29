//! Normalisation and matching of tmux-style key names.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// A key as written in configuration or reported by tmux.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    display: String,
    code: Option<KeyCode>,
    modifiers: KeyModifiers,
}

impl Key {
    /// Parse a tmux key string such as `C-a`, `Space`, or `M-T`.
    pub(crate) fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let (modifiers, token) = split_modifiers(trimmed);
        let code = code_for(token);
        let display = display_for(token, modifiers);
        Self {
            display,
            code,
            modifiers,
        }
    }

    /// The compact label shown in a keycap.
    pub(crate) fn display(&self) -> &str {
        &self.display
    }

    /// Whether this key describes a single terminal key that can be matched
    /// directly against a crossterm event.
    pub(crate) fn is_direct(&self) -> bool {
        self.code.is_some()
    }

    /// Match a crossterm key event.
    pub(crate) fn matches(&self, event: &KeyEvent) -> bool {
        let Some(code) = &self.code else {
            return false;
        };
        if code != &event.code {
            return false;
        }
        let relevant = KeyModifiers::CONTROL | KeyModifiers::ALT;
        (self.modifiers & relevant) == (event.modifiers & relevant)
    }
}

fn split_modifiers(raw: &str) -> (KeyModifiers, &str) {
    let mut modifiers = KeyModifiers::NONE;
    let mut token = raw;
    while let Some((head, rest)) = token.split_once('-') {
        let modifier = match head.to_ascii_lowercase().as_str() {
            "c" | "ctrl" | "control" => KeyModifiers::CONTROL,
            "m" | "alt" | "meta" => KeyModifiers::ALT,
            "s" | "shift" => KeyModifiers::SHIFT,
            _ => break,
        };
        if rest.is_empty() {
            break;
        }
        modifiers |= modifier;
        token = rest;
    }
    (modifiers, token)
}

fn code_for(token: &str) -> Option<KeyCode> {
    let lower = token.to_ascii_lowercase();
    let code = match lower.as_str() {
        "space" => KeyCode::Char(' '),
        "tab" => KeyCode::Tab,
        "btab" | "backtab" => KeyCode::BackTab,
        "enter" | "return" => KeyCode::Enter,
        "escape" | "esc" => KeyCode::Esc,
        "backspace" | "bspace" => KeyCode::Backspace,
        "delete" | "dc" => KeyCode::Delete,
        "insert" | "ic" => KeyCode::Insert,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" | "ppage" | "pgup" => KeyCode::PageUp,
        "pagedown" | "npage" | "pgdn" => KeyCode::PageDown,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        _ => {
            if let Some(number) = lower.strip_prefix('f').and_then(|n| n.parse::<u8>().ok()) {
                if (1..=12).contains(&number) {
                    KeyCode::F(number)
                } else {
                    return char_code(token);
                }
            } else {
                return char_code(token);
            }
        }
    };
    Some(code)
}

fn char_code(token: &str) -> Option<KeyCode> {
    let mut chars = token.chars();
    let first = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(KeyCode::Char(first))
}

fn display_for(token: &str, modifiers: KeyModifiers) -> String {
    let base = match token.to_ascii_lowercase().as_str() {
        "space" => "space".to_owned(),
        "tab" => "tab".to_owned(),
        "btab" | "backtab" => "shift-tab".to_owned(),
        "enter" | "return" => "enter".to_owned(),
        "escape" | "esc" => "esc".to_owned(),
        "backspace" | "bspace" => "backspace".to_owned(),
        "delete" | "dc" => "delete".to_owned(),
        "insert" | "ic" => "insert".to_owned(),
        "pageup" | "ppage" | "pgup" => "page up".to_owned(),
        "pagedown" | "npage" | "pgdn" => "page down".to_owned(),
        "home" => "home".to_owned(),
        "end" => "end".to_owned(),
        "up" => "up".to_owned(),
        "down" => "down".to_owned(),
        "left" => "left".to_owned(),
        "right" => "right".to_owned(),
        _ => token.to_owned(),
    };
    let mut parts = Vec::new();
    if modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("C".to_owned());
    }
    if modifiers.contains(KeyModifiers::ALT) {
        parts.push("M".to_owned());
    }
    if modifiers.contains(KeyModifiers::SHIFT) && base.len() > 1 {
        parts.push("S".to_owned());
    }
    parts.push(base);
    parts.join("-")
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent};

    use super::Key;

    #[test]
    fn parses_tmux_names() {
        assert_eq!(Key::parse("Space").display(), "space");
        assert_eq!(Key::parse("Tab").display(), "tab");
        assert_eq!(Key::parse("C-a").display(), "C-a");
        assert_eq!(Key::parse("C-S-Space").display(), "C-S-space");
    }

    #[test]
    fn matches_plain_and_modified_keys() {
        let plain = Key::parse("l");
        assert!(plain.matches(&KeyEvent::new(
            crossterm::event::KeyCode::Char('l'),
            crossterm::event::KeyModifiers::NONE
        )));

        let ctrl = Key::parse("C-a");
        assert!(ctrl.matches(&KeyEvent::new(
            crossterm::event::KeyCode::Char('a'),
            crossterm::event::KeyModifiers::CONTROL
        )));
        assert!(!ctrl.matches(&KeyEvent::new(
            crossterm::event::KeyCode::Char('a'),
            crossterm::event::KeyModifiers::NONE
        )));
    }

    #[test]
    fn unknown_keys_are_not_direct() {
        assert!(!Key::parse("MouseDown1Pane").is_direct());
    }

    #[test]
    fn parses_every_key_name() {
        let cases = vec![
            ("space", KeyCode::Char(' ')),
            ("tab", KeyCode::Tab),
            ("btab", KeyCode::BackTab),
            ("backtab", KeyCode::BackTab),
            ("enter", KeyCode::Enter),
            ("return", KeyCode::Enter),
            ("escape", KeyCode::Esc),
            ("esc", KeyCode::Esc),
            ("backspace", KeyCode::Backspace),
            ("bspace", KeyCode::Backspace),
            ("delete", KeyCode::Delete),
            ("dc", KeyCode::Delete),
            ("insert", KeyCode::Insert),
            ("ic", KeyCode::Insert),
            ("home", KeyCode::Home),
            ("end", KeyCode::End),
            ("pageup", KeyCode::PageUp),
            ("ppage", KeyCode::PageUp),
            ("pgup", KeyCode::PageUp),
            ("pagedown", KeyCode::PageDown),
            ("npage", KeyCode::PageDown),
            ("pgdn", KeyCode::PageDown),
            ("up", KeyCode::Up),
            ("down", KeyCode::Down),
            ("left", KeyCode::Left),
            ("right", KeyCode::Right),
            ("f1", KeyCode::F(1)),
            ("f12", KeyCode::F(12)),
            ("a", KeyCode::Char('a')),
        ];
        for (raw, code) in cases {
            let key = Key::parse(raw);
            assert_eq!(key.code, Some(code), "{raw}");
            assert!(key.is_direct(), "{raw}");
        }
        assert_eq!(Key::parse("f13").code, None);
        assert_eq!(Key::parse("f0").code, None);
        assert_eq!(Key::parse("abc").code, None);
        assert_eq!(Key::parse("S-home").display(), "S-home");
        assert_eq!(Key::parse("C-M-S-space").display(), "C-M-S-space");
        assert_eq!(Key::parse("S-a").display(), "a");
    }
}
