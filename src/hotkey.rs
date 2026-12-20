use global_hotkey::hotkey::{Code, HotKey, Modifiers};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedHotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    pub key_label: String,
    pub code: Code,
}

impl ParsedHotkey {
    pub fn canonical(&self) -> String {
        let mut parts = Vec::with_capacity(5);
        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.super_key {
            parts.push("Super");
        }
        parts.push(&self.key_label);
        parts.join("+")
    }

    pub fn to_global_hotkey(&self) -> HotKey {
        let mut mods = Modifiers::empty();
        if self.ctrl {
            mods |= Modifiers::CONTROL;
        }
        if self.alt {
            mods |= Modifiers::ALT;
        }
        if self.shift {
            mods |= Modifiers::SHIFT;
        }
        if self.super_key {
            mods |= Modifiers::SUPER;
        }
        let mods_opt = if mods.is_empty() { None } else { Some(mods) };
        HotKey::new(mods_opt, self.code)
    }
}

fn parse_key_code(token: &str) -> Option<(Code, String)> {
    let upper = token.to_ascii_uppercase();
    let pair = match upper.as_str() {
        "A" => (Code::KeyA, "A"),
        "B" => (Code::KeyB, "B"),
        "C" => (Code::KeyC, "C"),
        "D" => (Code::KeyD, "D"),
        "E" => (Code::KeyE, "E"),
        "F" => (Code::KeyF, "F"),
        "G" => (Code::KeyG, "G"),
        "H" => (Code::KeyH, "H"),
        "I" => (Code::KeyI, "I"),
        "J" => (Code::KeyJ, "J"),
        "K" => (Code::KeyK, "K"),
        "L" => (Code::KeyL, "L"),
        "M" => (Code::KeyM, "M"),
        "N" => (Code::KeyN, "N"),
        "O" => (Code::KeyO, "O"),
        "P" => (Code::KeyP, "P"),
        "Q" => (Code::KeyQ, "Q"),
        "R" => (Code::KeyR, "R"),
        "S" => (Code::KeyS, "S"),
        "T" => (Code::KeyT, "T"),
        "U" => (Code::KeyU, "U"),
        "V" => (Code::KeyV, "V"),
        "W" => (Code::KeyW, "W"),
        "X" => (Code::KeyX, "X"),
        "Y" => (Code::KeyY, "Y"),
        "Z" => (Code::KeyZ, "Z"),
        "0" => (Code::Digit0, "0"),
        "1" => (Code::Digit1, "1"),
        "2" => (Code::Digit2, "2"),
        "3" => (Code::Digit3, "3"),
        "4" => (Code::Digit4, "4"),
        "5" => (Code::Digit5, "5"),
        "6" => (Code::Digit6, "6"),
        "7" => (Code::Digit7, "7"),
        "8" => (Code::Digit8, "8"),
        "9" => (Code::Digit9, "9"),
        "F1" => (Code::F1, "F1"),
        "F2" => (Code::F2, "F2"),
        "F3" => (Code::F3, "F3"),
        "F4" => (Code::F4, "F4"),
        "F5" => (Code::F5, "F5"),
        "F6" => (Code::F6, "F6"),
        "F7" => (Code::F7, "F7"),
        "F8" => (Code::F8, "F8"),
        "F9" => (Code::F9, "F9"),
        "F10" => (Code::F10, "F10"),
        "F11" => (Code::F11, "F11"),
        "F12" => (Code::F12, "F12"),
        "SPACE" => (Code::Space, "Space"),
        "TAB" => (Code::Tab, "Tab"),
        "ENTER" => (Code::Enter, "Enter"),
        "ESC" | "ESCAPE" => (Code::Escape, "Escape"),
        "INSERT" => (Code::Insert, "Insert"),
        "DELETE" | "DEL" => (Code::Delete, "Delete"),
        "HOME" => (Code::Home, "Home"),
        "END" => (Code::End, "End"),
        "PAGEUP" => (Code::PageUp, "PageUp"),
        "PAGEDOWN" => (Code::PageDown, "PageDown"),
        "UP" => (Code::ArrowUp, "Up"),
        "DOWN" => (Code::ArrowDown, "Down"),
        "LEFT" => (Code::ArrowLeft, "Left"),
        "RIGHT" => (Code::ArrowRight, "Right"),
        _ => return None,
    };
    Some((pair.0, pair.1.to_string()))
}

pub fn parse_hotkey(spec: &str) -> Result<ParsedHotkey, String> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return Err("invalid hotkey: empty".to_string());
    }

    let tokens: Vec<&str> = trimmed.split('+').map(str::trim).collect();
    if tokens.iter().any(|t| t.is_empty()) {
        return Err(format!("invalid hotkey: {trimmed}"));
    }

    let (&key_token, mod_tokens) = tokens
        .split_last()
        .ok_or_else(|| format!("invalid hotkey: {trimmed}"))?;

    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;

    for &modifier in mod_tokens {
        match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" | "win" | "meta" => super_key = true,
            _ => return Err(format!("invalid hotkey modifier: {modifier}")),
        }
    }

    let (code, key_label) =
        parse_key_code(key_token).ok_or_else(|| format!("invalid hotkey key: {key_token}"))?;

    Ok(ParsedHotkey {
        ctrl,
        alt,
        shift,
        super_key,
        key_label,
        code,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_modifiers_and_key() {
        let hk = parse_hotkey("shift+ctrl+m").expect("valid hotkey");
        assert_eq!(hk.canonical(), "Ctrl+Shift+M");
    }

    #[test]
    fn accepts_function_keys() {
        let hk = parse_hotkey("alt+f9").expect("valid hotkey");
        assert_eq!(hk.canonical(), "Alt+F9");
    }

    #[test]
    fn rejects_unknown_modifier() {
        let err = parse_hotkey("NotAMod+Z").unwrap_err();
        assert_eq!(err, "invalid hotkey modifier: NotAMod");
    }

    #[test]
    fn rejects_unknown_key() {
        let err = parse_hotkey("Ctrl+UnknownKey").unwrap_err();
        assert_eq!(err, "invalid hotkey key: UnknownKey");
    }
}
