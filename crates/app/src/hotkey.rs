//! Hotkey strings ("Ctrl+Alt+H") ↔ `RegisterHotKey` modifiers + virtual key.

pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;
pub const MOD_WIN: u32 = 0x8;
pub const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub vk: u32,
}

pub fn parse(s: &str) -> Result<Hotkey, String> {
    let mut modifiers = 0;
    let mut vk = None;
    for part in s.split('+').map(|p| p.trim()).filter(|p| !p.is_empty()) {
        let up = part.to_ascii_uppercase();
        match up.as_str() {
            "CTRL" | "CONTROL" => modifiers |= MOD_CONTROL,
            "ALT" => modifiers |= MOD_ALT,
            "SHIFT" => modifiers |= MOD_SHIFT,
            "WIN" | "SUPER" => modifiers |= MOD_WIN,
            _ => {
                if vk.is_some() {
                    return Err(format!("more than one key in '{s}'"));
                }
                vk = Some(key_code(&up).ok_or_else(|| format!("unknown key '{part}' in '{s}'"))?);
            }
        }
    }
    let vk = vk.ok_or_else(|| format!("no key in '{s}'"))?;
    if modifiers == 0 && !(0x70..=0x87).contains(&vk) {
        return Err(format!("'{s}' needs a modifier (or use an F-key)"));
    }
    Ok(Hotkey { modifiers, vk })
}

fn key_code(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(b[0] as u32);
    }
    if let Some(n) = k.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x70 + n - 1);
        }
    }
    Some(match k {
        "SPACE" => 0x20,
        "PAGEUP" | "PGUP" => 0x21,
        "PAGEDOWN" | "PGDN" => 0x22,
        "END" => 0x23,
        "HOME" => 0x24,
        "INSERT" | "INS" => 0x2D,
        "DELETE" | "DEL" => 0x2E,
        "PAUSE" => 0x13,
        "SCROLLLOCK" => 0x91,
        "NUMPAD0" => 0x60,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_defaults() {
        assert_eq!(
            parse("Ctrl+Alt+H").unwrap(),
            Hotkey {
                modifiers: MOD_CONTROL | MOD_ALT,
                vk: b'H' as u32
            }
        );
        assert_eq!(
            parse(" ctrl + shift + f9 ").unwrap(),
            Hotkey {
                modifiers: MOD_CONTROL | MOD_SHIFT,
                vk: 0x78
            }
        );
        assert_eq!(parse("F10").unwrap().vk, 0x79);
        assert!(parse("H").is_err());
        assert!(parse("Ctrl+Alt").is_err());
        assert!(parse("Ctrl+Foo").is_err());
        assert!(parse("Ctrl+A+B").is_err());
    }
}
