//! Cadent's colours: today's light and dark tokens, and the system's own
//! colours under a contrast theme, where Cadent's palette gives way
//! altogether. Which one a window wears is decided here, from the theme
//! setting and what the system asks for.

use crate::sys::{Appearance, SystemColors};

/// Every colour the windows draw with, as `0xRRGGBB`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub sidebar: u32,
    pub surface: u32,
    pub border: u32,
    pub text: u32,
    pub dim: u32,
    pub faint: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_text: u32,
    pub accent_soft: u32,
    pub selected: u32,
    pub hover: u32,
    pub input: u32,
    pub warning: u32,
    pub warning_soft: u32,
    pub danger: u32,
    pub focus: u32,
}

pub const DARK: Palette = Palette {
    bg: 0x14111a,
    sidebar: 0x191521,
    surface: 0x1c1726,
    border: 0x302943,
    text: 0xedeaf6,
    dim: 0xa79fc0,
    faint: 0x8b83a6,
    accent: 0x7a5cff,
    on_accent: 0xffffff,
    accent_text: 0x9678ff,
    accent_soft: 0x221a38,
    selected: 0x2a2140,
    hover: 0x221c2e,
    input: 0x221c2e,
    warning: 0xf0a94c,
    warning_soft: 0x33240f,
    danger: 0xff6b6b,
    focus: 0x9678ff,
};

pub const LIGHT: Palette = Palette {
    bg: 0xf1eff7,
    sidebar: 0xf7f6fb,
    surface: 0xffffff,
    border: 0xe6e2f0,
    text: 0x1b1826,
    dim: 0x57506e,
    faint: 0x6d6685,
    accent: 0x7a5cff,
    on_accent: 0xffffff,
    accent_text: 0x6f47e0,
    accent_soft: 0xf4efff,
    selected: 0xebe4fe,
    hover: 0xf4f2f9,
    input: 0xf5f3fa,
    warning: 0x9a5c07,
    warning_soft: 0xfdf0d5,
    danger: 0xc62f2f,
    focus: 0x6f47e0,
};

/// Windows' "High Contrast Black", for drawing a contrast theme without
/// turning one on. A real contrast theme supplies its own colours.
pub const SAMPLE_CONTRAST: SystemColors = SystemColors {
    window: 0x000000,
    window_text: 0xffffff,
    highlight: 0x1aebff,
    highlight_text: 0x000000,
    hotlight: 0xffff00,
    gray_text: 0x3ff23f,
    button_face: 0x000000,
    button_text: 0xffffff,
};

/// The system's colours in Cadent's roles. Every surface is the window
/// colour and every line the text colour, so a control is told from its
/// surroundings by its outline, as the system's own controls are.
pub fn contrast(system: &SystemColors) -> Palette {
    Palette {
        bg: system.window,
        sidebar: system.window,
        surface: system.window,
        border: system.window_text,
        text: system.window_text,
        dim: system.window_text,
        faint: system.gray_text,
        accent: system.highlight,
        on_accent: system.highlight_text,
        accent_text: system.hotlight,
        accent_soft: system.window,
        selected: system.window,
        hover: system.window,
        input: system.window,
        warning: system.window_text,
        warning_soft: system.window,
        danger: system.window_text,
        focus: system.highlight,
    }
}

/// Whether a palette's page is darker than its text.
pub fn is_dark(palette: &Palette) -> bool {
    let weight = |color: u32| ((color >> 16) & 0xFF) + ((color >> 8) & 0xFF) + (color & 0xFF);
    weight(palette.bg) < weight(palette.text)
}

/// What a window wears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub palette: Palette,
    /// The system's contrast theme is in charge.
    pub contrast: bool,
    pub scale: f32,
    pub animate: bool,
}

/// `preference` is `theme` in `config.json`: `system`, `light` or `dark`. A
/// contrast theme overrides it, and the Theme control stays usable so the
/// choice is there when contrast is switched off again. `forced` is for
/// screenshots: `light`, `dark` or `contrast`, whatever the system says.
pub fn look(preference: &str, system: &Appearance, forced: Option<&str>) -> Look {
    let (palette, is_contrast) = match (forced, &system.contrast) {
        (Some("contrast"), from_system) => (contrast(from_system.as_ref().unwrap_or(&SAMPLE_CONTRAST)), true),
        (Some("light"), _) => (LIGHT, false),
        (Some("dark"), _) => (DARK, false),
        (_, Some(colors)) => (contrast(colors), true),
        _ => match preference {
            "light" => (LIGHT, false),
            "dark" => (DARK, false),
            _ if system.light == Some(true) => (LIGHT, false),
            _ => (DARK, false),
        },
    };
    Look {
        palette,
        contrast: is_contrast,
        scale: system.text_scale.clamp(1.0, 2.25),
        animate: system.animations,
    }
}

