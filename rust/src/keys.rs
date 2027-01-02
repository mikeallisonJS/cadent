//! The keycode table: chord parts as X keysyms (`LINUX_KEYCODES` in
//! `cadent/platform/keycodes.py`), the freedesktop spelling of a chord, and
//! the Windows virtual-key codes those keysyms stand for (`WIN32_KEYCODES`),
//! and the macOS virtual key codes (`DARWIN_KEYCODES`).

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

/// Whether Linux keeps this chord for itself. Ctrl+Alt with one of F1 to F12,
/// and without Shift, switches to another console: the keymap turns it into
/// a console-switch key before any app hears it, under the X server and
/// under every Wayland compositor. KWin binds such a chord when asked and
/// never fires it.
pub fn switches_console(combo: &str) -> bool {
    let lowered = combo.to_lowercase();
    let parts: Vec<&str> = lowered
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let held = |left: u32| {
        parts
            .iter()
            .filter_map(|part| modifier_group(part))
            .any(|group| group.contains(&left) || group.contains(&(left + 1)))
    };
    let console_key = parts
        .iter()
        .filter_map(|part| function_key(part))
        .any(|key| (XK_F1..XK_F1 + 12).contains(&key));
    console_key && held(XK_CONTROL_L) && held(XK_ALT_L) && !held(XK_SHIFT_L)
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

const VK_F1: u32 = 0x70;
const UNNAMED_VK_BASE: u32 = 0x0200_0000;

/// A Windows virtual-key code as the keysym the chord grammar names it by.
/// A key no chord can name still gets a value of its own, so that pressing it
/// during a hold counts as another key.
pub fn keysym_for_vk(vk: u32) -> u32 {
    match vk {
        0x10 | 0xA0 => XK_SHIFT_L,
        0xA1 => XK_SHIFT_R,
        0x11 | 0xA2 => XK_CONTROL_L,
        0xA3 => XK_CONTROL_R,
        0x12 | 0xA4 => XK_ALT_L,
        0xA5 => XK_ALT_R,
        0x5B => XK_SUPER_L,
        0x5C => XK_SUPER_R,
        0x20 | 0x30..=0x39 => vk,
        0x41..=0x5A => vk + 0x20,
        0x70..=0x87 => XK_F1 + (vk - VK_F1),
        _ => UNNAMED_VK_BASE | vk,
    }
}

/// The virtual-key code a synthetic chord presses for a keysym. `sided` keeps
/// left and right modifiers apart, as a keyboard reports them; otherwise a
/// modifier is the either-side key, as `WIN32_KEYCODES` has it.
pub fn vk_for_keysym(keysym: u32, sided: bool) -> Option<u16> {
    let vk = match keysym {
        XK_SHIFT_L => [0x10, 0xA0],
        XK_SHIFT_R => [0x10, 0xA1],
        XK_CONTROL_L => [0x11, 0xA2],
        XK_CONTROL_R => [0x11, 0xA3],
        XK_ALT_L => [0x12, 0xA4],
        XK_ALT_R => [0x12, 0xA5],
        XK_SUPER_L => [0x5B, 0x5B],
        XK_SUPER_R => [0x5B, 0x5C],
        0x20 | 0x30..=0x39 => [keysym; 2],
        0x61..=0x7A => [keysym - 0x20; 2],
        k if (XK_F1..XK_F1 + 24).contains(&k) => [VK_F1 + (k - XK_F1); 2],
        _ => return None,
    };
    Some(vk[sided as usize] as u16)
}

const MAC_MODIFIERS: [(u16, u32); 8] = [
    (59, XK_CONTROL_L),
    (62, XK_CONTROL_R),
    (56, XK_SHIFT_L),
    (60, XK_SHIFT_R),
    (58, XK_ALT_L),
    (61, XK_ALT_R),
    (55, XK_SUPER_L),
    (54, XK_SUPER_R),
];

const MAC_CHARS: [(u16, char); 37] = [
    (0, 'a'),
    (1, 's'),
    (2, 'd'),
    (3, 'f'),
    (4, 'h'),
    (5, 'g'),
    (6, 'z'),
    (7, 'x'),
    (8, 'c'),
    (9, 'v'),
    (11, 'b'),
    (12, 'q'),
    (13, 'w'),
    (14, 'e'),
    (15, 'r'),
    (16, 'y'),
    (17, 't'),
    (18, '1'),
    (19, '2'),
    (20, '3'),
    (21, '4'),
    (22, '6'),
    (23, '5'),
    (25, '9'),
    (26, '7'),
    (28, '8'),
    (29, '0'),
    (31, 'o'),
    (32, 'u'),
    (34, 'i'),
    (35, 'p'),
    (37, 'l'),
    (38, 'j'),
    (40, 'k'),
    (45, 'n'),
    (46, 'm'),
    (49, ' '),
];

const MAC_FUNCTION_KEYS: [u16; 20] = [
    122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
];

/// A macOS virtual key code as the keysym the chord grammar names it by.
/// The codes are positions on an ANSI keyboard, as `DARWIN_KEYCODES` has
/// them: `v` is the key that types V on a US layout, whatever the layout in
/// use prints. A key no chord can name still gets a value of its own.
pub fn keysym_for_mac_keycode(code: u16) -> u32 {
    if let Some((_, keysym)) = MAC_MODIFIERS.iter().find(|(c, _)| *c == code) {
        return *keysym;
    }
    if let Some((_, c)) = MAC_CHARS.iter().find(|(k, _)| *k == code) {
        return *c as u32;
    }
    match MAC_FUNCTION_KEYS.iter().position(|k| *k == code) {
        Some(n) => XK_F1 + n as u32,
        None => UNNAMED_VK_BASE | code as u32,
    }
}

/// The macOS virtual key code a synthetic chord presses for a keysym.
pub fn mac_keycode_for_keysym(keysym: u32) -> Option<u16> {
    if let Some((code, _)) = MAC_MODIFIERS.iter().find(|(_, k)| *k == keysym) {
        return Some(*code);
    }
    if let Some((code, _)) = MAC_CHARS.iter().find(|(_, c)| *c as u32 == keysym) {
        return Some(*code);
    }
    let n = keysym.checked_sub(XK_F1)? as usize;
    MAC_FUNCTION_KEYS.get(n).copied()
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
    fn ctrl_alt_and_a_console_key_is_linuxs_own_chord() {
        for kept in [
            "<ctrl>+<alt>+f1",
            "<ctrl>+<alt>+f12",
            "<lctrl>+<ralt>+f9",
            "<alt>+<ctrl>+F3",
            "<ctrl>+<alt>+<cmd>+f2",
        ] {
            assert!(switches_console(kept), "{kept}");
        }
        for free in [
            "<ctrl>+<alt>+f13",
            "<ctrl>+<shift>+<alt>+f1",
            "<ctrl>+f9",
            "<alt>+f4",
            "<ctrl>+<alt>+f",
            "<ctrl>+<alt>",
            "<ctrl>+<cmd>+space",
            "f9",
            "",
        ] {
            assert!(!switches_console(free), "{free}");
        }
    }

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
    fn windows_keys_map_onto_the_chord_grammar() {
        let default_chord = parse_combo("<ctrl>+<cmd>").unwrap();
        for (ctrl, win) in [(0xA2, 0x5B), (0xA3, 0x5C), (0x11, 0x5B)] {
            assert!(default_chord[0].contains(&keysym_for_vk(ctrl)));
            assert!(default_chord[1].contains(&keysym_for_vk(win)));
        }
        assert_eq!(
            parse_combo("<rctrl>+f9+a+7").unwrap(),
            vec![
                vec![keysym_for_vk(0xA3)],
                vec![keysym_for_vk(0x78)],
                vec![keysym_for_vk(0x41)],
                vec![keysym_for_vk(0x37)],
            ]
        );
        assert_eq!(keysym_for_vk(0x20), 0x20);
        let escape = keysym_for_vk(0x1B);
        assert!(!default_chord.iter().flatten().any(|k| *k == escape));
        assert_ne!(escape, keysym_for_vk(0x0D));
    }

    #[test]
    fn a_paste_chord_presses_the_keys_todays_adapter_presses() {
        let vks = |chord: &str| -> Vec<u16> {
            parse_paste_chord(chord)
                .into_iter()
                .filter_map(|k| vk_for_keysym(k, false))
                .collect()
        };
        assert_eq!(vks("ctrl+v"), vec![0x11, 0x56]);
        assert_eq!(vks("ctrl+shift+v"), vec![0x11, 0x10, 0x56]);
        assert_eq!(vks("win+alt+7"), vec![0x5B, 0x12, 0x37]);
        assert_eq!(vk_for_keysym(XK_CONTROL_R, true), Some(0xA3));
        assert_eq!(vk_for_keysym(XK_F1 + 8, true), Some(0x78));
        assert_eq!(vk_for_keysym(keysym_for_char('€'), false), None);
    }

    /// Today's table, with one difference: it has 5 and 6 the wrong way
    /// round (Carbon's `kVK_ANSI_5` is 23 and `kVK_ANSI_6` is 22), which
    /// `bring_over` puts right in a chord it brings.
    #[test]
    fn every_chord_todays_mac_app_can_store_parses_and_names_its_keys() {
        let chars = [
            ("a", 0),
            ("s", 1),
            ("d", 2),
            ("f", 3),
            ("h", 4),
            ("g", 5),
            ("z", 6),
            ("x", 7),
            ("c", 8),
            ("v", 9),
            ("b", 11),
            ("q", 12),
            ("w", 13),
            ("e", 14),
            ("r", 15),
            ("y", 16),
            ("t", 17),
            ("1", 18),
            ("2", 19),
            ("3", 20),
            ("4", 21),
            ("5", 23),
            ("6", 22),
            ("9", 25),
            ("7", 26),
            ("8", 28),
            ("0", 29),
            ("o", 31),
            ("u", 32),
            ("i", 34),
            ("p", 35),
            ("l", 37),
            ("j", 38),
            ("k", 40),
            ("n", 45),
            ("m", 46),
        ];
        let function_keys = [
            122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90,
        ];
        let mut stored: Vec<(String, Vec<u16>)> = Vec::new();
        for (name, left, right) in [
            ("ctrl", 59, 62),
            ("shift", 56, 60),
            ("alt", 58, 61),
            ("cmd", 55, 54),
        ] {
            stored.push((format!("<{name}>"), vec![left, right]));
            stored.push((format!("<l{name}>"), vec![left]));
            stored.push((format!("<{name}_l>"), vec![left]));
            stored.push((format!("<r{name}>"), vec![right]));
            stored.push((format!("<{name}_r>"), vec![right]));
        }
        stored.extend(chars.iter().map(|(part, code)| (part.to_string(), vec![*code])));
        stored.extend(
            function_keys
                .iter()
                .enumerate()
                .map(|(n, code)| (format!("f{}", n + 1), vec![*code])),
        );
        assert_eq!(stored.len(), 20 + 36 + 20);
        for (part, carbon) in stored {
            let group = group_for(&part).unwrap_or_else(|| panic!("{part} does not parse"));
            let codes: Vec<u16> = group
                .iter()
                .filter_map(|key| mac_keycode_for_keysym(*key))
                .collect();
            assert_eq!(codes, carbon, "{part}");
        }
    }

    #[test]
    fn mac_keys_map_onto_the_chord_grammar() {
        let default_chord = parse_combo("<ctrl>+<cmd>").unwrap();
        for (ctrl, cmd) in [(59, 55), (62, 54), (59, 54)] {
            assert!(default_chord[0].contains(&keysym_for_mac_keycode(ctrl)));
            assert!(default_chord[1].contains(&keysym_for_mac_keycode(cmd)));
        }
        assert_eq!(
            parse_combo("<rctrl>+f9+a+7+space").unwrap(),
            vec![
                vec![keysym_for_mac_keycode(62)],
                vec![keysym_for_mac_keycode(101)],
                vec![keysym_for_mac_keycode(0)],
                vec![keysym_for_mac_keycode(26)],
                vec![keysym_for_mac_keycode(49)],
            ]
        );
        assert_eq!(keysym_for_mac_keycode(23), '5' as u32);
        assert_eq!(keysym_for_mac_keycode(22), '6' as u32);
        let escape = keysym_for_mac_keycode(53);
        assert!(!default_chord.iter().flatten().any(|k| *k == escape));
        assert_ne!(escape, keysym_for_mac_keycode(36));
    }

    #[test]
    fn a_mac_paste_chord_presses_the_keys_todays_adapter_presses() {
        let codes = |chord: &str| -> Vec<u16> {
            parse_paste_chord(chord)
                .into_iter()
                .filter_map(mac_keycode_for_keysym)
                .collect()
        };
        assert_eq!(codes("cmd+v"), vec![55, 9]);
        assert_eq!(codes("cmd+shift+v"), vec![55, 56, 9]);
        assert_eq!(codes("ctrl+option+7"), vec![59, 58, 26]);
        assert_eq!(mac_keycode_for_keysym(XK_F1 + 19), Some(90));
        assert_eq!(mac_keycode_for_keysym(XK_F1 + 20), None);
        assert_eq!(mac_keycode_for_keysym(keysym_for_char('€')), None);
        for code in 0..128u16 {
            let keysym = keysym_for_mac_keycode(code);
            if keysym & UNNAMED_VK_BASE == 0 {
                assert_eq!(mac_keycode_for_keysym(keysym), Some(code));
            }
        }
    }

    #[test]
    fn characters_outside_latin1_become_unicode_keysyms() {
        assert_eq!(keysym_for_char('a'), 0x61);
        assert_eq!(keysym_for_char('é'), 0xE9);
        assert_eq!(keysym_for_char('€'), 0x0100_20AC);
        assert_eq!(keysym_for_char('\n'), XK_RETURN);
    }
}
