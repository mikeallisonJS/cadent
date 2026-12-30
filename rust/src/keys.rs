//! The Linux keycode table: chord parts as X keysyms (`LINUX_KEYCODES` in
//! `cadent/platform/keycodes.py`), and the freedesktop spelling of a chord.

pub const XK_F1: u32 = 0xFFBE;
pub const XK_SHIFT_L: u32 = 0xFFE1;
pub const XK_SHIFT_R: u32 = 0xFFE2;
pub const XK_CONTROL_L: u32 = 0xFFE3;
pub const XK_CONTROL_R: u32 = 0xFFE4;
pub const XK_ALT_L: u32 = 0xFFE9;
pub const XK_ALT_R: u32 = 0xFFEA;
pub const XK_SUPER_L: u32 = 0xFFEB;
pub const XK_SUPER_R: u32 = 0xFFEC;
pub const XK_RETURN: u32 = 0xFF0D;
pub const XK_TAB: u32 = 0xFF09;
pub const UNICODE_KEYSYM_BASE: u32 = 0x0100_0000;

pub type Group = Vec<u32>;

const SIDES: [(&str, u32, u32); 4] = [
    ("ctrl", XK_CONTROL_L, XK_CONTROL_R),
    ("shift", XK_SHIFT_L, XK_SHIFT_R),
    ("alt", XK_ALT_L, XK_ALT_R),
    ("cmd", XK_SUPER_L, XK_SUPER_R),
];

fn modifier_group(part: &str) -> Option<Group> {
    let name = part.strip_prefix('<')?.strip_suffix('>')?;
    for (base, left, right) in SIDES {
        if name == base {
            return Some(vec![left, right]);
        }
        if name == format!("l{base}") || name == format!("{base}_l") {
            return Some(vec![left]);
        }
        if name == format!("r{base}") || name == format!("{base}_r") {
            return Some(vec![right]);
        }
    }
    None
}

fn function_key(part: &str) -> Option<u32> {
    let n: u32 = part.strip_prefix('f')?.parse().ok()?;
    (1..=24).contains(&n).then(|| XK_F1 + n - 1)
}

fn char_key(part: &str) -> Option<u32> {
    if part == "space" {
        return Some(0x20);
    }
    let mut chars = part.chars();
    let c = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    (c.is_ascii_lowercase() || c.is_ascii_digit()).then_some(c as u32)
}

pub fn group_for(part: &str) -> Option<Group> {
    modifier_group(part)
        .or_else(|| function_key(part).map(|k| vec![k]))
        .or_else(|| char_key(part).map(|k| vec![k]))
}

pub fn parse_combo(combo: &str) -> Result<Vec<Group>, String> {
    let mut groups = Vec::new();
    for part in combo.to_lowercase().split('+') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        groups.push(group_for(part).ok_or_else(|| format!("Unrecognized hotkey part: {part:?}"))?);
    }
    if groups.is_empty() {
        return Err(format!("Empty hotkey combo: {combo:?}"));
    }
    Ok(groups)
}

pub fn is_modifier_only(combo: &str) -> bool {
    combo
        .to_lowercase()
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .all(|p| modifier_group(p).is_some())
}

/// The keysyms a chord stands for, in press order: the left-hand key of each slot.
pub fn keys_for(combo: &str) -> Result<Vec<u32>, String> {
    Ok(parse_combo(combo)?
        .into_iter()
        .map(|g| *g.iter().min().expect("a group is never empty"))
        .collect())
}

fn paste_modifier(part: &str) -> Option<u32> {
    match part {
        "ctrl" => Some(XK_CONTROL_L),
        "shift" => Some(XK_SHIFT_L),
        "alt" | "option" => Some(XK_ALT_L),
        "cmd" | "win" | "super" => Some(XK_SUPER_L),
        _ => None,
    }
}