/// How well two colours read against each other, 1 to 21 (WCAG 2).
#[cfg(test)]
pub fn contrast_ratio(a: u32, b: u32) -> f64 {
    fn luminance(color: u32) -> f64 {
        let channel = |shift: u32| {
            let value = ((color >> shift) & 0xFF) as f64 / 255.0;
            if value <= 0.03928 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
    }
    let (lighter, darker) = {
        let (x, y) = (luminance(a), luminance(b));
        if x > y {
            (x, y)
        } else {
            (y, x)
        }
    };
    (lighter + 0.05) / (darker + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn system(light: Option<bool>, contrast: Option<SystemColors>) -> Appearance {
        Appearance {
            light,
            contrast,
            text_scale: 1.0,
            animations: true,
        }
    }

    #[test]
    fn the_theme_follows_the_setting_and_then_the_system() {
        assert_eq!(look("light", &system(Some(false), None), None).palette, LIGHT);
        assert_eq!(look("dark", &system(Some(true), None), None).palette, DARK);
        assert_eq!(look("system", &system(Some(true), None), None).palette, LIGHT);
        assert_eq!(look("system", &system(Some(false), None), None).palette, DARK);
        assert_eq!(look("system", &system(None, None), None).palette, DARK);
        assert_eq!(look("nonsense", &system(Some(true), None), None).palette, LIGHT);
    }

    #[test]
    fn a_contrast_theme_overrides_the_setting_with_the_systems_own_colours() {
        let colors = SystemColors {
            window: 0x202020,
            window_text: 0xffff00,
            highlight: 0x00ff00,
            highlight_text: 0x000000,
            hotlight: 0x00ffff,
            gray_text: 0x808080,
            button_face: 0x202020,
            button_text: 0xffff00,
        };
        for preference in ["system", "light", "dark"] {
            let look = look(preference, &system(Some(true), Some(colors)), None);
            assert!(look.contrast);
            assert_eq!(look.palette.bg, 0x202020);
            assert_eq!(look.palette.surface, 0x202020);
            assert_eq!(look.palette.text, 0xffff00);
            assert_eq!(look.palette.border, 0xffff00);
            assert_eq!(look.palette.accent, 0x00ff00);
            assert_eq!(look.palette.on_accent, 0x000000);
            assert_eq!(look.palette.focus, 0x00ff00);
        }
        assert!(!look("dark", &system(None, None), None).contrast);
    }

    #[test]
    fn a_forced_look_is_for_pictures_and_ignores_the_system() {
        let busy = system(Some(true), Some(SAMPLE_CONTRAST));
        assert_eq!(look("system", &busy, Some("dark")).palette, DARK);
        assert!(!look("system", &busy, Some("light")).contrast);
        let plain = system(Some(true), None);
        let forced = look("light", &plain, Some("contrast"));
        assert!(forced.contrast);
        assert_eq!(forced.palette, contrast(&SAMPLE_CONTRAST));
    }

    #[test]
    fn the_text_size_and_the_animation_setting_come_from_the_system() {
        let big = Appearance {
            text_scale: 1.5,
            animations: false,
            ..system(None, None)
        };
        let look = look("dark", &big, None);
        assert_eq!(look.scale, 1.5);
        assert!(!look.animate);
        let absurd = Appearance {
            text_scale: 9.0,
            ..system(None, None)
        };
        assert_eq!(super::look("dark", &absurd, None).scale, 2.25);
    }

    #[test]
    fn text_reads_against_every_surface_it_is_drawn_on() {
        for (name, palette) in [
            ("dark", DARK),
            ("light", LIGHT),
            ("contrast", contrast(&SAMPLE_CONTRAST)),
        ] {
            for (what, ink, paper, floor) in [
                ("text on the page", palette.text, palette.bg, 7.0),
                ("text on a card", palette.text, palette.surface, 7.0),
                ("text in a box", palette.text, palette.input, 7.0),
                ("text on a selected row", palette.text, palette.selected, 7.0),
                ("descriptions on a card", palette.dim, palette.surface, 4.5),
                ("hints on a card", palette.faint, palette.surface, 4.5),
                ("hints on the page", palette.faint, palette.bg, 4.5),
                ("links on a card", palette.accent_text, palette.surface, 4.5),
                (
                    "the accent button's label",
                    palette.on_accent,
                    palette.accent,
                    3.0,
                ),
                (
                    "a warning on its strip",
                    palette.warning,
                    palette.warning_soft,
                    4.5,
                ),
                ("an error on the page", palette.danger, palette.bg, 4.5),
                ("the focus ring on the page", palette.focus, palette.bg, 3.0),
            ] {
                let ratio = contrast_ratio(ink, paper);
                assert!(ratio >= floor, "{name}: {what} is {ratio:.2}:1, under {floor}:1");
            }
        }
    }
}
