//! Reserved shortcuts: keys the app keeps even while a page has keyboard focus.
//!
//! WebView2 offers every Ctrl/Alt combination, function key and Escape to the
//! host (AcceleratorKeyPressed) before the page sees it. The native layer turns
//! that into a [`KeyInput`]; [`match_reserved`] decides, purely, whether the key
//! belongs to the app.

use std::fmt;

/// A shortcut in GPUI's keystroke spelling, for example `ctrl-shift-p`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows virtual-key code.
    pub vk: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutError(pub String);

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "unknown shortcut: {}", self.0)
    }
}

impl std::error::Error for ShortcutError {}

impl Shortcut {
    /// Parse `ctrl-shift-p`, `alt-1`, `f5`, `alt-left`, `ctrl-tab`, `ctrl-=`.
    pub fn parse(text: &str) -> Result<Self, ShortcutError> {
        let err = || ShortcutError(text.to_string());
        let lower = text.trim().to_ascii_lowercase();
        if lower.is_empty() {
            return Err(err());
        }
        // A trailing "-" is the minus key itself ("ctrl--").
        let (mods, key) = match lower.strip_suffix("--") {
            Some(rest) => (rest, "-"),
            None if lower == "-" => ("", "-"),
            None => match lower.rsplit_once('-') {
                Some((m, k)) => (m, k),
                None => ("", lower.as_str()),
            },
        };
        let mut s = Shortcut { ctrl: false, alt: false, shift: false, win: false, vk: 0 };
        for m in mods.split('-').filter(|m| !m.is_empty()) {
            match m {
                "ctrl" | "control" => s.ctrl = true,
                "alt" | "option" => s.alt = true,
                "shift" => s.shift = true,
                "win" | "super" | "cmd" | "platform" => s.win = true,
                _ => return Err(err()),
            }
        }
        s.vk = vk_for(key).ok_or_else(err)?;
        Ok(s)
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [(self.ctrl, "ctrl-"), (self.alt, "alt-"), (self.shift, "shift-"), (self.win, "win-")] {
            if on {
                f.write_str(name)?;
            }
        }
        match key_name(self.vk) {
            Some(name) => f.write_str(&name),
            None => write!(f, "vk{:#04x}", self.vk),
        }
    }
}

/// Virtual-key codes (winuser.h).
pub mod vk {
    pub const BACK: u32 = 0x08;
    pub const TAB: u32 = 0x09;
    pub const RETURN: u32 = 0x0D;
    pub const SHIFT: u32 = 0x10;
    pub const CONTROL: u32 = 0x11;
    pub const MENU: u32 = 0x12;
    pub const ESCAPE: u32 = 0x1B;
    pub const SPACE: u32 = 0x20;
    pub const PRIOR: u32 = 0x21;
    pub const NEXT: u32 = 0x22;
    pub const END: u32 = 0x23;
    pub const HOME: u32 = 0x24;
    pub const LEFT: u32 = 0x25;
    pub const UP: u32 = 0x26;
    pub const RIGHT: u32 = 0x27;
    pub const DOWN: u32 = 0x28;
    pub const DELETE: u32 = 0x2E;
    pub const LWIN: u32 = 0x5B;
    pub const RWIN: u32 = 0x5C;
    pub const F1: u32 = 0x70;
    pub const OEM_1: u32 = 0xBA; // ;:
    pub const OEM_PLUS: u32 = 0xBB; // =+
    pub const OEM_COMMA: u32 = 0xBC;
    pub const OEM_MINUS: u32 = 0xBD;
    pub const OEM_PERIOD: u32 = 0xBE;
    pub const OEM_2: u32 = 0xBF; // /?
    pub const OEM_3: u32 = 0xC0; // `~
    pub const OEM_4: u32 = 0xDB; // [{
    pub const OEM_5: u32 = 0xDC; // \|
    pub const OEM_6: u32 = 0xDD; // ]}
    pub const OEM_7: u32 = 0xDE; // '"
}

