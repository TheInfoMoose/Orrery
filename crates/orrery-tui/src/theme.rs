use orrery_core::theme::{BorderStyle, DEFAULT_BANNER, RgbColor, ThemeConfig};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Borders};

use crate::widgets::sanitize_single_line;

pub const BG_BLACK: Color = Color::Rgb(0, 0, 0);
pub const PANEL_BG: Color = Color::Rgb(12, 8, 0);
pub const AMBER_PRIMARY: Color = Color::Rgb(255, 176, 0);
pub const AMBER_BRIGHT: Color = Color::Rgb(255, 216, 102);
pub const AMBER_DIM: Color = Color::Rgb(153, 99, 0);
pub const AMBER_DARK: Color = Color::Rgb(92, 58, 0);
pub const AMBER_ALERT: Color = Color::Rgb(255, 85, 0);

pub const BANNER: [&str; 9] = [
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

pub const COMPACT_HEADER: &str = " -(*)--o---@----O-   O R R E R Y  //  WORKFLOW ORCHESTRATOR";

pub fn banner_line(row: usize) -> Line<'static> {
    let Some(&text) = BANNER.get(row) else {
        return Line::default();
    };
    let row_1 = row + 1;
    let spans: Vec<Span<'static>> = text
        .char_indices()
        .map(|(col_0, ch)| {
            let col_1 = col_0 + 1;
            let fg = if row_1 == 1 || row_1 == 9 {
                AMBER_DARK
            } else if (3..=7).contains(&row_1) && (13..=54).contains(&col_1) {
                AMBER_PRIMARY
            } else if matches!(ch, '@' | 'O' | '*' | '(' | ')') {
                AMBER_BRIGHT
            } else {
                AMBER_DIM
            };
            let slice = &text[col_0..col_0 + ch.len_utf8()];
            Span::styled(slice, Style::default().fg(fg).bg(BG_BLACK))
        })
        .collect();
    Line::from(spans)
}

pub fn base_block() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .style(Style::default().fg(AMBER_PRIMARY).bg(BG_BLACK))
        .border_style(Style::default().fg(AMBER_DIM).bg(BG_BLACK))
}

pub fn focused_block() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .style(Style::default().fg(AMBER_PRIMARY).bg(PANEL_BG))
        .border_style(Style::default().fg(AMBER_PRIMARY).bg(PANEL_BG))
}

pub fn alert_block() -> Block<'static> {
    Block::default()
        .borders(Borders::ALL)
        .style(Style::default().fg(AMBER_ALERT).bg(PANEL_BG))
        .border_style(Style::default().fg(AMBER_ALERT).bg(PANEL_BG))
}

pub fn muted() -> Style {
    Style::default().fg(AMBER_DIM).bg(BG_BLACK)
}

pub fn highlight() -> Style {
    Style::default()
        .fg(AMBER_BRIGHT)
        .bg(BG_BLACK)
        .add_modifier(Modifier::BOLD)
}

fn rgb(color: RgbColor) -> Color {
    let (r, g, b) = color.channels();
    Color::Rgb(r, g, b)
}

