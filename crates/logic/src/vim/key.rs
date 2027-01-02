#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyCode {
    Char(char),
    Escape,
    Enter,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub code: KeyCode,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub cmd: bool,
}

impl Key {
    pub fn char(c: char) -> Key {
        Key::named(KeyCode::Char(c))
    }

    pub fn named(code: KeyCode) -> Key {
        Key { code, ctrl: false, shift: false, alt: false, cmd: false }
    }

    pub fn ctrl(c: char) -> Key {
        Key { ctrl: true, ..Key::char(c) }
    }

    pub fn typed(name: &str, typed: Option<&str>, ctrl: bool, shift: bool, alt: bool, cmd: bool) -> Option<Key> {
        if let Some(code) = named(name) {
            return Some(Key { code, ctrl, shift, alt, cmd });
        }
        let plain = |c: &str| alt && c.to_lowercase() == name.to_lowercase();
        let typed = typed.filter(|&c| !plain(c) && !(alt && name == "space" && c == " "));
        if let (Some(c), false, false) = (typed.and_then(single).filter(|c| !c.is_control()), ctrl, cmd) {
            return Some(Key::char(c));
        }
        let c = if name == "space" { ' ' } else { single(name)? };
        let c = if shift && !ctrl { c.to_uppercase().next().unwrap_or(c) } else { c };
        Some(Key { code: KeyCode::Char(c), ctrl, shift: false, alt, cmd })
    }
}

fn single(s: &str) -> Option<char> {
    let mut chars = s.chars();
    chars.next().filter(|_| chars.next().is_none())
}

fn named(name: &str) -> Option<KeyCode> {
    Some(match name {
        "escape" => KeyCode::Escape,
        "enter" => KeyCode::Enter,
        "tab" => KeyCode::Tab,
        "backspace" => KeyCode::Backspace,
        "delete" => KeyCode::Delete,
        "left" => KeyCode::Left,
        "right" => KeyCode::Right,
        "up" => KeyCode::Up,
        "down" => KeyCode::Down,
        "home" => KeyCode::Home,
        "end" => KeyCode::End,
        "pageup" => KeyCode::PageUp,
        "pagedown" => KeyCode::PageDown,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_keystroke_becomes_the_character_it_types() {
        let plain = |name, typed| Key::typed(name, typed, false, false, false, false);
        assert_eq!(plain("a", Some("a")), Some(Key::char('a')));
        assert_eq!(plain("space", Some(" ")), Some(Key::char(' ')));
        assert_eq!(plain("escape", None), Some(Key::named(KeyCode::Escape)));
        assert_eq!(plain("enter", Some("\n")), Some(Key::named(KeyCode::Enter)));
        assert_eq!(plain("f5", None), None);
        assert_eq!(Key::typed("a", Some("A"), false, true, false, false), Some(Key::char('A')));
        assert_eq!(Key::typed("a", None, false, true, false, false), Some(Key::char('A')));
        assert_eq!(Key::typed("5", Some("{"), false, false, true, false), Some(Key::char('{')));
        assert_eq!(Key::typed("b", Some("b"), false, false, true, false), Some(Key { alt: true, ..Key::char('b') }));
        assert_eq!(Key::typed("r", None, true, false, false, false), Some(Key::ctrl('r')));
        let save = Key::typed("s", None, false, false, false, true).unwrap();
        assert!(save.cmd && save.code == KeyCode::Char('s'));
    }
}