fn vk_for(key: &str) -> Option<u32> {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.clone().next()) {
        if c.is_ascii_alphanumeric() {
            return Some(c.to_ascii_uppercase() as u32);
        }
        return Some(match c {
            ';' => vk::OEM_1,
            '=' => vk::OEM_PLUS,
            ',' => vk::OEM_COMMA,
            '-' => vk::OEM_MINUS,
            '.' => vk::OEM_PERIOD,
            '/' => vk::OEM_2,
            '`' => vk::OEM_3,
            '[' => vk::OEM_4,
            '\\' => vk::OEM_5,
            ']' => vk::OEM_6,
            '\'' => vk::OEM_7,
            _ => return None,
        });
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(vk::F1 + n - 1);
    }
    Some(match key {
        "backspace" => vk::BACK,
        "tab" => vk::TAB,
        "enter" => vk::RETURN,
        "escape" | "esc" => vk::ESCAPE,
        "space" => vk::SPACE,
        "pageup" => vk::PRIOR,
        "pagedown" => vk::NEXT,
        "end" => vk::END,
        "home" => vk::HOME,
        "left" => vk::LEFT,
        "up" => vk::UP,
        "right" => vk::RIGHT,
        "down" => vk::DOWN,
        "delete" => vk::DELETE,
        _ => return None,
    })
}

fn key_name(code: u32) -> Option<String> {
    if (u32::from(b'0')..=u32::from(b'9')).contains(&code) || (u32::from(b'A')..=u32::from(b'Z')).contains(&code) {
        return char::from_u32(code).map(|c| c.to_ascii_lowercase().to_string());
    }
    if (vk::F1..vk::F1 + 24).contains(&code) {
        return Some(format!("f{}", code - vk::F1 + 1));
    }
    let name = match code {
        vk::BACK => "backspace",
        vk::TAB => "tab",
        vk::RETURN => "enter",
        vk::ESCAPE => "escape",
        vk::SPACE => "space",
        vk::PRIOR => "pageup",
        vk::NEXT => "pagedown",
        vk::END => "end",
        vk::HOME => "home",
        vk::LEFT => "left",
        vk::UP => "up",
        vk::RIGHT => "right",
        vk::DOWN => "down",
        vk::DELETE => "delete",
        vk::OEM_1 => ";",
        vk::OEM_PLUS => "=",
        vk::OEM_COMMA => ",",
        vk::OEM_MINUS => "-",
        vk::OEM_PERIOD => ".",
        vk::OEM_2 => "/",
        vk::OEM_3 => "`",
        vk::OEM_4 => "[",
        vk::OEM_5 => "\\",
        vk::OEM_6 => "]",
        vk::OEM_7 => "'",
        _ => return None,
    };
    Some(name.to_string())
}

/// Whether a key event is a press or a release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyPhase {
    Down,
    Up,
}

/// One key event as WebView2 reports it, plus the modifier state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyInput {
    pub vk: u32,
    pub phase: KeyPhase,
    /// Auto-repeat of a key already held down.
    pub repeat: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

/// What to do with a key the page would otherwise get.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyRoute {
    /// Not reserved: the page gets it.
    Page,
    /// Reserved: keep it from the page and run shortcut `index`.
    Run(usize),
    /// Reserved, but only swallow it (its release, or an auto-repeat).
    Swallow,
}

/// Decide where a key goes. Modifiers must match exactly, so `ctrl-tab` and
/// `ctrl-shift-tab` are different shortcuts. A held shortcut runs once.
pub fn match_reserved(reserved: &[Shortcut], key: &KeyInput) -> KeyRoute {
    if matches!(key.vk, vk::SHIFT | vk::CONTROL | vk::MENU | vk::LWIN | vk::RWIN) {
        return KeyRoute::Page;
    }
    let found = reserved.iter().position(|s| {
        s.vk == key.vk && s.ctrl == key.ctrl && s.alt == key.alt && s.shift == key.shift && s.win == key.win
    });
    match (found, key.phase, key.repeat) {
        (None, _, _) => KeyRoute::Page,
        (Some(i), KeyPhase::Down, false) => KeyRoute::Run(i),
        (Some(_), _, _) => KeyRoute::Swallow,
    }
}

/// The browser's own shortcuts, handled by the view itself.
pub const BROWSER_SHORTCUTS: &[(&str, BrowserKey)] = &[
    ("ctrl-l", BrowserKey::FocusAddress),
    ("alt-d", BrowserKey::FocusAddress),
    ("f5", BrowserKey::Reload),
    ("ctrl-r", BrowserKey::Reload),
    ("alt-left", BrowserKey::Back),
    ("alt-right", BrowserKey::Forward),
];

