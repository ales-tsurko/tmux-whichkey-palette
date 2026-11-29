//! Theme tokens derived from standard tmux style options.

use ratatui::style::Color;

/// Resolved visual tokens for the menu.
#[derive(Clone, Debug)]
pub(crate) struct Theme {
    pub(crate) surface: Color,
    pub(crate) fg: Color,
    pub(crate) selected_bg: Option<Color>,
    pub(crate) selected_fg: Color,
    pub(crate) selected_reverse: bool,
    pub(crate) secondary: Color,
    pub(crate) rule: Color,
    pub(crate) key_bg: Option<Color>,
    pub(crate) key_fg: Color,
    pub(crate) key_reverse: bool,
    pub(crate) accent: Color,
}

impl Theme {
    /// Build a theme from the three tmux menu styles.
    pub(crate) fn from_styles(menu: StyleSpec, selected: StyleSpec, border: StyleSpec) -> Self {
        let surface = menu.bg.unwrap_or(Color::Reset);
        let fg = menu.fg.unwrap_or(Color::Reset);
        let selected_bg = selected.bg;
        let selected_fg = selected.fg.unwrap_or(fg);
        let selected_reverse = selected.reverse || (selected.bg.is_none() && selected.fg.is_none());
        let secondary = mix(fg, surface, 12).unwrap_or(fg);
        let rule = border
            .fg
            .unwrap_or_else(|| mix(fg, surface, 32).unwrap_or(fg));
        let key_bg = mix(surface, Color::Rgb(0, 0, 0), 12).or(selected_bg);
        let (key_bg, key_reverse) = match key_bg {
            Some(color) => (Some(color), false),
            None => (None, true),
        };
        Self {
            surface,
            fg,
            selected_bg,
            selected_fg,
            selected_reverse,
            secondary,
            rule,
            key_bg,
            key_fg: fg,
            key_reverse,
            accent: Color::Blue,
        }
    }

    /// Resolve a config colour name or hex value.
    pub(crate) fn item_color(&self, value: Option<&str>) -> Color {
        value.and_then(parse_color).unwrap_or(self.accent)
    }
}

/// A parsed tmux style.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct StyleSpec {
    pub(crate) fg: Option<Color>,
    pub(crate) bg: Option<Color>,
    pub(crate) bold: bool,
    pub(crate) dim: bool,
    pub(crate) reverse: bool,
}

/// Parse a tmux style string such as `fg=#abb2bf,bg=#2d3138,bold`.
pub(crate) fn parse_style(raw: &str) -> StyleSpec {
    let mut spec = StyleSpec::default();
    for part in raw.split(',') {
        let part = part.trim();
        if let Some(value) = part.strip_prefix("fg=") {
            spec.fg = parse_color(value).or(spec.fg);
        } else if let Some(value) = part.strip_prefix("bg=") {
            spec.bg = parse_color(value).or(spec.bg);
        } else if part == "bold" {
            spec.bold = true;
        } else if part == "dim" {
            spec.dim = true;
        } else if matches!(part, "reverse" | "inverse") {
            spec.reverse = true;
        }
    }
    spec
}

/// Parse a tmux colour token.
pub(crate) fn parse_color(raw: &str) -> Option<Color> {
    let value = raw.trim();
    if value.is_empty() || matches!(value, "default" | "terminal" | "none") {
        return Some(Color::Reset);
    }
    if let Some(hex) = value.strip_prefix('#') {
        return parse_hex(hex);
    }
    if let Some(index) = value
        .strip_prefix("colour")
        .or_else(|| value.strip_prefix("color"))
    {
        return index.parse::<u8>().ok().map(Color::Indexed);
    }
    let color = match value {
        "black" => Color::Black,
        "red" => Color::Red,
        "green" => Color::Green,
        "yellow" => Color::Yellow,
        "blue" => Color::Blue,
        "magenta" => Color::Magenta,
        "cyan" => Color::Cyan,
        "white" => Color::White,
        "brightblack" => Color::DarkGray,
        "brightred" => Color::LightRed,
        "brightgreen" => Color::LightGreen,
        "brightyellow" => Color::LightYellow,
        "brightblue" => Color::LightBlue,
        "brightmagenta" => Color::LightMagenta,
        "brightcyan" => Color::LightCyan,
        "brightwhite" => Color::White,
        _ => return None,
    };
    Some(color)
}