/// `"ctrl+shift+v"` as the keysyms a synthetic chord presses. Unrecognised
/// parts are dropped, so a typo never sends a key nobody named.
pub fn parse_paste_chord(chord: &str) -> Vec<u32> {
    chord
        .to_lowercase()
        .split('+')
        .map(str::trim)
        .filter_map(|p| paste_modifier(p).or_else(|| char_key(p)))
        .collect()
}

/// A chord as the freedesktop shortcuts grammar spells it:
/// `<ctrl>+<cmd>+space` becomes `CTRL+LOGO+space`.
pub fn trigger_for(combo: &str) -> String {
    let mut parts = Vec::new();
    for part in combo.split('+') {
        let lowered = part.trim().to_lowercase();
        let mut name = lowered.trim_matches(|c| c == '<' || c == '>').to_string();
        let modifier = |n: &str| match n {
            "ctrl" => Some("CTRL"),
            "shift" => Some("SHIFT"),
            "alt" | "option" => Some("ALT"),
            "cmd" | "win" | "super" => Some("LOGO"),
            _ => None,
        };
        if (name.starts_with('l') || name.starts_with('r')) && modifier(&name[1..]).is_some() {
            name = name[1..].to_string();
        }
        if let Some(word) = modifier(&name) {
            parts.push(word.to_string());
        } else if name.starts_with('f') && name[1..].chars().all(|c| c.is_ascii_digit()) && name.len() > 1 {
            parts.push(name.to_uppercase());
        } else {
            parts.push(name);
        }
    }
    parts.join("+")
}

pub fn keysym_for_char(c: char) -> u32 {
    match c {
        '\n' | '\r' => XK_RETURN,
        '\t' => XK_TAB,
        _ => {
            let code = c as u32;
            if (0x20..=0x7E).contains(&code) || (0xA0..=0xFF).contains(&code) {
                code
            } else {
                UNICODE_KEYSYM_BASE | code
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_modifier_matches_either_side() {
        assert_eq!(
            parse_combo("<ctrl>+<cmd>").unwrap(),
            vec![vec![XK_CONTROL_L, XK_CONTROL_R], vec![XK_SUPER_L, XK_SUPER_R]]
        );
        assert_eq!(
            parse_combo("<rctrl>+f9").unwrap(),
            vec![vec![XK_CONTROL_R], vec![XK_F1 + 8]]
        );
        assert_eq!(
            parse_combo("<alt_l>+space").unwrap(),
            vec![vec![XK_ALT_L], vec![0x20]]
        );
    }

    #[test]
    fn an_unknown_part_is_refused() {
        assert!(parse_combo("<ctrl>+<hyper>").is_err());
        assert!(parse_combo(" + ").is_err());
    }

    #[test]
    fn the_portal_trigger_uses_the_freedesktop_names() {
        assert_eq!(trigger_for("<ctrl>+<cmd>+space"), "CTRL+LOGO+space");
        assert_eq!(trigger_for("<lctrl>+<alt>+f9"), "CTRL+ALT+F9");
    }

    #[test]
    fn modifier_only_chords_are_recognised() {
        assert!(is_modifier_only("<ctrl>+<cmd>"));
        assert!(!is_modifier_only("<ctrl>+<cmd>+space"));
    }

    #[test]
    fn paste_chords_drop_what_they_do_not_know() {
        assert_eq!(parse_paste_chord("ctrl+v"), vec![XK_CONTROL_L, 'v' as u32]);
        assert_eq!(
            parse_paste_chord("ctrl+shift+v"),
            vec![XK_CONTROL_L, XK_SHIFT_L, 'v' as u32]
        );
        assert_eq!(parse_paste_chord("ctlr+v"), vec!['v' as u32]);
    }

    #[test]
    fn characters_outside_latin1_become_unicode_keysyms() {
        assert_eq!(keysym_for_char('a'), 0x61);
        assert_eq!(keysym_for_char('é'), 0xE9);
        assert_eq!(keysym_for_char('€'), 0x0100_20AC);
        assert_eq!(keysym_for_char('\n'), XK_RETURN);
    }
}