/// Escape is deliberately not here: pages need it (dialogs, full screen).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrowserKey {
    FocusAddress,
    Reload,
    Back,
    Forward,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn down(vk: u32, ctrl: bool, alt: bool, shift: bool) -> KeyInput {
        KeyInput { vk, phase: KeyPhase::Down, repeat: false, ctrl, alt, shift, win: false }
    }

    #[test]
    fn parses_gpui_spelling() {
        let s = Shortcut::parse("ctrl-shift-p").unwrap();
        assert!(s.ctrl && s.shift && !s.alt && !s.win);
        assert_eq!(s.vk, u32::from(b'P'));
        assert_eq!(Shortcut::parse("alt-1").unwrap().vk, u32::from(b'1'));
        assert_eq!(Shortcut::parse("F5").unwrap().vk, vk::F1 + 4);
        assert_eq!(Shortcut::parse("alt-left").unwrap().vk, vk::LEFT);
        assert_eq!(Shortcut::parse("ctrl-tab").unwrap().vk, vk::TAB);
        assert_eq!(Shortcut::parse("ctrl-=").unwrap().vk, vk::OEM_PLUS);
        assert_eq!(Shortcut::parse("ctrl--").unwrap().vk, vk::OEM_MINUS);
        assert_eq!(Shortcut::parse("ctrl-shift-[").unwrap().vk, vk::OEM_4);
        assert!(Shortcut::parse("hyper-x").is_err());
        assert!(Shortcut::parse("ctrl-nope").is_err());
        assert!(Shortcut::parse("f25").is_err());
        assert!(Shortcut::parse("").is_err());
    }

    #[test]
    fn display_round_trips() {
        for text in ["ctrl-shift-p", "alt-1", "f5", "alt-left", "ctrl-tab", "ctrl-w", "ctrl--", "escape"] {
            let s = Shortcut::parse(text).unwrap();
            assert_eq!(s.to_string(), text);
            assert_eq!(Shortcut::parse(&s.to_string()).unwrap(), s);
        }
    }

    #[test]
    fn exact_modifiers_only() {
        let list: Vec<Shortcut> = ["ctrl-w", "ctrl-tab", "ctrl-shift-tab", "ctrl-shift-p", "alt-1", "f5"]
            .iter()
            .map(|s| Shortcut::parse(s).unwrap())
            .collect();
        assert_eq!(match_reserved(&list, &down(u32::from(b'W'), true, false, false)), KeyRoute::Run(0));
        assert_eq!(match_reserved(&list, &down(vk::TAB, true, false, false)), KeyRoute::Run(1));
        assert_eq!(match_reserved(&list, &down(vk::TAB, true, false, true)), KeyRoute::Run(2));
        assert_eq!(match_reserved(&list, &down(u32::from(b'P'), true, false, true)), KeyRoute::Run(3));
        assert_eq!(match_reserved(&list, &down(u32::from(b'1'), false, true, false)), KeyRoute::Run(4));
        assert_eq!(match_reserved(&list, &down(vk::F1 + 4, false, false, false)), KeyRoute::Run(5));
        // Not reserved: plain typing, other combinations, AltGr (ctrl+alt).
        assert_eq!(match_reserved(&list, &down(u32::from(b'W'), false, false, false)), KeyRoute::Page);
        assert_eq!(match_reserved(&list, &down(u32::from(b'P'), true, false, false)), KeyRoute::Page);
        assert_eq!(match_reserved(&list, &down(u32::from(b'W'), true, true, false)), KeyRoute::Page);
        assert_eq!(match_reserved(&list, &down(u32::from(b'C'), true, false, false)), KeyRoute::Page);
        assert_eq!(match_reserved(&list, &down(vk::F1 + 4, false, false, true)), KeyRoute::Page);
    }

    #[test]
    fn repeats_and_releases_are_swallowed_not_run() {
        let list = [Shortcut::parse("ctrl-w").unwrap()];
        let mut k = down(u32::from(b'W'), true, false, false);
        k.repeat = true;
        assert_eq!(match_reserved(&list, &k), KeyRoute::Swallow);
        k.repeat = false;
        k.phase = KeyPhase::Up;
        assert_eq!(match_reserved(&list, &k), KeyRoute::Swallow);
        // Modifier keys alone always go to the page.
        assert_eq!(match_reserved(&list, &down(vk::CONTROL, true, false, false)), KeyRoute::Page);
    }

    #[test]
    fn browser_shortcuts_parse() {
        for (text, _) in BROWSER_SHORTCUTS {
            assert!(Shortcut::parse(text).is_ok(), "{text}");
        }
    }
}