fn parse_hex(hex: &str) -> Option<Color> {
    match hex.len() {
        6 => {
            let red = u8::from_str_radix(hex.get(0..2)?, 16).ok()?;
            let green = u8::from_str_radix(hex.get(2..4)?, 16).ok()?;
            let blue = u8::from_str_radix(hex.get(4..6)?, 16).ok()?;
            Some(Color::Rgb(red, green, blue))
        }
        3 => {
            let expand = |value: &str| u8::from_str_radix(value, 16).ok().map(|v| v * 17);
            Some(Color::Rgb(
                expand(hex.get(0..1)?)?,
                expand(hex.get(1..2)?)?,
                expand(hex.get(2..3)?)?,
            ))
        }
        _ => None,
    }
}

/// Mix two RGB colours; return `None` when either is not RGB.
pub(crate) fn mix(first: Color, second: Color, second_weight: u8) -> Option<Color> {
    let (Color::Rgb(fr, fg, fb), Color::Rgb(sr, sg, sb)) = (first, second) else {
        return None;
    };
    let weight = u16::from(second_weight.min(100));
    let blend = |left: u8, right: u8| {
        let value = (u16::from(left) * (100 - weight) + u16::from(right) * weight) / 100;
        u8::try_from(value).unwrap_or(u8::MAX)
    };
    Some(Color::Rgb(blend(fr, sr), blend(fg, sg), blend(fb, sb)))
}

#[cfg(test)]
mod tests {
    use ratatui::style::Color;

    use super::{parse_color, parse_style};

    #[test]
    fn parses_powerkit_menu_style() {
        let style = parse_style("fg=#abb2bf,bg=#2d3138");
        assert_eq!(style.fg, Some(Color::Rgb(171, 178, 191)));
        assert_eq!(style.bg, Some(Color::Rgb(45, 49, 56)));
    }

    #[test]
    fn parses_defaults_and_indexed() {
        assert_eq!(parse_color("terminal"), Some(Color::Reset));
        assert_eq!(parse_color("colour123"), Some(Color::Indexed(123)));
        assert_eq!(parse_color("brightblue"), Some(Color::LightBlue));
    }

    #[test]
    fn leaves_unknown_tokens_alone() {
        let style = parse_style("align=centre,bold,fill=#000000");
        assert!(style.bold);
        assert_eq!(style.fg, None);
        assert_eq!(style.bg, None);
    }

    #[test]
    fn parses_named_and_hex_colors() {
        let named = [
            ("black", Color::Black),
            ("red", Color::Red),
            ("green", Color::Green),
            ("yellow", Color::Yellow),
            ("blue", Color::Blue),
            ("magenta", Color::Magenta),
            ("cyan", Color::Cyan),
            ("white", Color::White),
            ("brightblack", Color::DarkGray),
            ("brightred", Color::LightRed),
            ("brightgreen", Color::LightGreen),
            ("brightyellow", Color::LightYellow),
            ("brightblue", Color::LightBlue),
            ("brightmagenta", Color::LightMagenta),
            ("brightcyan", Color::LightCyan),
            ("brightwhite", Color::White),
        ];
        for (name, color) in named {
            assert_eq!(parse_color(name), Some(color), "{name}");
        }
        assert_eq!(parse_color(""), Some(Color::Reset));
        assert_eq!(parse_color("none"), Some(Color::Reset));
        assert_eq!(parse_color("color12"), Some(Color::Indexed(12)));
        assert_eq!(parse_color("colour999"), None);
        assert_eq!(parse_color("#abc"), Some(Color::Rgb(170, 187, 204)));
        assert_eq!(parse_color("#AABBCC"), Some(Color::Rgb(170, 187, 204)));
        assert_eq!(parse_color("#ab"), None);
        assert_eq!(parse_color("#gggggg"), None);
        assert_eq!(parse_color("not-a-color"), None);
    }

    #[test]
    fn parses_style_flags_and_mixes_colors() {
        let style = parse_style("fg=red,bg=blue,bold,dim,inverse");
        assert_eq!(style.fg, Some(Color::Red));
        assert_eq!(style.bg, Some(Color::Blue));
        assert!(style.bold);
        assert!(style.dim);
        assert!(style.reverse);
        assert_eq!(
            super::mix(Color::Rgb(0, 0, 0), Color::Rgb(100, 100, 100), 50),
            Some(Color::Rgb(50, 50, 50))
        );
        assert_eq!(super::mix(Color::Reset, Color::Rgb(1, 2, 3), 50), None);
    }
}
