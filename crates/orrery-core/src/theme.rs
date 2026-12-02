use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

pub const BUILTIN_THEME_NAME: &str = "default";
pub const MAX_THEME_FILE_BYTES: u64 = 64 * 1024;
pub const MAX_COMPACT_HEADER_CHARS: usize = 200;
pub const MAX_BANNER_ROWS: usize = 9;
pub const MAX_BANNER_ROW_CHARS: usize = 120;

pub const DEFAULT_BANNER: [&str; 9] = [
    r"            .       o            .                *           .",
    r"        _.-~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~~-._",
    r"     .-~      ___   ____   ____   _____  ____  __   __            ~-.",
    r"   .~        / _ \ |  _ \ |  _ \ | ____||  _ \ \ \ / /    .-.        ~.",
    r"  @         | | | || |_) || |_) ||  _|  | |_) | \ V /    ( * )         )",
    r"   '.       | |_| ||  _ < |  _ < | |___ |  _ <   | |      '-'        .'",
    r"     '-.     \___/ |_| \_\|_| \_\|_____||_| \_\  |_|              .-'",
    r"        '-.____________________________________________________.-O",
    r"     .         *             .        o              .",
];

pub const DEFAULT_COMPACT_HEADER: &str =
    " -(*)--o---@----O-   O R R E R Y  //  WORKFLOW ORCHESTRATOR";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RgbColor(pub (u8, u8, u8));

