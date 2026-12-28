# Themes

Orrery supports optional RON theme files to customize the TUI color palette, borders, compact header, and startup banner.

## Theme Discovery and Limits

Themes are discovered from two directories:
- Global themes: `~/.config/orrery/themes/<name>.ron`
- Project themes: `.orrery/themes/<name>.ron` (overrides a global theme with the same `<name>`)

When `theme` is unset in `.orrery/project.toml` or set to `default`, Orrery falls back to its built-in `default` theme.

Validation and safety limits:
- Maximum theme file size: `65536` bytes (`64 KiB`).
- Symlink containment: theme files must resolve inside their `themes/` directory; symlinks escaping the `themes/` directory are rejected.
- Unknown RON fields are rejected (`deny_unknown_fields`). Omitted fields fall back to their built-in defaults.

## RON Schema

A theme file deserializes into `ThemeConfig`:

- `palette` (`ThemePalette`): RGB 3-tuples `(r, g, b)` where each channel is `0..=255`:
  - `bg`: main background color (default `(0, 0, 0)`)
  - `panel_bg`: panel background color (default `(12, 8, 0)`)
  - `primary`: primary foreground color (default `(255, 176, 0)`)
  - `bright`: highlighted foreground color (default `(255, 216, 102)`)
  - `dim`: secondary/muted foreground color (default `(153, 99, 0)`)
  - `dark`: low-emphasis border/accent color (default `(92, 58, 0)`)
  - `alert`: error/warning accent color (default `(255, 85, 0)`)
- `chrome` (`ThemeChrome`):
  - `border_style` (`BorderStyle`): `Plain` (default), `Rounded`, `Double`, or `Thick`.
  - `compact_header` (`String`): single-line header string; at most `200` characters, must not contain `\n` or `\r`, and must remain non-empty after stripping ANSI escape sequences and control characters.
  - `banner` (`Vec<String>`): `1` to `9` lines; each line must be at most `120` characters and must not contain `\n` or `\r`.

## Selecting a Theme

List all discovered themes (built-in, global, and project):

```bash
orrery theme list
```

Print discovered themes as JSON:

```bash
orrery theme list --json
```

Set the active project theme:

```bash
orrery config set theme <name>
```

You can also pick a theme interactively in the TUI by opening the `Settings` modal (`s`) and pressing `t`.

## Minimal Valid RON Example

Save the following file as `.orrery/themes/slate.ron` (or `~/.config/orrery/themes/slate.ron`) and activate it with `orrery config set theme slate`:

```ron
(
    palette: (
        bg: (16, 20, 24),
        panel_bg: (24, 30, 36),
        primary: (220, 230, 240),
        bright: (255, 255, 255),
        dim: (130, 145, 160),
        dark: (64, 76, 88),
        alert: (235, 95, 75),
    ),
    chrome: (
        border_style: Rounded,
        compact_header: "ORRERY // WORKFLOW ORCHESTRATOR",
        banner: [
            "ORRERY WORKFLOW ORCHESTRATOR",
        ],
    ),
)
```