fn map_border_style(style: BorderStyle) -> BorderType {
    match style {
        BorderStyle::Plain => BorderType::Plain,
        BorderStyle::Rounded => BorderType::Rounded,
        BorderStyle::Double => BorderType::Double,
        BorderStyle::Thick => BorderType::Thick,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Theme {
    bg: Color,
    panel_bg: Color,
    primary: Color,
    bright: Color,
    dim: Color,
    dark: Color,
    alert: Color,
    border_type: BorderType,
    compact_header: String,
    banner_rows: Vec<String>,
    use_builtin_banner_coloring: bool,
}

impl Default for Theme {
    fn default() -> Self {
        Self::from_config(&ThemeConfig::default())
    }
}

impl Theme {
    pub fn from_config(config: &ThemeConfig) -> Self {
        let compact_header = sanitize_single_line(&config.chrome.compact_header);
        let banner_rows: Vec<String> = config
            .chrome
            .banner
            .iter()
            .map(|row| sanitize_single_line(row))
            .collect();
        let use_builtin_banner_coloring = banner_rows.len() == DEFAULT_BANNER.len()
            && banner_rows
                .iter()
                .zip(DEFAULT_BANNER.iter())
                .all(|(row, default_row)| row == default_row);

        Self {
            bg: rgb(config.palette.bg),
            panel_bg: rgb(config.palette.panel_bg),
            primary: rgb(config.palette.primary),
            bright: rgb(config.palette.bright),
            dim: rgb(config.palette.dim),
            dark: rgb(config.palette.dark),
            alert: rgb(config.palette.alert),
            border_type: map_border_style(config.chrome.border_style),
            compact_header,
            banner_rows,
            use_builtin_banner_coloring,
        }
    }

    pub const fn bg(&self) -> Color {
        self.bg
    }

    pub const fn panel_bg(&self) -> Color {
        self.panel_bg
    }

    pub const fn primary(&self) -> Color {
        self.primary
    }

    pub const fn bright(&self) -> Color {
        self.bright
    }

    pub const fn dim(&self) -> Color {
        self.dim
    }

    pub const fn dark(&self) -> Color {
        self.dark
    }

    pub const fn alert(&self) -> Color {
        self.alert
    }

    pub const fn panel_bg_for(&self, focused: bool) -> Color {
        if focused { self.panel_bg } else { self.bg }
    }

    pub const fn border_type(&self) -> BorderType {
        self.border_type
    }

    pub fn compact_header(&self) -> &str {
        &self.compact_header
    }

    pub fn banner_rows(&self) -> &[String] {
        &self.banner_rows
    }

    pub fn base_block(&self) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(self.border_type)
            .style(Style::default().fg(self.primary).bg(self.bg))
            .border_style(Style::default().fg(self.dim).bg(self.bg))
    }

    pub fn focused_block(&self) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(self.border_type)
            .style(Style::default().fg(self.primary).bg(self.panel_bg))
            .border_style(Style::default().fg(self.primary).bg(self.panel_bg))
    }

    pub fn alert_block(&self) -> Block<'static> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(self.border_type)
            .style(Style::default().fg(self.alert).bg(self.panel_bg))
            .border_style(Style::default().fg(self.alert).bg(self.panel_bg))
    }

    pub fn muted(&self) -> Style {
        Style::default().fg(self.dim).bg(self.bg)
    }

    pub fn highlight(&self) -> Style {
        Style::default()
            .fg(self.bright)
            .bg(self.bg)
            .add_modifier(Modifier::BOLD)
    }

    pub fn banner_line(&self, row: usize) -> Line<'static> {
        let Some(text) = self.banner_rows.get(row) else {
            return Line::default();
        };
        if self.use_builtin_banner_coloring {
            let row_1 = row + 1;
            let spans: Vec<Span<'static>> = text
                .char_indices()
                .map(|(col_0, ch)| {
                    let col_1 = col_0 + 1;
                    let fg = if row_1 == 1 || row_1 == 9 {
                        self.dark
                    } else if (3..=7).contains(&row_1) && (13..=54).contains(&col_1) {
                        self.primary
                    } else if matches!(ch, '@' | 'O' | '*' | '(' | ')') {
                        self.bright
                    } else {
                        self.dim
                    };
                    Span::styled(ch.to_string(), Style::default().fg(fg).bg(self.bg))
                })
                .collect();
            Line::from(spans)
        } else {
            Line::from(Span::styled(
                text.clone(),
                Style::default().fg(self.primary).bg(self.bg),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span_at(row_1_based: usize, col_1_based: usize) -> Span<'static> {
        let line = banner_line(row_1_based - 1);
        line.spans[col_1_based - 1].clone()
    }

    #[test]
    fn palette_rgb_values() {
        assert_eq!(BG_BLACK, Color::Rgb(0, 0, 0));
        assert_eq!(PANEL_BG, Color::Rgb(12, 8, 0));
        assert_eq!(AMBER_PRIMARY, Color::Rgb(255, 176, 0));
        assert_eq!(AMBER_BRIGHT, Color::Rgb(255, 216, 102));
        assert_eq!(AMBER_DIM, Color::Rgb(153, 99, 0));
        assert_eq!(AMBER_DARK, Color::Rgb(92, 58, 0));
        assert_eq!(AMBER_ALERT, Color::Rgb(255, 85, 0));

        assert_eq!(muted().fg, Some(AMBER_DIM));
        assert_eq!(muted().bg, Some(BG_BLACK));
        assert_eq!(highlight().fg, Some(AMBER_BRIGHT));
        assert_eq!(highlight().bg, Some(BG_BLACK));
        assert!(highlight().add_modifier.contains(Modifier::BOLD));

        let _ = base_block();
        let _ = focused_block();
        let _ = alert_block();
        assert!(COMPACT_HEADER.contains("O R R E R Y"));
    }

    #[test]
    fn banner_shape() {
        assert_eq!(BANNER.len(), 9);
        for row in BANNER {
            assert!(row.is_ascii());
            assert!(row.len() <= 72);
        }
        assert!(banner_line(9).spans.is_empty());
    }

    #[test]
    fn banner_matches_spec_block() {
        let spec = include_str!("../../../ORRERY_TECHNICAL_SPECIFICATION.md");
        let mut lines = spec.lines();
        for line in lines.by_ref() {
            if line.starts_with("Full banner (9 rows") {
                break;
            }
        }
        for line in lines.by_ref() {
            if line == "```text" {
                break;
            }
        }
        let spec_banner: Vec<&str> = lines.take(9).collect();
        assert_eq!(spec_banner.len(), 9);
        assert_eq!(spec_banner.as_slice(), &BANNER);
    }

    #[test]
    fn banner_letter_cell_is_primary() {
        let span = span_at(3, 15);
        assert_eq!(span.content.as_ref(), "_");
        assert_eq!(span.style.fg, Some(AMBER_PRIMARY));
    }

    #[test]
    fn banner_planet_cell_is_bright() {
        let span = span_at(5, 3);
        assert_eq!(span.content.as_ref(), "@");
        assert_eq!(span.style.fg, Some(AMBER_BRIGHT));
    }

    #[test]
    fn banner_orbit_cell_is_dim() {
        let span = span_at(2, 13);
        assert_eq!(span.content.as_ref(), "~");
        assert_eq!(span.style.fg, Some(AMBER_DIM));
    }

    #[test]
    fn banner_star_rows_are_dark() {
        for row_1 in [1, 9] {
            let line = banner_line(row_1 - 1);
            assert!(!line.spans.is_empty());
            for span in &line.spans {
                assert_eq!(span.style.fg, Some(AMBER_DARK));
            }
        }
    }

    #[test]
    fn default_theme_matches_builtin_constants_and_banner() {
        let theme = Theme::default();

        assert_eq!(theme.bg(), BG_BLACK);
        assert_eq!(theme.panel_bg(), PANEL_BG);
        assert_eq!(theme.primary(), AMBER_PRIMARY);
        assert_eq!(theme.bright(), AMBER_BRIGHT);
        assert_eq!(theme.dim(), AMBER_DIM);
        assert_eq!(theme.dark(), AMBER_DARK);
        assert_eq!(theme.alert(), AMBER_ALERT);
        assert_eq!(theme.panel_bg_for(false), BG_BLACK);
        assert_eq!(theme.panel_bg_for(true), PANEL_BG);
        assert_eq!(theme.border_type(), BorderType::Plain);
        assert_eq!(theme.compact_header(), COMPACT_HEADER);
        assert_eq!(theme.banner_rows().len(), BANNER.len());
        assert_eq!(theme.muted(), muted());
        assert_eq!(theme.highlight(), highlight());

        for r in 0..=9 {
            assert_eq!(
                theme.banner_line(r),
                banner_line(r),
                "banner_line mismatch at row {r}"
            );
        }
    }

    #[test]
    fn custom_theme_maps_palette_border_and_sanitizes_chrome() {
        use orrery_core::theme::{ThemeChrome, ThemePalette};

        let palette = ThemePalette {
            bg: RgbColor::new(10, 20, 30),
            panel_bg: RgbColor::new(15, 25, 35),
            primary: RgbColor::new(100, 200, 150),
            bright: RgbColor::new(180, 255, 210),
            dim: RgbColor::new(60, 120, 90),
            dark: RgbColor::new(30, 60, 45),
            alert: RgbColor::new(240, 40, 60),
        };
        let mut config = ThemeConfig {
            palette,
            chrome: ThemeChrome {
                border_style: BorderStyle::Rounded,
                compact_header: "\x1b[31mSOLAR\x1b[0m\t\x1b]0;evil\x07HDR\u{009b}2J\x07".into(),
                banner: vec![
                    "\x1b[1mROW1\x1b[0m\x07".into(),
                    "ROW2\u{0085}\tOK".into(),
                    "\x1b]2;x\x1b\\ROW3\x7f".into(),
                ],
            },
        };

        let rounded = Theme::from_config(&config);
        assert_eq!(rounded.bg(), Color::Rgb(10, 20, 30));
        assert_eq!(rounded.panel_bg(), Color::Rgb(15, 25, 35));
        assert_eq!(rounded.primary(), Color::Rgb(100, 200, 150));
        assert_eq!(rounded.bright(), Color::Rgb(180, 255, 210));
        assert_eq!(rounded.dim(), Color::Rgb(60, 120, 90));
        assert_eq!(rounded.dark(), Color::Rgb(30, 60, 45));
        assert_eq!(rounded.alert(), Color::Rgb(240, 40, 60));
        assert_eq!(rounded.panel_bg_for(false), Color::Rgb(10, 20, 30));
        assert_eq!(rounded.panel_bg_for(true), Color::Rgb(15, 25, 35));
        assert_eq!(rounded.border_type(), BorderType::Rounded);
        assert_eq!(rounded.compact_header(), "SOLAR HDR");
        assert!(!rounded.compact_header().contains('\x1b'));
        assert_eq!(rounded.banner_rows(), &["ROW1", "ROW2 OK", "ROW3"]);

        let row0 = rounded.banner_line(0);
        assert_eq!(row0.spans.len(), 1);
        assert_eq!(row0.spans[0].content.as_ref(), "ROW1");
        assert_eq!(
            row0.spans[0].style,
            Style::default()
                .fg(Color::Rgb(100, 200, 150))
                .bg(Color::Rgb(10, 20, 30))
        );
        assert!(rounded.banner_line(3).spans.is_empty());

        config.chrome.border_style = BorderStyle::Double;
        assert_eq!(
            Theme::from_config(&config).border_type(),
            BorderType::Double
        );

        config.chrome.border_style = BorderStyle::Thick;
        assert_eq!(Theme::from_config(&config).border_type(), BorderType::Thick);
    }
}