impl RgbColor {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self((r, g, b))
    }

    pub const fn channels(self) -> (u8, u8, u8) {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BorderStyle {
    #[default]
    Plain,
    Rounded,
    Double,
    Thick,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemePalette {
    pub bg: RgbColor,
    pub panel_bg: RgbColor,
    pub primary: RgbColor,
    pub bright: RgbColor,
    pub dim: RgbColor,
    pub dark: RgbColor,
    pub alert: RgbColor,
}

impl Default for ThemePalette {
    fn default() -> Self {
        Self {
            bg: RgbColor::new(0, 0, 0),
            panel_bg: RgbColor::new(12, 8, 0),
            primary: RgbColor::new(255, 176, 0),
            bright: RgbColor::new(255, 216, 102),
            dim: RgbColor::new(153, 99, 0),
            dark: RgbColor::new(92, 58, 0),
            alert: RgbColor::new(255, 85, 0),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeChrome {
    pub border_style: BorderStyle,
    pub compact_header: String,
    pub banner: Vec<String>,
}

impl Default for ThemeChrome {
    fn default() -> Self {
        Self {
            border_style: BorderStyle::Plain,
            compact_header: DEFAULT_COMPACT_HEADER.to_string(),
            banner: DEFAULT_BANNER.iter().map(|s| (*s).to_string()).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeConfig {
    pub palette: ThemePalette,
    pub chrome: ThemeChrome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeSource {
    Builtin,
    Global,
    Project,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ThemeEntry {
    pub name: String,
    pub source: ThemeSource,
}

fn skip_csi(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) {
    while let Some(&c) = chars.peek() {
        if ('\x20'..='\x3f').contains(&c) {
            chars.next();
        } else {
            break;
        }
    }
    if let Some(&c) = chars.peek()
        && ('\x40'..='\x7e').contains(&c)
    {
        chars.next();
    }
}

fn strip_ansi_and_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\x1b' => match chars.peek().copied() {
                Some('[') => {
                    chars.next();
                    skip_csi(&mut chars);
                }
                Some(']') => {
                    chars.next();
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' && chars.peek() == Some(&'\\') {
                            chars.next();
                            break;
                        }
                    }
                }
                Some(_) => {
                    chars.next();
                }
                None => {}
            },
            '\u{009b}' => skip_csi(&mut chars),
            '\t' | '\n' => out.push(' '),
            '\r' | '\u{0000}'..='\u{001f}' | '\u{007f}'..='\u{009f}' => {}
            _ => out.push(ch),
        }
    }
    out
}

impl ThemeConfig {
    pub fn parse_ron(raw: &str, path: &Path) -> Result<Self> {
        let config: Self = ron::from_str(raw).map_err(|source| Error::RonDe {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<()> {
        if strip_ansi_and_controls(&self.chrome.compact_header)
            .trim()
            .is_empty()
        {
            return Err(Error::Validation {
                field: "theme.chrome.compact_header".to_string(),
                message: "must not be empty or whitespace-only".to_string(),
            });
        }
        if self.chrome.compact_header.contains(['\n', '\r']) {
            return Err(Error::Validation {
                field: "theme.chrome.compact_header".to_string(),
                message: "must not contain newline characters".to_string(),
            });
        }
        if self.chrome.compact_header.chars().count() > MAX_COMPACT_HEADER_CHARS {
            return Err(Error::Validation {
                field: "theme.chrome.compact_header".to_string(),
                message: format!("must be at most {MAX_COMPACT_HEADER_CHARS} characters"),
            });
        }

        if self.chrome.banner.is_empty() || self.chrome.banner.len() > MAX_BANNER_ROWS {
            return Err(Error::Validation {
                field: "theme.chrome.banner".to_string(),
                message: format!("must contain between 1 and {MAX_BANNER_ROWS} rows"),
            });
        }
        for (idx, row) in self.chrome.banner.iter().enumerate() {
            if row.contains(['\n', '\r']) {
                return Err(Error::Validation {
                    field: "theme.chrome.banner".to_string(),
                    message: format!("row {} must not contain newline characters", idx + 1),
                });
            }
            if row.chars().count() > MAX_BANNER_ROW_CHARS {
                return Err(Error::Validation {
                    field: "theme.chrome.banner".to_string(),
                    message: format!(
                        "row {} must be at most {MAX_BANNER_ROW_CHARS} characters",
                        idx + 1
                    ),
                });
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn default_theme_matches_amber_palette_and_banner() {
        let theme = ThemeConfig::default();

        assert_eq!(theme.palette.bg.channels(), (0, 0, 0));
        assert_eq!(theme.palette.panel_bg.channels(), (12, 8, 0));
        assert_eq!(theme.palette.primary.channels(), (255, 176, 0));
        assert_eq!(theme.palette.bright.channels(), (255, 216, 102));
        assert_eq!(theme.palette.dim.channels(), (153, 99, 0));
        assert_eq!(theme.palette.dark.channels(), (92, 58, 0));
        assert_eq!(theme.palette.alert.channels(), (255, 85, 0));

        assert_eq!(theme.chrome.border_style, BorderStyle::Plain);
        assert_eq!(theme.chrome.compact_header, DEFAULT_COMPACT_HEADER);
        assert_eq!(theme.chrome.banner.len(), DEFAULT_BANNER.len());
        let expected_banner: Vec<String> =
            DEFAULT_BANNER.iter().map(|s| (*s).to_string()).collect();
        assert_eq!(theme.chrome.banner, expected_banner);

        assert!(theme.validate().is_ok());
    }

    #[test]
    fn parse_ron_partial_override_and_border_style() -> Result<()> {
        let raw = r#"
(
    palette: (
        primary: (0, 200, 120),
    ),
    chrome: (
        border_style: Rounded,
    ),
)
"#;
        let parsed = ThemeConfig::parse_ron(raw, Path::new("custom.ron"))?;
        let default = ThemeConfig::default();

        assert_eq!(parsed.palette.primary, RgbColor::new(0, 200, 120));
        assert_eq!(parsed.palette.bg, default.palette.bg);
        assert_eq!(parsed.palette.panel_bg, default.palette.panel_bg);
        assert_eq!(parsed.palette.bright, default.palette.bright);
        assert_eq!(parsed.palette.dim, default.palette.dim);
        assert_eq!(parsed.palette.dark, default.palette.dark);
        assert_eq!(parsed.palette.alert, default.palette.alert);

        assert_eq!(parsed.chrome.border_style, BorderStyle::Rounded);
        assert_eq!(parsed.chrome.compact_header, default.chrome.compact_header);
        assert_eq!(parsed.chrome.banner, default.chrome.banner);

        Ok(())
    }

    #[test]
    fn parse_ron_rejects_unknown_fields_and_invalid_chrome() {
        let path = Path::new("bad.ron");

        // (a) unknown RON field -> Error::RonDe
        let err = ThemeConfig::parse_ron("(unknown_field: 1)", path);
        assert!(matches!(err, Err(Error::RonDe { .. })));

        let err = ThemeConfig::parse_ron("(palette: (unknown_color: (1, 2, 3)))", path);
        assert!(matches!(err, Err(Error::RonDe { .. })));

        // (b) invalid syntax -> Error::RonDe
        let err = ThemeConfig::parse_ron("(palette: (", path);
        assert!(matches!(err, Err(Error::RonDe { .. })));

        // (c) empty / whitespace-only / multiline / overlong compact_header -> Error::Validation
        let err = ThemeConfig::parse_ron(r#"(chrome: (compact_header: ""))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.compact_header"
        ));

        let err = ThemeConfig::parse_ron(r#"(chrome: (compact_header: "   \t  "))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.compact_header"
        ));

        let err = ThemeConfig::parse_ron(r#"(chrome: (compact_header: "line1\nline2"))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.compact_header"
        ));

        let err = ThemeConfig::parse_ron(r#"(chrome: (compact_header: "line1\rline2"))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.compact_header"
        ));

        let overlong_header = "a".repeat(MAX_COMPACT_HEADER_CHARS + 1);
        let raw_overlong_header = format!(r#"(chrome: (compact_header: "{overlong_header}"))"#);
        let err = ThemeConfig::parse_ron(&raw_overlong_header, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.compact_header"
        ));

        // (d) empty banner, 10-row banner, multiline row, >120-char row -> Error::Validation
        let err = ThemeConfig::parse_ron("(chrome: (banner: []))", path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.banner"
        ));

        let ten_rows = ["\"row\""; MAX_BANNER_ROWS + 1].join(", ");
        let raw_ten_rows = format!("(chrome: (banner: [{ten_rows}]))");
        let err = ThemeConfig::parse_ron(&raw_ten_rows, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.banner"
        ));

        let err = ThemeConfig::parse_ron(r#"(chrome: (banner: ["ok", "bad\nrow"]))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.banner"
        ));

        let err = ThemeConfig::parse_ron(r#"(chrome: (banner: ["ok", "bad\rrow"]))"#, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.banner"
        ));

        let overlong_row = "x".repeat(MAX_BANNER_ROW_CHARS + 1);
        let raw_overlong_row = format!(r#"(chrome: (banner: ["{overlong_row}"]))"#);
        let err = ThemeConfig::parse_ron(&raw_overlong_row, path);
        assert!(matches!(
            err,
            Err(Error::Validation { ref field, .. }) if field == "theme.chrome.banner"
        ));
    }

    #[test]
    fn parse_ron_roundtrips_default_theme() -> Result<()> {
        let default = ThemeConfig::default();
        let Ok(serialized) = ron::to_string(&default) else {
            panic!("failed to serialize default ThemeConfig to RON");
        };
        let parsed = ThemeConfig::parse_ron(&serialized, Path::new("default.ron"))?;
        assert_eq!(parsed, default);
        Ok(())
    }

    #[test]
    fn parse_ron_rejects_ansi_and_control_only_compact_header() {
        let path = Path::new("control_header.ron");
        let serialize_with_header = |header: &str| {
            let mut cfg = ThemeConfig::default();
            cfg.chrome.compact_header = header.to_string();
            ron::to_string(&cfg).expect("serialize ThemeConfig to RON")
        };

        for bad in [
            "\x1b[31m\x1b[0m",
            "\x07",
            "\x1b]0;title\x07",
            "\u{009b}2J",
            "\x1b[31m  \t  \x1b[0m",
        ] {
            let raw = serialize_with_header(bad);
            let err = ThemeConfig::parse_ron(&raw, path);
            assert!(
                matches!(
                    err,
                    Err(Error::Validation { ref field, .. })
                        if field == "theme.chrome.compact_header"
                ),
                "expected Validation error on theme.chrome.compact_header for {bad:?}, got {err:?}"
            );
        }

        let visible_ansi = "\x1b[31mSOLAR\x1b[0m";
        let raw_ok = serialize_with_header(visible_ansi);
        let parsed = ThemeConfig::parse_ron(&raw_ok, path).expect("visible ANSI header is valid");
        assert_eq!(parsed.chrome.compact_header, visible_ansi);
    }
}
