use std::collections::VecDeque;

use orrery_core::checkpoint::StepStatus;
use orrery_core::config::{
    AGENT_CLI_GUARDRAIL_NOTE, AgentBackend, CatalogKind, CatalogSource, ExecutionMode, HookEvent,
};
use orrery_core::lifecycle::{FindingDecision, FindingDisposition};
use orrery_core::stream_log::{StreamEvent, StreamEventKind};
use orrery_core::theme::BUILTIN_THEME_NAME;
use ratatui::Frame;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use crate::app::{
    AgentBackendKind, App, CatalogFormKind, CatalogFormState, CatalogListState, CatalogTab, Focus,
    InferenceLifecycleKind, McpTransportKind, Modal, RunStatus, Selector, SelectorKind,
};
use crate::layout::{BANNER_MIN_HEIGHT, StageColumn, UiLayoutRegions, UiRegion, inner_rect};
use crate::theme::Theme;

const TOO_SMALL_NOTICE: &str = "Terminal too small (need 80×24)";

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

fn sanitize(s: &str, preserve_newlines: bool) -> String {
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
            '\t' => out.push(' '),
            '\n' => {
                if preserve_newlines {
                    out.push('\n');
                } else {
                    out.push(' ');
                }
            }
            '\r' | '\u{0000}'..='\u{001f}' | '\u{007f}'..='\u{009f}' => {}
            _ => out.push(ch),
        }
    }
    out
}

pub(crate) fn sanitize_single_line(s: &str) -> String {
    sanitize(s, false)
}

fn sanitize_multiline(s: &str) -> String {
    sanitize(s, true)
}

fn truncate_to_display_width(s: &str, max_width: usize) -> &str {
    if max_width == 0 {
        return "";
    }
    let mut end = 0;
    for (idx, ch) in s.char_indices() {
        let next_end = idx + ch.len_utf8();
        if display_width(&s[..next_end]) > max_width {
            break;
        }
        end = next_end;
    }
    &s[..end]
}

fn tail_to_display_width(s: &str, max_width: usize) -> &str {
    if max_width == 0 {
        return "";
    }
    if display_width(s) <= max_width {
        return s;
    }
    let mut start = s.len();
    for (idx, _) in s.char_indices().rev() {
        if display_width(&s[idx..]) > max_width {
            break;
        }
        start = idx;
    }
    &s[start..]
}

fn fit_styled_spans(spans: Vec<(String, Style)>, max_width: usize) -> Line<'static> {
    let mut remaining = max_width;
    let mut out = Vec::with_capacity(spans.len());
    for (text, style) in spans {
        if remaining == 0 {
            break;
        }
        let fit = truncate_to_display_width(&text, remaining);
        if fit.is_empty() {
            break;
        }
        remaining = remaining.saturating_sub(display_width(fit));
        out.push(Span::styled(fit.to_string(), style));
    }
    Line::from(out)
}

pub fn render(frame: &mut Frame, app: &App, regions: &UiLayoutRegions) {
    let area = frame.area();
    let theme = &app.theme;
    frame.render_widget(
        Block::default().style(Style::default().fg(theme.primary()).bg(theme.bg())),
        area,
    );

    if regions.too_small {
        render_too_small(frame, area, theme);
        return;
    }

    render_header(frame, app, regions.header, area.height >= BANNER_MIN_HEIGHT);
    render_top_menu(frame, app, regions);
    render_steps_panel(frame, app, regions.steps_panel);
    render_stage_canvas(frame, app, regions);
    render_live_stream(frame, app, regions.live_stream);
    render_footer_menu(frame, app, regions);
    render_modal(frame, app, area);
}

fn panel_block(theme: &Theme, focused: bool, title: &'static str) -> Block<'static> {
    if focused {
        theme.focused_block().title(title)
    } else {
        theme.base_block().title(title)
    }
}

fn render_too_small(frame: &mut Frame, area: Rect, theme: &Theme) {
    if area.width == 0 || area.height == 0 {
        return;
    }
    let y = area.y + area.height / 2;
    let row = Rect::new(area.x, y, area.width, 1);
    let notice = Paragraph::new(TOO_SMALL_NOTICE)
        .alignment(Alignment::Center)
        .style(Style::default().fg(theme.alert()).bg(theme.bg()));
    frame.render_widget(notice, row);
}

fn status_badge_label(status: RunStatus) -> &'static str {
    match status {
        RunStatus::Idle => "[IDLE]",
        RunStatus::Running => "[RUNNING]",
        RunStatus::AwaitingOperator => "[AWAITING OPERATOR]",
        RunStatus::Passed => "[PASSED]",
        RunStatus::Error => "[ERROR]",
    }
}

fn status_badge_style(status: RunStatus, theme: &Theme) -> Style {
    match status {
        RunStatus::Idle => theme.muted(),
        RunStatus::Running => theme.highlight(),
        RunStatus::AwaitingOperator => Style::default()
            .fg(theme.alert())
            .bg(theme.bg())
            .add_modifier(Modifier::BOLD),
        RunStatus::Passed => Style::default()
            .fg(theme.primary())
            .bg(theme.bg())
            .add_modifier(Modifier::BOLD),
        RunStatus::Error => Style::default()
            .fg(theme.alert())
            .bg(theme.bg())
            .add_modifier(Modifier::BOLD),
    }
}

fn render_header(frame: &mut Frame, app: &App, rect: Rect, full_banner: bool) {
    let theme = &app.theme;
    let badge = status_badge_label(app.status);
    let badge_style = status_badge_style(app.status, theme);
    let path_display = format!(
        " {} ",
        sanitize_single_line(&app.project_root.display().to_string())
    );

    let mut block = theme
        .base_block()
        .title(Line::from(Span::styled(path_display, theme.muted())))
        .title_top(Line::from(Span::styled(format!(" {badge} "), badge_style)).right_aligned());

    if let Some(msg) = &app.status_message {
        block = block.title_bottom(Line::from(Span::styled(
            format!(" {} ", sanitize_single_line(msg)),
            Style::default().fg(theme.alert()).bg(theme.bg()),
        )));
    }

    frame.render_widget(block, rect);

    let inner = inner_rect(rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    if full_banner && inner.height >= 9 {
        let lines: Vec<Line<'static>> = (0..theme.banner_rows().len())
            .map(|row| theme.banner_line(row))
            .collect();
        let paragraph =
            Paragraph::new(lines).style(Style::default().fg(theme.primary()).bg(theme.bg()));
        frame.render_widget(paragraph, inner);
    } else {
        let badge_len = display_width(badge);
        let inner_w = usize::from(inner.width);
        let max_left_w = inner_w.saturating_sub(badge_len);
        let left = truncate_to_display_width(theme.compact_header(), max_left_w);
        let left_len = display_width(left);
        let pad = inner_w.saturating_sub(left_len.saturating_add(badge_len));
        let padding = " ".repeat(pad);
        let line = Line::from(vec![
            Span::styled(left, Style::default().fg(theme.primary()).bg(theme.bg())),
            Span::styled(padding, Style::default().fg(theme.dim()).bg(theme.bg())),
            Span::styled(badge, badge_style),
        ]);
        let row = Rect::new(inner.x, inner.y, inner.width, 1);
        frame.render_widget(
            Paragraph::new(line).style(Style::default().fg(theme.primary()).bg(theme.bg())),
            row,
        );
    }
}

fn render_top_menu(frame: &mut Frame, app: &App, regions: &UiLayoutRegions) {
    let theme = &app.theme;
    let focused = app.focus == Focus::TopMenu;
    let bg = theme.panel_bg_for(focused);
    let block = panel_block(theme, focused, " Controls ");
    frame.render_widget(block, regions.top_menu);

    let (passed_x, passed_y) =
        if app.config.execution_mode == ExecutionMode::Loop && app.config.cycle_count > 0 {
            (app.run_passed, app.config.cycle_count)
        } else {
            let passed_count = app
                .step_statuses
                .iter()
                .filter(|&&s| s == StepStatus::Passed)
                .count();
            let total_steps = app
                .plan
                .as_ref()
                .map_or(app.step_statuses.len(), |p| p.steps.len());
            (passed_count, total_steps)
        };

    for (idx, &(region, rect)) in regions.top_items.iter().enumerate() {
        let selected = focused && app.top_index == idx;
        let (label, base_style) = match region {
            UiRegion::IngestButton => (
                "[Ingest]".to_string(),
                Style::default().fg(theme.primary()).bg(bg),
            ),
            UiRegion::ModeToggle => {
                let mode_str = match app.config.execution_mode {
                    ExecutionMode::Run => "[Mode: RUN]",
                    ExecutionMode::Loop => "[Mode: LOOP]",
                };
                (
                    mode_str.to_string(),
                    Style::default().fg(theme.primary()).bg(bg),
                )
            }
            UiRegion::CyclesControl => {
                let style = if app.config.execution_mode == ExecutionMode::Run {
                    theme.muted().bg(bg)
                } else {
                    Style::default().fg(theme.primary()).bg(bg)
                };
                (format!("[Cycles: {}]", app.config.cycle_count), style)
            }
            UiRegion::PassedCounter => (
                format!("[Passed: {passed_x}/{passed_y}]"),
                theme.muted().bg(bg),
            ),
            UiRegion::StagesMinus => (
                "[-]".to_string(),
                Style::default().fg(theme.primary()).bg(bg),
            ),
            UiRegion::StagesPlus => (
                "[+]".to_string(),
                Style::default().fg(theme.primary()).bg(bg),
            ),
            _ => continue,
        };

        let style = if selected {
            theme.highlight().bg(bg)
        } else {
            base_style
        };
        frame.render_widget(Paragraph::new(label).style(style), rect);

        if region == UiRegion::PassedCounter {
            let stages_label = "[Stages:";
            let stages_x = rect.x.saturating_add(rect.width).saturating_add(1);
            let right_bound = regions
                .top_menu
                .x
                .saturating_add(regions.top_menu.width)
                .saturating_sub(1);
            if stages_x < right_bound {
                let w = u16::try_from(stages_label.len())
                    .unwrap_or(8)
                    .min(right_bound - stages_x);
                frame.render_widget(
                    Paragraph::new(stages_label).style(Style::default().fg(theme.primary()).bg(bg)),
                    Rect::new(stages_x, rect.y, w, 1),
                );
            }
        } else if region == UiRegion::StagesMinus {
            let count_str = format!("{:>2}", app.config.stages.len());
            let count_x = rect.x.saturating_add(rect.width).saturating_add(1);
            let right_bound = regions
                .top_menu
                .x
                .saturating_add(regions.top_menu.width)
                .saturating_sub(1);
            if count_x < right_bound {
                let w = u16::try_from(count_str.len())
                    .unwrap_or(2)
                    .min(right_bound - count_x);
                frame.render_widget(
                    Paragraph::new(count_str).style(Style::default().fg(theme.primary()).bg(bg)),
                    Rect::new(count_x, rect.y, w, 1),
                );
            }
        } else if region == UiRegion::StagesPlus {
            let close_x = rect.x.saturating_add(rect.width).saturating_add(1);
            let right_bound = regions
                .top_menu
                .x
                .saturating_add(regions.top_menu.width)
                .saturating_sub(1);
            if close_x < right_bound {
                frame.render_widget(
                    Paragraph::new("]").style(Style::default().fg(theme.primary()).bg(bg)),
                    Rect::new(close_x, rect.y, 1, 1),
                );
            }
        }
    }
}

fn step_status_badge(status: StepStatus) -> &'static str {
    match status {
        StepStatus::Pending => "[ ]",
        StepStatus::InProgress => "[>]",
        StepStatus::Passed => "[✓]",
        StepStatus::AwaitingOperator => "[?]",
        StepStatus::Failed => "[!]",
        StepStatus::Deferred => "[»]",
    }
}

fn step_status_style(status: StepStatus, bg: Color, theme: &Theme) -> Style {
    match status {
        StepStatus::Pending | StepStatus::Deferred => theme.muted().bg(bg),
        StepStatus::InProgress => Style::default()
            .fg(theme.bright())
            .bg(bg)
            .add_modifier(Modifier::BOLD),
        StepStatus::Passed => Style::default().fg(theme.primary()).bg(bg),
        StepStatus::AwaitingOperator | StepStatus::Failed => Style::default()
            .fg(theme.alert())
            .bg(bg)
            .add_modifier(Modifier::BOLD),
    }
}

fn render_steps_panel(frame: &mut Frame, app: &App, rect: Rect) {
    let theme = &app.theme;
    let focused = app.focus == Focus::StepsPanel;
    let bg = theme.panel_bg_for(focused);
    frame.render_widget(panel_block(theme, focused, " Plan Steps "), rect);

    let inner = inner_rect(rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let step_count = app
        .plan
        .as_ref()
        .map_or(0, |p| p.steps.len())
        .max(app.step_statuses.len());

    if step_count == 0 {
        frame.render_widget(
            Paragraph::new("(no plan)").style(theme.muted().bg(bg)),
            inner,
        );
        return;
    }

    let visible_rows = usize::from(inner.height);
    let scroll_start = app.step_scroll.min(step_count);

    let mut lines = Vec::with_capacity(visible_rows);
    for idx in scroll_start..(scroll_start + visible_rows).min(step_count) {
        let status = app
            .step_statuses
            .get(idx)
            .copied()
            .unwrap_or(StepStatus::Pending);
        let badge = step_status_badge(status);
        let label = if let Some(step) = app.plan.as_ref().and_then(|p| p.steps.get(idx)) {
            format!("{badge} {}", sanitize_single_line(&step.title))
        } else {
            format!("{badge} Step {}", idx + 1)
        };
        let style = if focused && idx == app.step_selected {
            theme.highlight().bg(bg)
        } else {
            step_status_style(status, bg, theme)
        };
        lines.push(Line::from(Span::styled(label, style)));
    }

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().fg(theme.primary()).bg(bg)),
        inner,
    );
}

fn agent_backend_tag(backend: &AgentBackend) -> &'static str {
    match backend {
        AgentBackend::LocalModel { .. } => "LM",
        AgentBackend::AgentCli { .. } => "CLI",
        AgentBackend::CloudApi { .. } => "API",
    }
}

fn render_stage_canvas(frame: &mut Frame, app: &App, regions: &UiLayoutRegions) {
    let theme = &app.theme;
    let focused = app.focus == Focus::StageCanvas;
    let bg = theme.panel_bg_for(focused);
    frame.render_widget(
        panel_block(theme, focused, " Stages "),
        regions.stage_canvas,
    );

    for col in &regions.stage_columns {
        render_stage_column(frame, app, col, focused, bg);
    }
}

fn render_stage_column(
    frame: &mut Frame,
    app: &App,
    col: &StageColumn,
    canvas_focused: bool,
    bg: Color,
) {
    let theme = &app.theme;
    let stage_selected = canvas_focused && app.stage_selected == col.index;
    let header_selected = stage_selected && app.slot_selected == 0;

    let role_label = sanitize_single_line(
        app.config
            .stages
            .get(col.index)
            .map(|s| s.role_id.as_str())
            .filter(|id| !id.trim().is_empty())
            .unwrap_or("(select role)"),
    );

    let header_title = format!(" S{} ", col.index + 1);
    let header_block = if header_selected {
        theme.focused_block().title(header_title)
    } else {
        theme
            .base_block()
            .title(header_title)
            .style(Style::default().fg(theme.primary()).bg(bg))
            .border_style(Style::default().fg(theme.dim()).bg(bg))
    };
    let header_bg = if header_selected {
        theme.panel_bg()
    } else {
        bg
    };
    let header_style = if header_selected {
        theme.highlight().bg(header_bg)
    } else {
        Style::default().fg(theme.primary()).bg(header_bg)
    };
    let header_widget = Paragraph::new(role_label)
        .block(header_block)
        .style(header_style);
    frame.render_widget(header_widget, col.header);

    let unlocked = app.unlocked_slots(col.index);
    let assigned = app
        .config
        .stages
        .get(col.index)
        .map_or(&[][..], |s| s.agent_ids.as_slice());

    for &(slot_idx, slot_rect) in &col.slots {
        let slot_selected = stage_selected && app.slot_selected == slot_idx + 1;
        if slot_idx >= unlocked {
            let locked_style = Style::default().fg(theme.dark()).bg(bg);
            frame.render_widget(Paragraph::new(" [locked]").style(locked_style), slot_rect);
            continue;
        }

        let (text, base_style) = if let Some(agent_id) = assigned.get(slot_idx) {
            let tag = app
                .agents
                .iter()
                .find(|a| a.agent_id == *agent_id)
                .map_or("?", |a| agent_backend_tag(&a.backend));
            (
                format!(" [{tag}] {}", sanitize_single_line(agent_id)),
                Style::default().fg(theme.primary()).bg(bg),
            )
        } else {
            (" [+ assign]".to_string(), theme.muted().bg(bg))
        };

        let style = if slot_selected {
            theme.highlight().bg(bg)
        } else {
            base_style
        };
        frame.render_widget(Paragraph::new(text).style(style), slot_rect);
    }
}

fn is_alert_event(event: &StreamEvent) -> bool {
    if event.kind == StreamEventKind::Error {
        return true;
    }
    let lower = event.text.to_ascii_lowercase();
    lower.contains("denied")
        || lower.contains("denial")
        || (event.kind == StreamEventKind::GateResult && lower.contains("failed"))
}

fn stream_event_style(event: &StreamEvent, bg: Color, theme: &Theme) -> Style {
    if is_alert_event(event) {
        Style::default().fg(theme.alert()).bg(bg)
    } else {
        match event.kind {
            StreamEventKind::Reasoning => theme.muted().bg(bg),
            StreamEventKind::SystemNotice => Style::default().fg(theme.bright()).bg(bg),
            StreamEventKind::Output
            | StreamEventKind::ToolCall
            | StreamEventKind::ReportSaved
            | StreamEventKind::GateResult => Style::default().fg(theme.primary()).bg(bg),
            StreamEventKind::Error => Style::default().fg(theme.alert()).bg(bg),
        }
    }
}

const WRAP_INDENT: &str = "  ";

fn display_width(s: &str) -> usize {
    Span::raw(s).width()
}

fn split_by_display_width(s: &str, cap: usize) -> Option<(usize, char)> {
    let mut split_byte = 0;
    for (idx, ch) in s.char_indices() {
        let next_end = idx + ch.len_utf8();
        if display_width(&s[..next_end]) > cap {
            if split_byte == 0 {
                // Single character wider than `cap`: take it to guarantee forward progress.
                let next_ch = s[next_end..].chars().next();
                return next_ch.map(|nc| (next_end, nc));
            }
            return Some((split_byte, ch));
        }
        split_byte = next_end;
    }
    None
}

fn wrap_stream_text(text: &str, width: usize) -> Vec<String> {
    if width == 0 {
        return Vec::new();
    }

    let mut rows = Vec::new();
    for piece in text.split('\n') {
        let mut rest = piece;
        if rest.is_empty() {
            let prefix = if rows.is_empty() || width <= WRAP_INDENT.len() {
                ""
            } else {
                WRAP_INDENT
            };
            rows.push(prefix.to_string());
            continue;
        }

        while !rest.is_empty() {
            let (prefix, cap) = if rows.is_empty() || width <= WRAP_INDENT.len() {
                ("", width)
            } else {
                (WRAP_INDENT, width - WRAP_INDENT.len())
            };

            if let Some((split_byte, next_ch)) = split_by_display_width(rest, cap) {
                let head = &rest[..split_byte];
                let (line, tail) = if next_ch != ' ' {
                    if let Some(space_idx) = head.rfind(' ').filter(|&idx| idx > 0) {
                        (head[..space_idx].trim_end(), &rest[space_idx..])
                    } else {
                        (head, &rest[split_byte..])
                    }
                } else {
                    (head, &rest[split_byte..])
                };
                rows.push(format!("{prefix}{line}"));
                rest = tail.trim_start();
            } else {
                rows.push(format!("{prefix}{rest}"));
                break;
            }
        }
    }

    rows
}

fn format_stream_event(event: &StreamEvent) -> String {
    let text = sanitize_multiline(&event.text);
    match (&event.agent_id, event.stage_index) {
        (Some(agent), Some(stage)) => {
            format!("[S{}:{}] {text}", stage + 1, sanitize_single_line(agent))
        }
        (Some(agent), None) => format!("[{}] {text}", sanitize_single_line(agent)),
        (None, _) => text,
    }
}

/// Wrapped Live Stream rows, newest event first, counted up to `limit`.
pub(crate) fn live_stream_rows(
    stream: &VecDeque<StreamEvent>,
    width: usize,
    limit: usize,
) -> usize {
    let mut rows = 0;
    for event in stream.iter().rev() {
        if rows >= limit {
            break;
        }
        rows += wrap_stream_text(&format_stream_event(event), width).len();
    }
    rows.min(limit)
}

fn render_live_stream(frame: &mut Frame, app: &App, rect: Rect) {
    let theme = &app.theme;
    let focused = app.focus == Focus::LiveStream;
    let bg = theme.panel_bg_for(focused);
    frame.render_widget(panel_block(theme, focused, " Live Stream "), rect);

    let inner = inner_rect(rect);
    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let visible_rows = usize::from(inner.height);
    let width = usize::from(inner.width);
    let needed = app.stream_scroll.saturating_add(visible_rows);

    let mut rows: Vec<(String, Style)> = Vec::new();
    for event in app.stream.iter().rev() {
        let style = stream_event_style(event, bg, theme);
        let formatted = format_stream_event(event);
        for row in wrap_stream_text(&formatted, width).into_iter().rev() {
            rows.push((row, style));
            if rows.len() >= needed {
                break;
            }
        }
        if rows.len() >= needed {
            break;
        }
    }

    let scroll = app
        .stream_scroll
        .min(rows.len().saturating_sub(visible_rows));
    let end = scroll.saturating_add(visible_rows).min(rows.len());
    let lines: Vec<Line<'static>> = rows
        .drain(scroll..end)
        .rev()
        .map(|(row, style)| Line::from(Span::styled(row, style)))
        .collect();

    frame.render_widget(
        Paragraph::new(lines).style(Style::default().fg(theme.primary()).bg(bg)),
        inner,
    );
}

fn render_footer_menu(frame: &mut Frame, app: &App, regions: &UiLayoutRegions) {
    let theme = &app.theme;
    let focused = app.focus == Focus::FooterMenu;
    let bg = theme.panel_bg_for(focused);
    frame.render_widget(
        panel_block(theme, focused, " Actions "),
        regions.footer_menu,
    );

    let is_running = matches!(app.status, RunStatus::Running | RunStatus::AwaitingOperator);
    let approve_visible = app.approve_visible();

    for (idx, &(region, rect)) in regions.footer_items.iter().enumerate() {
        let label = match region {
            UiRegion::RunStopButton => {
                if is_running {
                    "[Stop]"
                } else {
                    "[Run]"
                }
            }
            UiRegion::ApproveButton => {
                if !approve_visible {
                    continue;
                }
                "[Approve]"
            }
            UiRegion::RejectButton => {
                if !approve_visible {
                    continue;
                }
                "[Reject]"
            }
            UiRegion::DeferButton => {
                if !approve_visible {
                    continue;
                }
                "[Defer]"
            }
            UiRegion::SettingsButton => "[Settings]",
            UiRegion::HelpButton => "[Help]",
            UiRegion::MouseToggle => {
                if app.mouse_capture {
                    "[Mouse: ON]"
                } else {
                    "[Mouse: OFF]"
                }
            }
            UiRegion::QuitButton => "[Quit]",
            _ => continue,
        };

        let selected = focused && app.footer_index == idx;
        let style = if selected {
            theme.highlight().bg(bg)
        } else {
            Style::default().fg(theme.primary()).bg(bg)
        };
        frame.render_widget(Paragraph::new(label).style(style), rect);
    }
}

/// Rows `paragraph` must scroll so its last wrapped row sits on the bottom
/// row of `rect` (0 when it fits). `paragraph` carries the modal's bordered
/// block, and `line_count` counts that block's two border rows too.
fn tail_scroll(paragraph: &Paragraph, rect: Rect) -> u16 {
    let rows = paragraph.line_count(rect.width.saturating_sub(2));
    u16::try_from(rows.saturating_sub(usize::from(rect.height))).unwrap_or(u16::MAX)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsFooterAction {
    Roles,
    Agents,
    McpServers,
    Inference,
    Theme,
}

const SETTINGS_FOOTER_SPEC: &[(SettingsFooterAction, &str)] = &[
    (SettingsFooterAction::Roles, "[Roles]"),
    (SettingsFooterAction::Agents, "[Agents]"),
    (SettingsFooterAction::McpServers, "[MCP]"),
    (SettingsFooterAction::Inference, "[Inference]"),
    (SettingsFooterAction::Theme, "[Theme]"),
];

const CATALOG_TABS_SPEC: &[(CatalogTab, &str)] = &[
    (CatalogTab::Roles, "[Roles]"),
    (CatalogTab::Agents, "[Agents]"),
    (CatalogTab::McpServers, "[MCP]"),
    (CatalogTab::Inference, "[Inference]"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogListAction {
    Add,
    Edit,
    Remove,
    Back,
}

const CATALOG_LIST_BUTTONS_SPEC: &[(CatalogListAction, &str)] = &[
    (CatalogListAction::Add, "[+ Add]"),
    (CatalogListAction::Edit, "[Edit]"),
    (CatalogListAction::Remove, "[Remove]"),
    (CatalogListAction::Back, "[Back]"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CatalogFormAction {
    Save,
    Next,
    Cancel,
}

const CATALOG_FORM_BUTTONS_SPEC: &[(CatalogFormAction, &str)] = &[
    (CatalogFormAction::Save, "[Save]"),
    (CatalogFormAction::Next, "[Next]"),
    (CatalogFormAction::Cancel, "[Cancel]"),
];

pub(crate) struct CatalogListGeometry {
    pub modal_rect: Rect,
    pub tabs: Vec<(CatalogTab, Rect)>,
    pub items: Vec<(usize, Rect)>,
    pub buttons: Vec<(CatalogListAction, Rect)>,
}

pub(crate) struct CatalogFormGeometry {
    pub modal_rect: Rect,
    pub fields: Vec<(usize, Rect)>,
    pub buttons: Vec<(CatalogFormAction, Rect)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate1Action {
    Approve,
    Reject,
    Lint,
    Close,
}

const GATE1_BUTTONS_SPEC: &[(Gate1Action, &str)] = &[
    (Gate1Action::Approve, "[Approve]"),
    (Gate1Action::Reject, "[Reject]"),
    (Gate1Action::Lint, "[Lint]"),
    (Gate1Action::Close, "[Close]"),
];

pub(crate) struct Gate1Geometry {
    pub modal_rect: Rect,
    pub buttons: Vec<(Gate1Action, Rect)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate2Action {
    Apply,
    Cycle,
    Close,
}

const GATE2_BUTTONS_SPEC: &[(Gate2Action, &str)] = &[
    (Gate2Action::Apply, "[Apply]"),
    (Gate2Action::Cycle, "[Cycle]"),
    (Gate2Action::Close, "[Close]"),
];

pub(crate) struct Gate2Geometry {
    pub modal_rect: Rect,
    pub cards: Vec<(usize, Rect)>,
    pub buttons: Vec<(Gate2Action, Rect)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LifecycleStatusAction {
    ReviewBlind,
    ReviewContract,
    PhaseIssue,
    Close,
}

const LIFECYCLE_STATUS_BUTTONS_SPEC: &[(LifecycleStatusAction, &str)] = &[
    (LifecycleStatusAction::ReviewBlind, "[Blind Review]"),
    (LifecycleStatusAction::ReviewContract, "[Contract]"),
    (LifecycleStatusAction::PhaseIssue, "[Phase-Issue]"),
    (LifecycleStatusAction::Close, "[Close]"),
];

pub(crate) struct LifecycleStatusGeometry {
    pub modal_rect: Rect,
    pub buttons: Vec<(LifecycleStatusAction, Rect)>,
}

fn layout_button_row<T: Copy>(row_rect: Rect, spec: &[(T, &str)]) -> Vec<(T, Rect)> {
    if row_rect.height == 0 || row_rect.width == 0 {
        return Vec::new();
    }
    let right_bound = row_rect.x.saturating_add(row_rect.width);
    let mut x = row_rect.x;
    let mut items = Vec::with_capacity(spec.len());
    for &(id, label) in spec {
        let w = u16::try_from(label.len()).unwrap_or(u16::MAX);
        if x >= right_bound {
            break;
        }
        let avail_w = w.min(right_bound - x);
        items.push((id, Rect::new(x, row_rect.y, avail_w, 1)));
        x = x.saturating_add(w).saturating_add(1);
    }
    items
}

fn join_button_labels<T>(spec: &[(T, &str)]) -> String {
    spec.iter()
        .map(|(_, label)| *label)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Largest useful scroll for the open Help or Settings modal in a terminal of
/// size `area`: its wrapped rows minus the rows the modal shows. 0 for any
/// other modal.
pub(crate) fn modal_scroll_max(app: &App, area: Rect) -> u16 {
    let modal_rect = centered_modal_rect(area);
    match &app.modal {
        Modal::Help => tail_scroll(&help_paragraph(&app.theme), modal_rect),
        Modal::Settings => {
            let inner = inner_rect(modal_rect);
            let body_h = inner.height.saturating_sub(1);
            if inner.width == 0 || body_h == 0 {
                return 0;
            }
            let paragraph = settings_paragraph(app);
            let rows = paragraph.line_count(inner.width);
            u16::try_from(rows.saturating_sub(usize::from(body_h))).unwrap_or(u16::MAX)
        }
        Modal::Gate1Approval { rejecting, .. } => {
            let inner = inner_rect(catalog_modal_rect(area));
            let body_h = gate1_body_height(inner, *rejecting);
            if inner.width == 0 || body_h == 0 {
                return 0;
            }
            let paragraph = gate1_paragraph(app);
            let rows = paragraph.line_count(inner.width);
            u16::try_from(rows.saturating_sub(usize::from(body_h))).unwrap_or(u16::MAX)
        }
        Modal::Gate2Triage { decisions, .. } => {
            let inner = inner_rect(catalog_modal_rect(area));
            let list_h = gate2_list_height(inner);
            if list_h == 0 {
                return 0;
            }
            u16::try_from(decisions.len().saturating_sub(list_h)).unwrap_or(u16::MAX)
        }
        Modal::LifecycleStatus { .. } => {
            let inner = inner_rect(catalog_modal_rect(area));
            let body_h = inner.height.saturating_sub(1);
            if inner.width == 0 || body_h == 0 {
                return 0;
            }
            let paragraph = lifecycle_status_paragraph(app);
            let rows = paragraph.line_count(inner.width);
            u16::try_from(rows.saturating_sub(usize::from(body_h))).unwrap_or(u16::MAX)
        }
        _ => 0,
    }
}

pub(crate) fn centered_modal_rect(area: Rect) -> Rect {
    let w_pct = u16::try_from((u32::from(area.width) * 60) / 100).unwrap_or(40);
    let h_pct = u16::try_from((u32::from(area.height) * 50) / 100).unwrap_or(8);
    let w = w_pct.max(40).min(area.width);
    let h = h_pct.max(8).min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

pub(crate) fn settings_footer_rects(area: Rect) -> Vec<(SettingsFooterAction, Rect)> {
    let inner = inner_rect(centered_modal_rect(area));
    if inner.width == 0 || inner.height == 0 {
        return Vec::new();
    }
    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    layout_button_row(footer_rect, SETTINGS_FOOTER_SPEC)
}

pub(crate) fn catalog_modal_rect(area: Rect) -> Rect {
    let w_pct = u16::try_from((u32::from(area.width) * 85) / 100).unwrap_or(60);
    let h_pct = u16::try_from((u32::from(area.height) * 75) / 100).unwrap_or(16);
    let w = w_pct.max(60).min(area.width);
    let h = h_pct.max(16).min(area.height);
    let x = area.x + area.width.saturating_sub(w) / 2;
    let y = area.y + area.height.saturating_sub(h) / 2;
    Rect::new(x, y, w, h)
}

fn render_modal(frame: &mut Frame, app: &App, area: Rect) {
    if app.modal == Modal::None {
        return;
    }

    let theme = &app.theme;
    let modal_rect = match &app.modal {
        Modal::CatalogList(_)
        | Modal::CatalogForm(_)
        | Modal::Gate1Approval { .. }
        | Modal::Gate2Triage { .. }
        | Modal::LifecycleStatus { .. } => catalog_modal_rect(area),
        _ => centered_modal_rect(area),
    };
    frame.render_widget(Clear, modal_rect);

    match &app.modal {
        Modal::None => {}
        Modal::Ingest {
            input,
            marker,
            marker_focused,
        } => {
            let block = theme.focused_block().title(" Ingest Plan ");
            let focused_style = Style::default()
                .fg(theme.bright())
                .bg(theme.panel_bg())
                .add_modifier(Modifier::BOLD);
            let normal_style = Style::default().fg(theme.primary()).bg(theme.panel_bg());
            let (path_style, marker_style) = if *marker_focused {
                (normal_style, focused_style)
            } else {
                (focused_style, normal_style)
            };
            let path_line = Line::from(Span::styled(
                format!("Path: {}", sanitize_single_line(input)),
                path_style,
            ));
            let marker_line = Line::from(Span::styled(
                format!("Marker: {}", sanitize_single_line(marker)),
                marker_style,
            ));
            let hint_line = Line::from(Span::styled(
                "Tab switches field (Enter to ingest, Esc to cancel)",
                Style::default().fg(theme.dim()).bg(theme.panel_bg()),
            ));
            let inner_width = modal_rect.width.saturating_sub(2);
            let inner_height = usize::from(modal_rect.height.saturating_sub(2));
            let focused_lines = if *marker_focused {
                vec![path_line.clone(), marker_line.clone()]
            } else {
                vec![path_line.clone()]
            };
            let focused_rows = Paragraph::new(focused_lines)
                .wrap(Wrap { trim: false })
                .line_count(inner_width);
            let scroll =
                u16::try_from(focused_rows.saturating_sub(inner_height)).unwrap_or(u16::MAX);
            let widget = Paragraph::new(vec![path_line, marker_line, hint_line])
                .block(block)
                .style(Style::default().fg(theme.primary()).bg(theme.panel_bg()))
                .wrap(Wrap { trim: false })
                .scroll((scroll, 0));
            frame.render_widget(widget, modal_rect);
        }
        Modal::CyclesEntry { input } => {
            let block = theme.focused_block().title(" Set Cycles ");
            let lines = vec![
                Line::from(Span::styled(
                    format!(
                        "Cycles (0 = until out of steps): {}",
                        sanitize_single_line(input)
                    ),
                    Style::default()
                        .fg(theme.bright())
                        .bg(theme.panel_bg())
                        .add_modifier(Modifier::BOLD),
                )),
                Line::from(Span::styled(
                    "Enter to apply, Esc to cancel",
                    Style::default().fg(theme.dim()).bg(theme.panel_bg()),
                )),
            ];
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(theme.primary()).bg(theme.panel_bg()));
            frame.render_widget(widget, modal_rect);
        }
        Modal::Settings => {
            render_settings_modal(frame, app, modal_rect);
        }
        Modal::Help => {
            render_help_modal(frame, app, modal_rect);
        }
        Modal::QuitConfirm => {
            let block = theme.alert_block().title(" Confirm Quit ");
            let lines = vec![
                Line::from(Span::styled(
                    "Workflow is currently running.",
                    Style::default().fg(theme.alert()).bg(theme.panel_bg()),
                )),
                Line::from(Span::styled(
                    "Interrupt and quit? [y/Enter = Yes, n/Esc = No]",
                    Style::default()
                        .fg(theme.bright())
                        .bg(theme.panel_bg())
                        .add_modifier(Modifier::BOLD),
                )),
            ];
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(theme.alert()).bg(theme.panel_bg()));
            frame.render_widget(widget, modal_rect);
        }
        Modal::RejectFeedback { input } => {
            let block = theme.alert_block().title(" Reject Step ");
            let lines = vec![
                Line::from(Span::styled(
                    "Enter rejection feedback (Enter to submit, Esc to cancel):",
                    Style::default().fg(theme.alert()).bg(theme.panel_bg()),
                )),
                Line::from(Span::styled(
                    format!("> {}_", sanitize_single_line(input)),
                    Style::default()
                        .fg(theme.bright())
                        .bg(theme.panel_bg())
                        .add_modifier(Modifier::BOLD),
                )),
            ];
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(theme.alert()).bg(theme.panel_bg()))
                .wrap(Wrap { trim: false });
            let scroll = tail_scroll(&widget, modal_rect);
            let widget = widget.scroll((scroll, 0));
            frame.render_widget(widget, modal_rect);
        }
        Modal::DeferReason { input } => {
            let block = theme.alert_block().title(" Defer Step ");
            let lines = vec![
                Line::from(Span::styled(
                    "Enter the reason to defer (Enter to submit, Esc to cancel):",
                    Style::default().fg(theme.alert()).bg(theme.panel_bg()),
                )),
                Line::from(Span::styled(
                    format!("> {}_", sanitize_single_line(input)),
                    Style::default()
                        .fg(theme.bright())
                        .bg(theme.panel_bg())
                        .add_modifier(Modifier::BOLD),
                )),
            ];
            let widget = Paragraph::new(lines)
                .block(block)
                .style(Style::default().fg(theme.alert()).bg(theme.panel_bg()))
                .wrap(Wrap { trim: false });
            let scroll = tail_scroll(&widget, modal_rect);
            let widget = widget.scroll((scroll, 0));
            frame.render_widget(widget, modal_rect);
        }
        Modal::Selector(selector) => {
            render_selector_modal(frame, selector, modal_rect, theme);
        }
        Modal::CatalogList(list) => {
            render_catalog_list_modal(frame, app, list, modal_rect);
        }
        Modal::CatalogForm(form) => {
            render_catalog_form_modal(frame, form, modal_rect, theme);
        }
        Modal::Gate1Approval {
            reject_input,
            rejecting,
            scroll,
        } => {
            render_gate1_modal(frame, app, reject_input, *rejecting, *scroll, modal_rect);
        }
        Modal::Gate2Triage {
            selected,
            decisions,
            scroll,
        } => {
            render_gate2_modal(frame, app, *selected, decisions, *scroll, modal_rect);
        }
        Modal::LifecycleStatus { scroll } => {
            render_lifecycle_status_modal(frame, app, *scroll, modal_rect);
        }
    }
}

fn settings_block(app: &App) -> Block<'static> {
    let title = if app.warnings.is_empty() {
        " Settings ".to_string()
    } else {
        format!(" Settings — {} warning(s) ", app.warnings.len())
    };
    app.theme.focused_block().title(title)
}

/// The Settings modal's scrollable body text (without its outer block or footer), without scroll.
fn settings_paragraph(app: &App) -> Paragraph<'static> {
    let theme = &app.theme;
    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let alert = Style::default().fg(theme.alert()).bg(theme.panel_bg());

    let role_list: String = if app.roles.is_empty() {
        "(none)".to_string()
    } else {
        app.roles
            .iter()
            .map(|r| format!("{} ({:?})", sanitize_single_line(&r.role_id), r.kind))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let mcp_list: String = if app.mcp_servers.is_empty() {
        "(none)".to_string()
    } else {
        app.mcp_servers
            .iter()
            .map(|s| sanitize_single_line(&s.server_id))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let gates = if app.config.gate_tools.is_empty() {
        "(none)".to_string()
    } else {
        app.config
            .gate_tools
            .iter()
            .map(|g| sanitize_single_line(g))
            .collect::<Vec<_>>()
            .join(", ")
    };

    let mut hook_parts = Vec::new();
    for (name, ev) in [
        ("step_start", HookEvent::StepStart),
        ("step_pass", HookEvent::StepPass),
        ("step_retry", HookEvent::StepRetry),
        ("step_defer", HookEvent::StepDefer),
        ("halt", HookEvent::Halt),
    ] {
        if let Some(h) = app.config.hooks.get(ev) {
            hook_parts.push(format!("{name}={}", sanitize_single_line(&h.tool)));
        }
    }
    let hooks_str = if hook_parts.is_empty() {
        "(none)".to_string()
    } else {
        hook_parts.join(", ")
    };

    let mut lines = vec![
        Line::from(Span::styled(format!("Roles: {role_list}"), primary)),
        Line::from(Span::styled("Warnings:", primary)),
    ];
    if app.warnings.is_empty() {
        lines.push(Line::from(Span::styled("  (none)", primary)));
    } else {
        for w in &app.warnings {
            lines.push(Line::from(Span::styled(
                format!("  {}", sanitize_single_line(w)),
                primary,
            )));
        }
    }

    lines.push(Line::from(Span::styled("Agents:", primary)));
    if app.agents.is_empty() {
        lines.push(Line::from(Span::styled("  (none)", primary)));
    } else {
        for agent in &app.agents {
            let tag = agent_backend_tag(&agent.backend);
            lines.push(Line::from(Span::styled(
                format!(
                    "  {} [{tag}] {}",
                    sanitize_single_line(&agent.agent_id),
                    sanitize_single_line(&agent.display_name),
                ),
                primary,
            )));
            match &agent.backend {
                AgentBackend::LocalModel {
                    inference_id,
                    model,
                    max_context_tokens,
                    ..
                } => {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "    inference {}, model {}, context {max_context_tokens}",
                            sanitize_single_line(inference_id),
                            sanitize_single_line(model),
                        ),
                        primary,
                    )));
                }
                AgentBackend::CloudApi {
                    endpoint_url,
                    model,
                    max_context_tokens,
                    ..
                } => {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "    endpoint {}, model {}, context {max_context_tokens}",
                            sanitize_single_line(endpoint_url),
                            sanitize_single_line(model),
                        ),
                        primary,
                    )));
                }
                AgentBackend::AgentCli {
                    image,
                    workspace_mount,
                    memory_limit_mb,
                    timeout_secs,
                    ..
                } => {
                    lines.push(Line::from(Span::styled(
                        format!(
                            "    image {}, mount {workspace_mount:?}, memory {memory_limit_mb} MB, timeout {timeout_secs}s",
                            sanitize_single_line(image),
                        ),
                        primary,
                    )));
                    lines.push(Line::from(Span::styled(
                        format!("    {AGENT_CLI_GUARDRAIL_NOTE}"),
                        alert,
                    )));
                }
            }
        }
    }

    let inference_list: String = if app.inference.is_empty() {
        "(none)".to_string()
    } else {
        app.inference
            .iter()
            .map(|inf| sanitize_single_line(&inf.inference_id))
            .collect::<Vec<_>>()
            .join(", ")
    };

    lines.push(Line::from(Span::styled(
        format!("MCP servers: {mcp_list}"),
        primary,
    )));
    lines.push(Line::from(Span::styled(
        format!("Inference: {inference_list}"),
        primary,
    )));
    lines.push(Line::from(Span::styled(
        format!("Gate tools: {gates}"),
        primary,
    )));
    lines.push(Line::from(Span::styled(
        format!("Hooks: {hooks_str}"),
        primary,
    )));
    let active_theme =
        sanitize_single_line(app.config.theme.as_deref().unwrap_or(BUILTIN_THEME_NAME));
    lines.push(Line::from(Span::styled(
        format!("Theme: {active_theme}"),
        primary,
    )));
    lines.push(Line::from(Span::styled(
        "r/a/m/i: edit catalog | t: theme | Esc/Enter/q: close",
        dim,
    )));

    Paragraph::new(lines)
        .style(primary)
        .wrap(Wrap { trim: false })
}

fn render_settings_modal(frame: &mut Frame, app: &App, modal_rect: Rect) {
    let block = settings_block(app);
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let dim = Style::default()
        .fg(app.theme.dim())
        .bg(app.theme.panel_bg());
    let body_h = inner.height.saturating_sub(1);
    if body_h > 0 {
        let body_rect = Rect::new(inner.x, inner.y, inner.width, body_h);
        let widget = settings_paragraph(app).scroll((app.settings_scroll, 0));
        frame.render_widget(widget, body_rect);
    }

    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            join_button_labels(SETTINGS_FOOTER_SPEC),
            dim,
        )))
        .style(dim),
        footer_rect,
    );
}

/// The Help modal's key list in its bordered, wrapped block, without scroll.
fn help_paragraph(theme: &Theme) -> Paragraph<'static> {
    let block = theme.focused_block().title(" Help ");
    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let lines = vec![
        Line::from(Span::styled("Tab / Shift+Tab : Cycle panel focus", primary)),
        Line::from(Span::styled(
            "1-5             : Focus top, steps, stages, stream, footer",
            primary,
        )),
        Line::from(Span::styled("Arrows          : Navigate / scroll", primary)),
        Line::from(Span::styled(
            "PgUp/PgDn/End   : Page / jump to bottom of stream",
            primary,
        )),
        Line::from(Span::styled("Enter / Space   : Activate / select", primary)),
        Line::from(Span::styled("r               : Run", primary)),
        Line::from(Span::styled("Ctrl+C          : Stop the run", primary)),
        Line::from(Span::styled(
            "a / x / d       : Approve / Reject / Defer the awaiting step",
            primary,
        )),
        Line::from(Span::styled("i               : Ingest plan", primary)),
        Line::from(Span::styled(
            "l               : Toggle mode (Loop / Run)",
            primary,
        )),
        Line::from(Span::styled(
            "c               : Cycles (Loop mode)",
            primary,
        )),
        Line::from(Span::styled("[ / ]           : Stages - / +", primary)),
        Line::from(Span::styled(
            "+ / -           : Adjust the focused count",
            primary,
        )),
        Line::from(Span::styled("Delete          : Unassign agent", primary)),
        Line::from(Span::styled("s               : Settings", primary)),
        Line::from(Span::styled(
            "g / t / p       : Gate 1 / Gate 2 triage / Lifecycle status",
            primary,
        )),
        Line::from(Span::styled("F5              : Refresh from disk", primary)),
        Line::from(Span::styled(
            "m               : Toggle mouse capture",
            primary,
        )),
        Line::from(Span::styled("?               : Open help", primary)),
        Line::from(Span::styled("q               : Quit", primary)),
        Line::from(Span::styled(
            "r/a/m/i (Settings): Edit roles, agents, MCP, inference",
            primary,
        )),
        Line::from(Span::styled("Up / Down       : Scroll this help", dim)),
        Line::from(Span::styled("Esc             : Close modal", dim)),
    ];
    Paragraph::new(lines)
        .block(block)
        .style(primary)
        .wrap(Wrap { trim: false })
}

fn render_help_modal(frame: &mut Frame, app: &App, modal_rect: Rect) {
    let widget = help_paragraph(&app.theme).scroll((app.help_scroll, 0));
    frame.render_widget(widget, modal_rect);
}

fn render_selector_modal(frame: &mut Frame, selector: &Selector, modal_rect: Rect, theme: &Theme) {
    let title = match selector.kind {
        SelectorKind::Role => format!(" Select Role (Stage {}) ", selector.stage + 1),
        SelectorKind::Agent => format!(
            " Select Agent (Stage {}, Slot {}) ",
            selector.stage + 1,
            selector.slot + 1
        ),
        SelectorKind::Theme => " Select Theme ".to_string(),
    };
    let block = theme.focused_block().title(title);
    let inner_h = usize::from(modal_rect.height.saturating_sub(2)).max(1);
    let scroll_start = if selector.index >= inner_h {
        selector.index + 1 - inner_h
    } else {
        0
    };

    let mut lines = Vec::new();
    if selector.options.is_empty() {
        lines.push(Line::from(Span::styled(
            "(none)",
            Style::default().fg(theme.dim()).bg(theme.panel_bg()),
        )));
    } else {
        for (idx, opt) in selector
            .options
            .iter()
            .enumerate()
            .skip(scroll_start)
            .take(inner_h)
        {
            let clean_opt = sanitize_single_line(opt);
            if idx == selector.index {
                lines.push(Line::from(Span::styled(
                    format!("> {clean_opt}"),
                    Style::default()
                        .fg(theme.bright())
                        .bg(theme.panel_bg())
                        .add_modifier(Modifier::BOLD),
                )));
            } else {
                lines.push(Line::from(Span::styled(
                    format!("  {clean_opt}"),
                    Style::default().fg(theme.primary()).bg(theme.panel_bg()),
                )));
            }
        }
    }

    let widget = Paragraph::new(lines)
        .block(block)
        .style(Style::default().fg(theme.primary()).bg(theme.panel_bg()));
    frame.render_widget(widget, modal_rect);
}

fn catalog_source_tag(app: &App, kind: CatalogKind, id: &str) -> &'static str {
    match app.catalog_sources.get(&(kind, id.to_string())) {
        Some(CatalogSource::Global) => "[global]",
        Some(CatalogSource::ProjectOverridesGlobal) => "[override]",
        Some(CatalogSource::Project) | None => "[project]",
    }
}

fn catalog_list_scroll(list: &CatalogListState, len: usize, visible_h: usize) -> (usize, usize) {
    if len == 0 {
        return (0, 0);
    }
    let selected = list.selected.min(len - 1);
    let mut scroll = list.scroll.min(len.saturating_sub(visible_h));
    if selected < scroll {
        scroll = selected;
    } else if selected >= scroll + visible_h {
        scroll = selected + 1 - visible_h;
    }
    (selected, scroll)
}

pub(crate) fn catalog_list_geometry(
    app: &App,
    list: &CatalogListState,
    area: Rect,
) -> CatalogListGeometry {
    let modal_rect = catalog_modal_rect(area);
    let inner = inner_rect(modal_rect);
    if inner.width == 0 || inner.height == 0 {
        return CatalogListGeometry {
            modal_rect,
            tabs: Vec::new(),
            items: Vec::new(),
            buttons: Vec::new(),
        };
    }

    let top_rect = Rect::new(inner.x, inner.y, inner.width, 1);
    let tabs = layout_button_row(top_rect, CATALOG_TABS_SPEC);

    let buttons = if inner.height >= 2 {
        let bottom_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
        layout_button_row(bottom_rect, CATALOG_LIST_BUTTONS_SPEC)
    } else {
        Vec::new()
    };

    let mut items = Vec::new();
    if inner.height >= 3 {
        let middle_rect = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 2);
        let len = match list.tab {
            CatalogTab::Roles => app.roles.len(),
            CatalogTab::Agents => app.agents.len(),
            CatalogTab::McpServers => app.mcp_servers.len(),
            CatalogTab::Inference => app.inference.len(),
        };
        if len > 0 {
            let visible_h = usize::from(middle_rect.height).max(1);
            let (_, scroll) = catalog_list_scroll(list, len, visible_h);
            for row_offset in 0..visible_h {
                let item_idx = scroll + row_offset;
                if item_idx >= len {
                    break;
                }
                let row_y = middle_rect
                    .y
                    .saturating_add(u16::try_from(row_offset).unwrap_or(0));
                items.push((
                    item_idx,
                    Rect::new(middle_rect.x, row_y, middle_rect.width, 1),
                ));
            }
        }
    }

    CatalogListGeometry {
        modal_rect,
        tabs,
        items,
        buttons,
    }
}

fn render_catalog_list_modal(
    frame: &mut Frame,
    app: &App,
    list: &CatalogListState,
    modal_rect: Rect,
) {
    let theme = &app.theme;
    let block = theme.focused_block().title(" Catalog ");
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let highlight = theme.highlight().bg(theme.panel_bg());

    // Top inner row: tabs [Roles] [Agents] [MCP] [Inference]
    let mut tab_spans = Vec::with_capacity(CATALOG_TABS_SPEC.len() * 2);
    for (idx, &(tab, label)) in CATALOG_TABS_SPEC.iter().enumerate() {
        if idx > 0 {
            tab_spans.push(Span::styled(" ", primary));
        }
        let style = if tab == list.tab { highlight } else { dim };
        tab_spans.push(Span::styled(label, style));
    }
    let top_rect = Rect::new(inner.x, inner.y, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(tab_spans)).style(primary),
        top_rect,
    );

    if inner.height < 2 {
        return;
    }

    // Bottom inner row: [+ Add] [Edit] [Remove] [Back]
    let bottom_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            join_button_labels(CATALOG_LIST_BUTTONS_SPEC),
            dim,
        )))
        .style(dim),
        bottom_rect,
    );

    if inner.height < 3 {
        return;
    }

    // Middle rows: sanitized item entries
    let middle_rect = Rect::new(inner.x, inner.y + 1, inner.width, inner.height - 2);
    let entries: Vec<String> = match list.tab {
        CatalogTab::Roles => app
            .roles
            .iter()
            .map(|r| {
                let src = catalog_source_tag(app, CatalogKind::Role, &r.role_id);
                format!(
                    "{} ({:?}) - {} {src}",
                    sanitize_single_line(&r.role_id),
                    r.kind,
                    sanitize_single_line(&r.display_name),
                )
            })
            .collect(),
        CatalogTab::Agents => app
            .agents
            .iter()
            .map(|a| {
                let src = catalog_source_tag(app, CatalogKind::Agent, &a.agent_id);
                let tag = agent_backend_tag(&a.backend);
                format!(
                    "{} [{tag}] {} {src}",
                    sanitize_single_line(&a.agent_id),
                    sanitize_single_line(&a.display_name),
                )
            })
            .collect(),
        CatalogTab::McpServers => app
            .mcp_servers
            .iter()
            .map(|m| {
                let src = catalog_source_tag(app, CatalogKind::McpServer, &m.server_id);
                format!("{} {src}", sanitize_single_line(&m.server_id))
            })
            .collect(),
        CatalogTab::Inference => app
            .inference
            .iter()
            .map(|inf| {
                let src = catalog_source_tag(app, CatalogKind::Inference, &inf.inference_id);
                format!(
                    "{} ({:?}) {} {src}",
                    sanitize_single_line(&inf.inference_id),
                    inf.mode,
                    sanitize_single_line(&inf.endpoint_url),
                )
            })
            .collect(),
    };

    let mut lines = Vec::new();
    if entries.is_empty() {
        lines.push(Line::from(Span::styled("(none)", dim)));
    } else {
        let visible_h = usize::from(middle_rect.height).max(1);
        let (selected, scroll) = catalog_list_scroll(list, entries.len(), visible_h);
        for (idx, entry) in entries.iter().enumerate().skip(scroll).take(visible_h) {
            if idx == selected {
                lines.push(Line::from(Span::styled(format!("> {entry}"), highlight)));
            } else {
                lines.push(Line::from(Span::styled(format!("  {entry}"), primary)));
            }
        }
    }

    frame.render_widget(Paragraph::new(lines).style(primary), middle_rect);
}

struct CatalogFormLayout {
    fields_rect: Option<Rect>,
    error_banner: Option<(Rect, Line<'static>)>,
    bottom_rect: Option<Rect>,
}

fn catalog_form_layout(form: &CatalogFormState, inner: Rect, theme: &Theme) -> CatalogFormLayout {
    if inner.width == 0 || inner.height == 0 {
        return CatalogFormLayout {
            fields_rect: None,
            error_banner: None,
            bottom_rect: None,
        };
    }

    let bottom_rect = if inner.height >= 2 {
        Some(Rect::new(
            inner.x,
            inner.y + inner.height - 1,
            inner.width,
            1,
        ))
    } else {
        None
    };

    let avail = inner.height.saturating_sub(1);
    let (error_h, error_line) = if let Some(err) = &form.error
        && avail >= 2
    {
        let alert = Style::default().fg(theme.alert()).bg(theme.panel_bg());
        let line = Line::from(Span::styled(
            format!("Error: {}", sanitize_single_line(err)),
            alert,
        ));
        let raw_err_rows = Paragraph::new(vec![line.clone()])
            .wrap(Wrap { trim: false })
            .line_count(inner.width);
        let raw_err_rows = u16::try_from(raw_err_rows).unwrap_or(u16::MAX).max(1);
        let max_err_h = (avail / 2).max(1).min(avail.saturating_sub(1));
        (raw_err_rows.min(max_err_h), Some(line))
    } else {
        (0, None)
    };

    let fields_h = avail.saturating_sub(error_h);
    let fields_rect = if fields_h > 0 {
        Some(Rect::new(inner.x, inner.y, inner.width, fields_h))
    } else {
        None
    };
    let error_banner = error_line.map(|line| {
        (
            Rect::new(inner.x, inner.y + fields_h, inner.width, error_h),
            line,
        )
    });

    CatalogFormLayout {
        fields_rect,
        error_banner,
        bottom_rect,
    }
}

fn catalog_form_lines_and_scroll(
    form: &CatalogFormState,
    fields_rect: Rect,
    theme: &Theme,
) -> (Vec<Line<'static>>, usize, u16) {
    let is_edit = form.editing_id.is_some();
    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let highlight = theme.highlight().bg(theme.panel_bg());
    let alert = Style::default().fg(theme.alert()).bg(theme.panel_bg());

    // Collect (label, display_value, is_enum_or_bool) for each visible field.
    let field_entries: Vec<(&str, String, bool)> = match &form.kind {
        CatalogFormKind::Role {
            role_id,
            display_name,
            kind,
            allowed_mcp_tools,
            skills,
            rules_markdown,
        } => vec![
            ("Role ID", sanitize_single_line(role_id), false),
            ("Display name", sanitize_single_line(display_name), false),
            ("Kind", format!("{kind:?}"), true),
            (
                "Allowed MCP tools",
                sanitize_single_line(allowed_mcp_tools),
                false,
            ),
            ("Skills", sanitize_single_line(skills), false),
            ("Rules", sanitize_single_line(rules_markdown), false),
        ],
        CatalogFormKind::Agent {
            agent_id,
            display_name,
            backend_kind,
            inference_id,
            endpoint_url,
            model,
            temperature,
            max_context_tokens,
            image,
            command,
            workspace_mount,
            memory_limit_mb,
            timeout_secs,
            secret_env,
            keychain_service,
            keychain_account,
        } => {
            let mut entries = vec![
                ("Agent ID", sanitize_single_line(agent_id), false),
                ("Display name", sanitize_single_line(display_name), false),
                ("Backend", format!("{backend_kind:?}"), true),
            ];
            match backend_kind {
                AgentBackendKind::LocalModel => {
                    entries.push(("Inference ID", sanitize_single_line(inference_id), false));
                    entries.push(("Model", sanitize_single_line(model), false));
                    entries.push(("Temperature", sanitize_single_line(temperature), false));
                    entries.push((
                        "Max context tokens",
                        sanitize_single_line(max_context_tokens),
                        false,
                    ));
                }
                AgentBackendKind::AgentCli => {
                    entries.push(("Image", sanitize_single_line(image), false));
                    entries.push(("Command", sanitize_single_line(command), false));
                    entries.push(("Workspace mount", format!("{workspace_mount:?}"), true));
                    entries.push((
                        "Memory limit (MB)",
                        sanitize_single_line(memory_limit_mb),
                        false,
                    ));
                    entries.push(("Timeout (s)", sanitize_single_line(timeout_secs), false));
                    entries.push((
                        "Secret env (optional)",
                        sanitize_single_line(secret_env),
                        false,
                    ));
                    entries.push((
                        "Keychain service (optional)",
                        sanitize_single_line(keychain_service),
                        false,
                    ));
                    entries.push((
                        "Keychain account (optional)",
                        sanitize_single_line(keychain_account),
                        false,
                    ));
                }
                AgentBackendKind::CloudApi => {
                    entries.push(("Endpoint URL", sanitize_single_line(endpoint_url), false));
                    entries.push(("Model", sanitize_single_line(model), false));
                    entries.push(("Temperature", sanitize_single_line(temperature), false));
                    entries.push((
                        "Max context tokens",
                        sanitize_single_line(max_context_tokens),
                        false,
                    ));
                    entries.push((
                        "Keychain service",
                        sanitize_single_line(keychain_service),
                        false,
                    ));
                    entries.push((
                        "Keychain account",
                        sanitize_single_line(keychain_account),
                        false,
                    ));
                }
            }
            entries
        }
        CatalogFormKind::McpServer {
            server_id,
            transport_kind,
            command,
            args,
            endpoint_url,
            keychain_service,
            keychain_account,
            write_tools,
        } => {
            let mut entries = vec![
                ("Server ID", sanitize_single_line(server_id), false),
                ("Transport", format!("{transport_kind:?}"), true),
            ];
            match transport_kind {
                McpTransportKind::Stdio => {
                    entries.push(("Command", sanitize_single_line(command), false));
                    entries.push(("Args", sanitize_single_line(args), false));
                }
                McpTransportKind::StreamableHttp => {
                    entries.push(("Endpoint URL", sanitize_single_line(endpoint_url), false));
                    entries.push((
                        "Keychain service (optional)",
                        sanitize_single_line(keychain_service),
                        false,
                    ));
                    entries.push((
                        "Keychain account (optional)",
                        sanitize_single_line(keychain_account),
                        false,
                    ));
                }
            }
            entries.push(("Write tools", sanitize_single_line(write_tools), false));
            entries
        }
        CatalogFormKind::Inference {
            inference_id,
            endpoint_url,
            mode,
            lifecycle_kind,
            container_name,
            compose_file,
            compose_service,
            unload_after_stage,
            startup_timeout_secs,
        } => {
            let mut entries = vec![
                ("Inference ID", sanitize_single_line(inference_id), false),
                ("Endpoint URL", sanitize_single_line(endpoint_url), false),
                ("Mode", format!("{mode:?}"), true),
                ("Lifecycle", format!("{lifecycle_kind:?}"), true),
            ];
            match lifecycle_kind {
                InferenceLifecycleKind::External => {}
                InferenceLifecycleKind::Container => {
                    entries.push((
                        "Container name",
                        sanitize_single_line(container_name),
                        false,
                    ));
                }
                InferenceLifecycleKind::Compose => {
                    entries.push(("Compose file", sanitize_single_line(compose_file), false));
                    entries.push((
                        "Compose service",
                        sanitize_single_line(compose_service),
                        false,
                    ));
                }
            }
            entries.push((
                "Unload after stage",
                if *unload_after_stage { "true" } else { "false" }.to_string(),
                true,
            ));
            entries.push((
                "Startup timeout (s)",
                sanitize_single_line(startup_timeout_secs),
                false,
            ));
            entries
        }
    };

    let field_count = field_entries.len();
    let show_guardrail = matches!(
        form.kind,
        CatalogFormKind::Agent {
            backend_kind: AgentBackendKind::AgentCli,
            ..
        }
    );
    let mut lines = Vec::with_capacity(field_count + usize::from(show_guardrail));
    for (idx, (label, value, is_choice)) in field_entries.iter().enumerate() {
        let is_locked = idx == 0 && is_edit;
        let is_focused = idx == form.focused_field;
        let prefix = if is_focused { "> " } else { "  " };
        let text = if is_locked {
            format!("{prefix}{label}: {value} (read-only)")
        } else if *is_choice {
            format!("{prefix}{label}: <{value}>")
        } else if is_focused {
            format!("{prefix}{label}: {value}_")
        } else {
            format!("{prefix}{label}: {value}")
        };
        let style = if is_focused {
            highlight
        } else if is_locked {
            dim
        } else {
            primary
        };
        lines.push(Line::from(Span::styled(text, style)));
    }

    if show_guardrail {
        lines.push(Line::from(Span::styled(AGENT_CLI_GUARDRAIL_NOTE, alert)));
    }

    let fields_height = usize::from(fields_rect.height);
    let target_rows = if field_count == 0 {
        0
    } else {
        let last = form.focused_field.min(field_count.saturating_sub(1));
        Paragraph::new(lines[..=last].to_vec())
            .wrap(Wrap { trim: false })
            .line_count(fields_rect.width)
    };
    let scroll = u16::try_from(target_rows.saturating_sub(fields_height)).unwrap_or(u16::MAX);

    (lines, field_count, scroll)
}

pub(crate) fn catalog_form_geometry(
    form: &CatalogFormState,
    area: Rect,
    theme: &Theme,
) -> CatalogFormGeometry {
    let modal_rect = catalog_modal_rect(area);
    let inner = inner_rect(modal_rect);
    if inner.width == 0 || inner.height == 0 {
        return CatalogFormGeometry {
            modal_rect,
            fields: Vec::new(),
            buttons: Vec::new(),
        };
    }

    let layout = catalog_form_layout(form, inner, theme);
    let buttons = layout
        .bottom_rect
        .map(|bottom_rect| layout_button_row(bottom_rect, CATALOG_FORM_BUTTONS_SPEC))
        .unwrap_or_default();

    let mut fields = Vec::new();
    if let Some(fields_rect) = layout.fields_rect {
        let (lines, field_count, scroll) = catalog_form_lines_and_scroll(form, fields_rect, theme);
        let scroll_usize = usize::from(scroll);
        let fields_height = usize::from(fields_rect.height);
        let is_edit = form.editing_id.is_some();

        let mut row_cursor = 0usize;
        for (idx, line) in lines.iter().take(field_count).enumerate() {
            let line_rows = Paragraph::new(vec![line.clone()])
                .wrap(Wrap { trim: false })
                .line_count(fields_rect.width);
            let field_start = row_cursor;
            let field_end = row_cursor.saturating_add(line_rows);
            row_cursor = field_end;

            if idx == 0 && is_edit {
                continue;
            }
            let vis_start = field_start.max(scroll_usize);
            let vis_end = field_end.min(scroll_usize.saturating_add(fields_height));
            if vis_start < vis_end {
                let rel_y = u16::try_from(vis_start - scroll_usize).unwrap_or(0);
                let vis_h = u16::try_from(vis_end - vis_start).unwrap_or(0);
                fields.push((
                    idx,
                    Rect::new(
                        fields_rect.x,
                        fields_rect.y.saturating_add(rel_y),
                        fields_rect.width,
                        vis_h,
                    ),
                ));
            }
        }
    }

    CatalogFormGeometry {
        modal_rect,
        fields,
        buttons,
    }
}

fn render_catalog_form_modal(
    frame: &mut Frame,
    form: &CatalogFormState,
    modal_rect: Rect,
    theme: &Theme,
) {
    let is_edit = form.editing_id.is_some();
    let title = match (&form.kind, is_edit) {
        (CatalogFormKind::Role { .. }, false) => " Add Role ",
        (CatalogFormKind::Role { .. }, true) => " Edit Role ",
        (CatalogFormKind::Agent { .. }, false) => " Add Agent ",
        (CatalogFormKind::Agent { .. }, true) => " Edit Agent ",
        (CatalogFormKind::McpServer { .. }, false) => " Add MCP Server ",
        (CatalogFormKind::McpServer { .. }, true) => " Edit MCP Server ",
        (CatalogFormKind::Inference { .. }, false) => " Add Inference ",
        (CatalogFormKind::Inference { .. }, true) => " Edit Inference ",
    };
    let block = theme.focused_block().title(title);
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let alert = Style::default().fg(theme.alert()).bg(theme.panel_bg());

    let layout = catalog_form_layout(form, inner, theme);
    if let Some(bottom_rect) = layout.bottom_rect {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                join_button_labels(CATALOG_FORM_BUTTONS_SPEC),
                dim,
            )))
            .style(dim),
            bottom_rect,
        );
    }

    if let Some(fields_rect) = layout.fields_rect {
        let (lines, _, scroll) = catalog_form_lines_and_scroll(form, fields_rect, theme);
        let widget = Paragraph::new(lines)
            .style(primary)
            .wrap(Wrap { trim: false })
            .scroll((scroll, 0));
        frame.render_widget(widget, fields_rect);
    }

    if let Some((error_rect, error_line)) = layout.error_banner {
        let error_widget = Paragraph::new(error_line)
            .wrap(Wrap { trim: false })
            .style(alert);
        frame.render_widget(error_widget, error_rect);
    }
}

fn disposition_badge(disposition: FindingDisposition) -> &'static str {
    match disposition {
        FindingDisposition::NextPhase => "[next-phase]",
        FindingDisposition::Backlog => "[backlog]",
        FindingDisposition::Drop => "[drop]",
    }
}

fn disposition_style(theme: &Theme, disposition: FindingDisposition) -> Style {
    match disposition {
        FindingDisposition::NextPhase => Style::default()
            .fg(theme.alert())
            .bg(theme.panel_bg())
            .add_modifier(Modifier::BOLD),
        FindingDisposition::Backlog => Style::default()
            .fg(theme.bright())
            .bg(theme.panel_bg())
            .add_modifier(Modifier::BOLD),
        FindingDisposition::Drop => Style::default().fg(theme.dim()).bg(theme.panel_bg()),
    }
}

pub(crate) fn gate1_geometry(area: Rect) -> Gate1Geometry {
    let modal_rect = catalog_modal_rect(area);
    let inner = inner_rect(modal_rect);
    let buttons = if inner.width > 0 && inner.height > 0 {
        let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
        layout_button_row(footer_rect, GATE1_BUTTONS_SPEC)
    } else {
        Vec::new()
    };
    Gate1Geometry {
        modal_rect,
        buttons,
    }
}

fn gate1_body_height(inner: Rect, rejecting: bool) -> u16 {
    if rejecting && inner.height >= 4 {
        inner.height.saturating_sub(3)
    } else {
        inner.height.saturating_sub(1)
    }
}

fn gate1_paragraph(app: &App) -> Paragraph<'static> {
    let theme = &app.theme;
    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let bright = Style::default()
        .fg(theme.bright())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let alert = Style::default()
        .fg(theme.alert())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);

    let phase_label = if app.lifecycle.phase_id.trim().is_empty() {
        "(none)".to_string()
    } else {
        sanitize_single_line(&app.lifecycle.phase_id)
    };
    let approved_label = if app.lifecycle.gate1_approved {
        "yes"
    } else {
        "no"
    };

    let mut lines = vec![
        Line::from(vec![
            Span::styled("Phase: ", dim),
            Span::styled(phase_label, bright),
            Span::styled("  Stage: ", dim),
            Span::styled(format!("{:?}", app.lifecycle.stage), primary),
        ]),
        Line::from(vec![
            Span::styled("Gate 1 Approved: ", dim),
            Span::styled(
                approved_label,
                if app.lifecycle.gate1_approved {
                    bright
                } else {
                    alert
                },
            ),
        ]),
    ];

    if let Some(reason) = &app.lifecycle.gate1_rejection {
        let clean = sanitize_multiline(reason);
        lines.push(Line::from(Span::styled("Last Rejection:", alert)));
        for line in clean.lines() {
            lines.push(Line::from(Span::styled(format!("  {line}"), alert)));
        }
    }

    lines.push(Line::from(Span::styled("Drops:", bright)));
    if app.lifecycle.drops.is_empty() {
        lines.push(Line::from(Span::styled("  (none)", dim)));
    } else {
        for step_drops in &app.lifecycle.drops {
            lines.push(Line::from(Span::styled(
                format!("  STEP {}:", sanitize_single_line(&step_drops.step_id)),
                primary,
            )));
            if step_drops.drops.is_empty() {
                lines.push(Line::from(Span::styled("    - none", dim)));
            } else {
                for drop_item in &step_drops.drops {
                    let clean = sanitize_multiline(drop_item);
                    for (idx, part) in clean.lines().enumerate() {
                        let prefix = if idx == 0 { "    - " } else { "      " };
                        lines.push(Line::from(Span::styled(format!("{prefix}{part}"), primary)));
                    }
                }
            }
        }
    }

    lines.push(Line::from(Span::styled(
        "a/Enter: approve | x: reject | l: lint | Up/Down: scroll | Esc: close",
        dim,
    )));

    Paragraph::new(lines)
        .style(primary)
        .wrap(Wrap { trim: false })
}

fn render_gate1_modal(
    frame: &mut Frame,
    app: &App,
    reject_input: &str,
    rejecting: bool,
    scroll: u16,
    modal_rect: Rect,
) {
    let theme = &app.theme;
    let block = theme.focused_block().title(" Gate 1 Plan Approval ");
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let bright = Style::default()
        .fg(theme.bright())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let alert = Style::default()
        .fg(theme.alert())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);

    let body_h = gate1_body_height(inner, rejecting);
    if body_h > 0 {
        let body_rect = Rect::new(inner.x, inner.y, inner.width, body_h);
        let widget = gate1_paragraph(app).scroll((scroll, 0));
        frame.render_widget(widget, body_rect);
    }

    if rejecting && inner.height >= 4 {
        let reject_rect = Rect::new(inner.x, inner.y + inner.height - 3, inner.width, 2);
        let width = usize::from(inner.width);
        let prompt_text =
            truncate_to_display_width("Reject reason (Enter to submit, Esc to close):", width)
                .to_string();
        let clean_input = sanitize_single_line(reject_input);
        let input_text = if width >= 3 {
            let tail = tail_to_display_width(&clean_input, width - 3);
            format!("> {tail}_")
        } else {
            tail_to_display_width(&format!("> {clean_input}_"), width).to_string()
        };
        let reject_lines = vec![
            Line::from(Span::styled(prompt_text, alert)),
            Line::from(Span::styled(input_text, bright)),
        ];
        frame.render_widget(Paragraph::new(reject_lines).style(primary), reject_rect);
    }

    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            join_button_labels(GATE1_BUTTONS_SPEC),
            dim,
        )))
        .style(dim),
        footer_rect,
    );
}

pub(crate) fn gate2_list_height(inner: Rect) -> usize {
    if inner.width == 0 || inner.height < 3 {
        return 0;
    }
    if inner.height >= 6 {
        usize::from(inner.height - 5)
    } else {
        usize::from(inner.height - 2)
    }
}

fn gate2_scroll_window(
    selected: usize,
    len: usize,
    scroll: u16,
    visible_h: usize,
) -> (usize, usize) {
    if len == 0 || visible_h == 0 {
        return (0, 0);
    }
    let selected = selected.min(len - 1);
    let mut scroll = usize::from(scroll).min(len.saturating_sub(visible_h));
    if selected < scroll {
        scroll = selected;
    } else if selected >= scroll + visible_h {
        scroll = selected + 1 - visible_h;
    }
    (selected, scroll)
}

pub(crate) fn gate2_geometry(
    selected: usize,
    decisions: &[FindingDecision],
    scroll: u16,
    area: Rect,
) -> Gate2Geometry {
    let modal_rect = catalog_modal_rect(area);
    let inner = inner_rect(modal_rect);
    if inner.width == 0 || inner.height == 0 {
        return Gate2Geometry {
            modal_rect,
            cards: Vec::new(),
            buttons: Vec::new(),
        };
    }

    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    let buttons = layout_button_row(footer_rect, GATE2_BUTTONS_SPEC);

    let mut cards = Vec::new();
    let list_h = gate2_list_height(inner);
    if list_h > 0 && !decisions.is_empty() {
        let (_, scroll_start) = gate2_scroll_window(selected, decisions.len(), scroll, list_h);
        let list_y = inner.y + 1;
        for row_offset in 0..list_h {
            let idx = scroll_start + row_offset;
            if idx >= decisions.len() {
                break;
            }
            let row_y = list_y.saturating_add(u16::try_from(row_offset).unwrap_or(0));
            cards.push((idx, Rect::new(inner.x, row_y, inner.width, 1)));
        }
    }

    Gate2Geometry {
        modal_rect,
        cards,
        buttons,
    }
}

fn render_gate2_modal(
    frame: &mut Frame,
    app: &App,
    selected: usize,
    decisions: &[FindingDecision],
    scroll: u16,
    modal_rect: Rect,
) {
    let theme = &app.theme;
    let block = theme.focused_block().title(" Gate 2 Finding Triage ");
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let bright = Style::default()
        .fg(theme.bright())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let highlight = theme.highlight().bg(theme.panel_bg());

    if inner.height >= 2 {
        let phase_label = if app.lifecycle.phase_id.trim().is_empty() {
            "(none)".to_string()
        } else {
            sanitize_single_line(&app.lifecycle.phase_id)
        };
        let header_text = format!(
            "Phase: {phase_label} | Cards: {} | Space/Right: cycle | Enter: apply",
            decisions.len()
        );
        let header_rect = Rect::new(inner.x, inner.y, inner.width, 1);
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                truncate_to_display_width(&header_text, usize::from(inner.width)).to_string(),
                dim,
            )))
            .style(dim),
            header_rect,
        );
    }

    let list_h = gate2_list_height(inner);
    if list_h > 0 {
        let list_rect = Rect::new(
            inner.x,
            inner.y + 1,
            inner.width,
            u16::try_from(list_h).unwrap_or(0),
        );
        let (sel_idx, scroll_start) =
            gate2_scroll_window(selected, decisions.len(), scroll, list_h);

        let mut list_lines = Vec::new();
        if decisions.is_empty() {
            list_lines.push(Line::from(Span::styled("  (no triage findings)", dim)));
        } else {
            for row_offset in 0..list_h {
                let idx = scroll_start + row_offset;
                let Some(decision) = decisions.get(idx) else {
                    break;
                };
                let finding = app
                    .lifecycle
                    .triage_findings
                    .iter()
                    .find(|f| f.card_id == decision.card_id);
                let title = finding
                    .map(|f| sanitize_single_line(&f.title))
                    .unwrap_or_else(|| sanitize_single_line(&decision.card_id));
                let card_id = sanitize_single_line(&decision.card_id);
                let badge = disposition_badge(decision.disposition);
                let is_sel = idx == sel_idx;
                let prefix = if is_sel { "> " } else { "  " };
                let row_style = if is_sel { highlight } else { primary };
                let badge_style = disposition_style(theme, decision.disposition);

                let prefix_width = display_width(prefix) + display_width(badge) + 1;
                let rest_max = usize::from(inner.width).saturating_sub(prefix_width);
                let rest = format!("{card_id}: {title}");
                let rest_fit = truncate_to_display_width(&rest, rest_max).to_string();

                list_lines.push(Line::from(vec![
                    Span::styled(prefix, row_style),
                    Span::styled(badge, badge_style),
                    Span::styled(" ", row_style),
                    Span::styled(rest_fit, row_style),
                ]));
            }
        }
        frame.render_widget(Paragraph::new(list_lines).style(primary), list_rect);

        if inner.height >= 6 {
            let detail_y = inner.y + 1 + u16::try_from(list_h).unwrap_or(0);
            let detail_rect = Rect::new(inner.x, detail_y, inner.width, 3);
            let max_w = usize::from(inner.width);
            let detail_lines = if let Some(decision) = decisions.get(sel_idx) {
                let finding = app
                    .lifecycle
                    .triage_findings
                    .iter()
                    .find(|f| f.card_id == decision.card_id);
                let card_id = sanitize_single_line(&decision.card_id);
                let badge = disposition_badge(decision.disposition);
                let class = finding
                    .map(|f| sanitize_single_line(&f.class))
                    .unwrap_or_else(|| "-".to_string());
                let location = finding
                    .map(|f| sanitize_single_line(&f.location))
                    .unwrap_or_else(|| "-".to_string());
                let title = finding
                    .map(|f| sanitize_single_line(&f.title))
                    .unwrap_or_else(|| card_id.clone());
                let selected_line = fit_styled_spans(
                    vec![
                        ("Selected: ".to_string(), dim),
                        (card_id, bright),
                        (" ".to_string(), primary),
                        (
                            badge.to_string(),
                            disposition_style(theme, decision.disposition),
                        ),
                        (format!(" ({class})"), dim),
                    ],
                    max_w,
                );
                let location_line = Line::from(Span::styled(
                    truncate_to_display_width(&format!("Location: {location}"), max_w).to_string(),
                    dim,
                ));
                let title_line = Line::from(Span::styled(
                    truncate_to_display_width(&format!("Title: {title}"), max_w).to_string(),
                    primary,
                ));
                vec![selected_line, location_line, title_line]
            } else {
                vec![Line::from(Span::styled(
                    truncate_to_display_width(
                        "Press Enter to apply empty triage or Esc to close.",
                        max_w,
                    )
                    .to_string(),
                    dim,
                ))]
            };
            frame.render_widget(Paragraph::new(detail_lines).style(primary), detail_rect);
        }
    }

    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            join_button_labels(GATE2_BUTTONS_SPEC),
            dim,
        )))
        .style(dim),
        footer_rect,
    );
}

pub(crate) fn lifecycle_status_geometry(area: Rect) -> LifecycleStatusGeometry {
    let modal_rect = catalog_modal_rect(area);
    let inner = inner_rect(modal_rect);
    let buttons = if inner.width > 0 && inner.height > 0 {
        let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
        layout_button_row(footer_rect, LIFECYCLE_STATUS_BUTTONS_SPEC)
    } else {
        Vec::new()
    };
    LifecycleStatusGeometry {
        modal_rect,
        buttons,
    }
}

fn lifecycle_status_paragraph(app: &App) -> Paragraph<'static> {
    let theme = &app.theme;
    let primary = Style::default().fg(theme.primary()).bg(theme.panel_bg());
    let bright = Style::default()
        .fg(theme.bright())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);
    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let alert = Style::default()
        .fg(theme.alert())
        .bg(theme.panel_bg())
        .add_modifier(Modifier::BOLD);

    let phase_label = if app.lifecycle.phase_id.trim().is_empty() {
        "(none)".to_string()
    } else {
        sanitize_single_line(&app.lifecycle.phase_id)
    };
    let updated_label = if app.lifecycle.updated_at.trim().is_empty() {
        "(never)".to_string()
    } else {
        sanitize_single_line(&app.lifecycle.updated_at)
    };

    let mut lines = vec![
        Line::from(vec![
            Span::styled("Phase: ", dim),
            Span::styled(phase_label, bright),
            Span::styled("  Stage: ", dim),
            Span::styled(format!("{:?}", app.lifecycle.stage), primary),
        ]),
        Line::from(vec![
            Span::styled("Gate 1 Approved: ", dim),
            Span::styled(
                if app.lifecycle.gate1_approved {
                    "yes"
                } else {
                    "no"
                },
                primary,
            ),
            Span::styled("  Triage Cards: ", dim),
            Span::styled(app.lifecycle.triage_findings.len().to_string(), primary),
        ]),
        Line::from(vec![
            Span::styled("Updated: ", dim),
            Span::styled(updated_label, dim),
        ]),
        Line::from(Span::styled("Blind Seal:", bright)),
    ];

    if let Some(seal) = &app.lifecycle.blind_seal {
        let (badge, badge_style) = if seal.verified {
            ("[VERIFIED]", bright)
        } else {
            ("[UNVERIFIED]", alert)
        };
        let tracker_digest = if seal.tracker_sha256.trim().is_empty() {
            "(none)".to_string()
        } else {
            sanitize_single_line(&seal.tracker_sha256)
        };
        lines.push(Line::from(vec![
            Span::styled("  Status: ", dim),
            Span::styled(badge, badge_style),
        ]));
        lines.push(Line::from(Span::styled(
            format!(
                "  Review File: {}",
                sanitize_single_line(&seal.review_path.display().to_string())
            ),
            primary,
        )));
        lines.push(Line::from(Span::styled(
            format!(
                "  Seal SHA-256: {}",
                sanitize_single_line(&seal.seal_sha256)
            ),
            primary,
        )));
        lines.push(Line::from(Span::styled(
            format!("  Tracker Digest: {tracker_digest}"),
            primary,
        )));
    } else {
        lines.push(Line::from(vec![
            Span::styled("  Status: ", dim),
            Span::styled("[NONE]", dim),
        ]));
        lines.push(Line::from(Span::styled("  Tracker Digest: (none)", dim)));
    }

    lines.push(Line::from(Span::styled("Last Issue Reason:", bright)));
    if let Some(reason) = &app.lifecycle.last_issue_reason {
        let clean = sanitize_multiline(reason);
        for line in clean.lines() {
            lines.push(Line::from(Span::styled(format!("  {line}"), alert)));
        }
    } else {
        lines.push(Line::from(Span::styled("  (none)", dim)));
    }

    lines.push(Line::from(Span::styled(
        "b: blind review | c: contract | i: phase-issue | Up/Down: scroll | Esc: close",
        dim,
    )));

    Paragraph::new(lines)
        .style(primary)
        .wrap(Wrap { trim: false })
}

fn render_lifecycle_status_modal(frame: &mut Frame, app: &App, scroll: u16, modal_rect: Rect) {
    let theme = &app.theme;
    let block = theme.focused_block().title(" Lifecycle Status ");
    let inner = block.inner(modal_rect);
    frame.render_widget(block, modal_rect);

    if inner.width == 0 || inner.height == 0 {
        return;
    }

    let dim = Style::default().fg(theme.dim()).bg(theme.panel_bg());
    let body_h = inner.height.saturating_sub(1);
    if body_h > 0 {
        let body_rect = Rect::new(inner.x, inner.y, inner.width, body_h);
        let widget = lifecycle_status_paragraph(app).scroll((scroll, 0));
        frame.render_widget(widget, body_rect);
    }

    let footer_rect = Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1);
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            join_button_labels(LIFECYCLE_STATUS_BUTTONS_SPEC),
            dim,
        )))
        .style(dim),
        footer_rect,
    );
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::theme::{
        AMBER_ALERT, AMBER_DARK, BANNER, BG_BLACK, COMPACT_HEADER, PANEL_BG, focused_block,
    };

    use orrery_core::config::{
        AgentConfig, HookConfig, HookFailure, McpServerConfig, McpTransportConfig, ProjectConfig,
        RoleConfig, RoleKind, ValidationMode, WorkspaceMount,
    };
    use orrery_core::plan::ImplementationPlan;
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    use super::*;

    fn test_app() -> App {
        let config = ProjectConfig::default_template("demo");
        let roles = vec![
            RoleConfig {
                role_id: "orchestrator".into(),
                display_name: "Orchestrator".into(),
                kind: RoleKind::Orchestrator,
                rules_file: "roles/orchestrator.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "coder".into(),
                display_name: "Coder".into(),
                kind: RoleKind::Implementer,
                rules_file: "roles/coder.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
            RoleConfig {
                role_id: "validator".into(),
                display_name: "Validator".into(),
                kind: RoleKind::Validator,
                rules_file: "roles/validator.md".into(),
                allowed_mcp_tools: Vec::new(),
                skills: Vec::new(),
            },
        ];
        let agents = vec![
            AgentConfig {
                agent_id: "local-qwen".into(),
                display_name: "Local Qwen".into(),
                backend: AgentBackend::LocalModel {
                    inference_id: "vllm".into(),
                    model: "qwen".into(),
                    temperature: 0.1,
                    max_context_tokens: 8192,
                },
            },
            AgentConfig {
                agent_id: "cli-worker".into(),
                display_name: "CLI Worker".into(),
                backend: AgentBackend::AgentCli {
                    image: "worker@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef".into(),
                    command: vec!["worker".into()],
                    workspace_mount: WorkspaceMount::ReadWrite,
                    memory_limit_mb: 512,
                    timeout_secs: 60,
                    keychain_service: None,
                    keychain_account: None,
                    secret_env: None,
                    cargo_cache_dir: None,
                },
            },
            AgentConfig {
                agent_id: "cloud-pro".into(),
                display_name: "Cloud Pro".into(),
                backend: AgentBackend::CloudApi {
                    endpoint_url: "https://api.example.com/v1".into(),
                    model: "pro".into(),
                    temperature: 0.0,
                    max_context_tokens: 16384,
                    keychain_service: "orrery".into(),
                    keychain_account: "testuser".into(),
                },
            },
        ];
        App::new(PathBuf::from("/workspace/demo"), config, roles, agents)
    }

    fn draw_app(app: &App, width: u16, height: u16) -> (Buffer, UiLayoutRegions) {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("test terminal");
        let area = Rect::new(0, 0, width, height);
        let regions = UiLayoutRegions::compute(
            area,
            app.config.stages.len(),
            app.stage_scroll,
            app.slot_scroll,
        );
        terminal
            .draw(|frame| render(frame, app, &regions))
            .expect("draw frame");
        (terminal.backend().buffer().clone(), regions)
    }

    fn rect_text(buf: &Buffer, rect: Rect) -> String {
        let mut out = String::new();
        for y in rect.y..rect.y.saturating_add(rect.height) {
            for x in rect.x..rect.x.saturating_add(rect.width) {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    fn buffer_text(buf: &Buffer) -> String {
        rect_text(buf, *buf.area())
    }

    #[test]
    fn banner_at_80x40_compact_at_80x24() {
        let app = test_app();

        let (buf40, regions40) = draw_app(&app, 80, 40);
        let header40 = rect_text(&buf40, regions40.header);
        assert!(
            header40.contains(BANNER[2].trim()),
            "expected banner row 3 at 80x40, got:\n{header40}"
        );

        let (buf24, regions24) = draw_app(&app, 80, 24);
        let header24 = rect_text(&buf24, regions24.header);
        assert!(
            header24.contains(COMPACT_HEADER),
            "expected COMPACT_HEADER at 80x24, got:\n{header24}"
        );
        assert!(!header24.contains(BANNER[2].trim()));
    }

    #[test]
    fn too_small_notice_at_79x24() {
        let app = test_app();
        let (buf, regions) = draw_app(&app, 79, 24);
        assert!(regions.too_small);
        let text = buffer_text(&buf);
        assert!(text.contains("Terminal too small (need 80×24)"));
        assert!(!text.contains("[Ingest]"));
        assert!(!text.contains(COMPACT_HEADER));

        let (buf_h, regions_h) = draw_app(&app, 80, 23);
        assert!(regions_h.too_small);
        assert!(buffer_text(&buf_h).contains("Terminal too small (need 80×24)"));
        assert_eq!(inner_rect(Rect::new(0, 0, 1, 1)), Rect::default());
    }

    #[test]
    fn status_badges() {
        let mut app = test_app();
        let cases = [
            (RunStatus::Idle, "IDLE"),
            (RunStatus::Running, "RUNNING"),
            (RunStatus::AwaitingOperator, "AWAITING OPERATOR"),
            (RunStatus::Passed, "PASSED"),
            (RunStatus::Error, "ERROR"),
        ];
        for (status, expected) in cases {
            app.status = status;
            let (buf24, regions24) = draw_app(&app, 80, 24);
            let header24 = rect_text(&buf24, regions24.header);
            assert!(
                header24.contains(expected),
                "missing badge {expected} at 80x24 in:\n{header24}"
            );

            let (buf40, regions40) = draw_app(&app, 80, 40);
            let header40 = rect_text(&buf40, regions40.header);
            assert!(
                header40.contains(expected),
                "missing badge {expected} at 80x40 in:\n{header40}"
            );
        }
    }

    #[test]
    fn top_menu_labels() {
        let mut app = test_app();
        let (buf, regions) = draw_app(&app, 80, 24);
        let top_text = rect_text(&buf, regions.top_menu);
        assert!(top_text.contains("[Ingest]"), "top_menu:\n{top_text}");
        assert!(top_text.contains("[Mode: RUN]"), "top_menu:\n{top_text}");
        assert!(top_text.contains("[Stages:"), "top_menu:\n{top_text}");

        app.config.execution_mode = ExecutionMode::Loop;
        app.config.cycle_count = 3;
        let (buf_loop, regions_loop) = draw_app(&app, 80, 24);
        let loop_text = rect_text(&buf_loop, regions_loop.top_menu);
        assert!(loop_text.contains("[Mode: LOOP]"));
        assert!(loop_text.contains("[Cycles: 3]"));
    }

    #[test]
    fn steps_panel_badges() {
        let mut app = test_app();
        let md = "## Step 1: A\nbody\n## Step 2: B\nbody\n## Step 3: C\nbody\n## Step 4: D\nbody\n## Step 5: E\nbody\n";
        app.plan = Some(ImplementationPlan::parse(md, "## Step ").expect("parse plan"));
        app.step_statuses = vec![
            StepStatus::Pending,
            StepStatus::InProgress,
            StepStatus::Passed,
            StepStatus::AwaitingOperator,
            StepStatus::Failed,
        ];

        let (buf, regions) = draw_app(&app, 100, 30);
        let steps_text = rect_text(&buf, regions.steps_panel);
        for badge in ["[ ]", "[>]", "[✓]", "[?]", "[!]"] {
            assert!(
                steps_text.contains(badge),
                "missing step badge {badge} in:\n{steps_text}"
            );
        }
        assert!(
            steps_text.contains("[ ] 1: A"),
            "expected '[ ] 1: A' in:\n{steps_text}"
        );
        assert!(
            !steps_text.contains("1. 1:"),
            "unexpected '1. 1:' in:\n{steps_text}"
        );

        // Fallback step labels without parsed plan and scrolled selection when focused.
        app.plan = None;
        app.step_statuses = vec![StepStatus::Pending; 20];
        app.focus = Focus::StepsPanel;
        app.step_selected = 18;
        app.step_scroll = 15;
        let (buf_scroll, regions_scroll) = draw_app(&app, 80, 24);
        let scrolled_text = rect_text(&buf_scroll, regions_scroll.steps_panel);
        assert!(scrolled_text.contains("Step 19"));
    }

    #[test]
    fn slot_backend_tags() {
        let mut app = test_app();
        app.config.stages[1].agent_ids =
            vec!["local-qwen".into(), "cli-worker".into(), "cloud-pro".into()];
        app.focus = Focus::StageCanvas;
        app.stage_selected = 1;
        app.slot_selected = 1;

        let (buf, regions) = draw_app(&app, 100, 30);
        let canvas_text = rect_text(&buf, regions.stage_canvas);
        for tag in ["LM", "CLI", "API"] {
            assert!(
                canvas_text.contains(tag),
                "missing backend tag {tag} in:\n{canvas_text}"
            );
        }

        app.config.stages[1].role_id.clear();
        let (buf_empty_role, regions_empty_role) = draw_app(&app, 100, 30);
        let empty_role_text = rect_text(&buf_empty_role, regions_empty_role.stage_canvas);
        assert!(empty_role_text.contains("(select role)"));
    }

    #[test]
    fn locked_slots_use_amber_dark() {
        let app = test_app();
        let (buf, regions) = draw_app(&app, 100, 30);
        // Stage 0 is orchestrator (1 unlocked slot -> slot_idx >= 1 is locked).
        let col0 = &regions.stage_columns[0];
        let &(slot_idx, locked_rect) = col0
            .slots
            .iter()
            .find(|&&(idx, _)| idx >= 1)
            .expect("locked slot in stage 0");
        assert!(slot_idx >= app.unlocked_slots(0));
        for y in locked_rect.y..locked_rect.y + locked_rect.height {
            for x in locked_rect.x..locked_rect.x + locked_rect.width {
                assert_eq!(
                    buf[(x, y)].fg,
                    AMBER_DARK,
                    "locked slot cell ({x}, {y}) should have fg AMBER_DARK"
                );
            }
        }
    }

    #[test]
    fn denial_text_uses_amber_alert() {
        let mut app = test_app();
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: Some(1),
            agent_id: Some("cli-worker".into()),
            kind: StreamEventKind::ToolCall,
            text: "filesystem:write_file denied: tool not in allowlist".into(),
            ..StreamEvent::notice("")
        });
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: None,
            agent_id: None,
            kind: StreamEventKind::GateResult,
            text: "gate 'ci:test' failed: exit 1".into(),
            ..StreamEvent::notice("")
        });
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: None,
            agent_id: None,
            kind: StreamEventKind::Output,
            text: "normal output".into(),
            ..StreamEvent::notice("")
        });

        let (buf, regions) = draw_app(&app, 100, 30);
        let inner = inner_rect(regions.live_stream);
        let mut found_denial_cell = false;
        for y in inner.y..inner.y + inner.height {
            let row_str: String = (inner.x..inner.x + inner.width)
                .map(|x| buf[(x, y)].symbol())
                .collect();
            if row_str.contains("denied") {
                found_denial_cell = true;
                for x in inner.x..inner.x + inner.width {
                    if buf[(x, y)].symbol() != " " {
                        assert_eq!(buf[(x, y)].fg, AMBER_ALERT);
                    }
                }
            }
        }
        assert!(found_denial_cell, "expected denial line in live_stream");
    }

    #[test]
    fn approve_reject_whenever_awaiting() {
        let mut app = test_app();
        app.config.validation_mode = ValidationMode::GateAndOperator;
        app.awaiting_operator = false;
        app.mouse_capture = false;

        let (buf_idle, regions_idle) = draw_app(&app, 100, 30);
        let footer_idle = rect_text(&buf_idle, regions_idle.footer_menu);
        assert!(!footer_idle.contains("[Approve]"));
        assert!(!footer_idle.contains("[Reject]"));
        assert!(footer_idle.contains("[Mouse: OFF]"));

        app.awaiting_operator = true;
        app.status = RunStatus::AwaitingOperator;
        app.config.validation_mode = ValidationMode::Agents;
        let (buf_agents, regions_agents) = draw_app(&app, 100, 30);
        let footer_agents = rect_text(&buf_agents, regions_agents.footer_menu);
        assert!(footer_agents.contains("[Approve]"));
        assert!(footer_agents.contains("[Reject]"));

        app.config.validation_mode = ValidationMode::GateAndOperator;
        let (buf_gate, regions_gate) = draw_app(&app, 100, 30);
        let footer_gate = rect_text(&buf_gate, regions_gate.footer_menu);
        assert!(footer_gate.contains("[Approve]"));
        assert!(footer_gate.contains("[Reject]"));

        app.config.validation_mode = ValidationMode::Agents;
        app.awaiting_operator = false;
        app.status = RunStatus::Idle;
        let (buf_agents_idle, regions_agents_idle) = draw_app(&app, 100, 30);
        let footer_agents_idle = rect_text(&buf_agents_idle, regions_agents_idle.footer_menu);
        assert!(!footer_agents_idle.contains("[Approve]"));
        assert!(!footer_agents_idle.contains("[Reject]"));
    }

    #[test]
    fn every_cell_has_black_or_panel_background() {
        let mut app = test_app();
        app.status_message = Some("validation warning".into());
        app.config.hooks.set(
            HookEvent::StepPass,
            HookConfig {
                tool: "git:commit".into(),
                on_failure: HookFailure::Warn,
                args: Default::default(),
            },
        );
        app.config.gate_tools = vec!["ci:test".into()];
        app.push_stream_event(StreamEvent::notice("workflow ready"));
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: None,
            agent_id: Some("local-qwen".into()),
            kind: StreamEventKind::Reasoning,
            text: "thinking".into(),
            ..StreamEvent::notice("")
        });
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: None,
            agent_id: None,
            kind: StreamEventKind::Error,
            text: "error line".into(),
            ..StreamEvent::notice("")
        });

        let modals = [
            Modal::None,
            Modal::Ingest {
                input: "STEPPED_IMPLEMENTATION_PLAN.md".into(),
                marker: "## Step ".into(),
                marker_focused: false,
            },
            Modal::Ingest {
                input: "STEPPED_IMPLEMENTATION_PLAN.md".into(),
                marker: "## Step ".into(),
                marker_focused: true,
            },
            Modal::CyclesEntry { input: "12".into() },
            Modal::Settings,
            Modal::Help,
            Modal::QuitConfirm,
            Modal::RejectFeedback {
                input: "fix tests".into(),
            },
            Modal::Selector(Selector {
                stage: 1,
                slot: 0,
                kind: SelectorKind::Agent,
                options: vec!["local-qwen".into(), "(remove)".into()],
                index: 0,
            }),
            Modal::Selector(Selector {
                stage: 0,
                slot: 0,
                kind: SelectorKind::Role,
                options: (0..15).map(|i| format!("role-{i}")).collect(),
                index: 14,
            }),
            Modal::CatalogList(CatalogListState {
                tab: CatalogTab::Agents,
                selected: 0,
                scroll: 0,
            }),
            Modal::CatalogForm(Box::new(CatalogFormState {
                editing_id: None,
                focused_field: 0,
                error: None,
                kind: CatalogFormKind::Role {
                    role_id: "reviewer".into(),
                    display_name: "Reviewer".into(),
                    kind: orrery_core::config::RoleKind::Validator,
                    allowed_mcp_tools: "fs:read_file".into(),
                    skills: "rust".into(),
                    rules_markdown: "Review carefully.".into(),
                },
            })),
            Modal::CatalogForm(Box::new(CatalogFormState {
                editing_id: None,
                focused_field: 0,
                error: None,
                kind: CatalogFormKind::Inference {
                    inference_id: "local".into(),
                    endpoint_url: "http://192.0.2.10:8080".into(),
                    mode: orrery_core::config::InferenceMode::Single,
                    lifecycle_kind: InferenceLifecycleKind::External,
                    container_name: String::new(),
                    compose_file: String::new(),
                    compose_service: String::new(),
                    unload_after_stage: true,
                    startup_timeout_secs: "300".into(),
                },
            })),
            Modal::CatalogForm(Box::new(CatalogFormState {
                editing_id: None,
                focused_field: 0,
                error: None,
                kind: CatalogFormKind::Agent {
                    agent_id: "cli-worker".into(),
                    display_name: "CLI Worker".into(),
                    backend_kind: AgentBackendKind::AgentCli,
                    inference_id: String::new(),
                    endpoint_url: String::new(),
                    model: String::new(),
                    temperature: "0.1".into(),
                    max_context_tokens: "32768".into(),
                    image: "registry.example.com/worker:1.0".into(),
                    command: "runner --prompt \"fix step 1\"".into(),
                    workspace_mount: orrery_core::config::WorkspaceMount::ReadWrite,
                    memory_limit_mb: "4096".into(),
                    timeout_secs: "1800".into(),
                    secret_env: String::new(),
                    keychain_service: String::new(),
                    keychain_account: String::new(),
                },
            })),
            Modal::CatalogForm(Box::new(CatalogFormState {
                editing_id: None,
                focused_field: 0,
                error: None,
                kind: CatalogFormKind::McpServer {
                    server_id: "mcp-http".into(),
                    transport_kind: McpTransportKind::StreamableHttp,
                    command: String::new(),
                    args: String::new(),
                    endpoint_url: "https://mcp.example.com/sse".into(),
                    keychain_service: "orrery".into(),
                    keychain_account: "mcp".into(),
                    write_tools: "write_file:path".into(),
                },
            })),
            Modal::Gate1Approval {
                reject_input: "needs drops".into(),
                rejecting: true,
                scroll: 0,
            },
            Modal::Gate2Triage {
                selected: 0,
                decisions: vec![
                    FindingDecision {
                        card_id: "card-1".into(),
                        disposition: FindingDisposition::NextPhase,
                    },
                    FindingDecision {
                        card_id: "card-2".into(),
                        disposition: FindingDisposition::Backlog,
                    },
                    FindingDecision {
                        card_id: "card-3".into(),
                        disposition: FindingDisposition::Drop,
                    },
                ],
                scroll: 0,
            },
            Modal::LifecycleStatus { scroll: 0 },
        ];

        for focus in [
            Focus::TopMenu,
            Focus::StepsPanel,
            Focus::StageCanvas,
            Focus::LiveStream,
            Focus::FooterMenu,
        ] {
            app.focus = focus;
            for modal in &modals {
                app.modal = modal.clone();
                for (w, h) in [(79, 24), (80, 24), (120, 40)] {
                    let (buf, _) = draw_app(&app, w, h);
                    for y in 0..h {
                        for x in 0..w {
                            let bg = buf[(x, y)].bg;
                            assert!(
                                bg == BG_BLACK || bg == PANEL_BG,
                                "cell ({x}, {y}) at {w}x{h} with focus={focus:?} modal={modal:?} had bg {bg:?}"
                            );
                        }
                    }
                }
            }
        }

        // Also check Settings modal when roles, agents, gates, and hooks are empty.
        app.roles.clear();
        app.agents.clear();
        app.config.gate_tools.clear();
        app.config.hooks.clear(HookEvent::StepPass);
        app.modal = Modal::Settings;
        let (buf_empty, _) = draw_app(&app, 80, 24);
        assert!(buffer_text(&buf_empty).contains("(none)"));
    }

    #[test]
    fn settings_lists_mcp_servers() {
        let mut app = test_app();
        app.mcp_servers = vec![McpServerConfig {
            server_id: "fs".into(),
            transport: McpTransportConfig::Stdio {
                command: "mcp-fs".into(),
                args: Vec::new(),
            },
            write_tools: Vec::new(),
        }];
        app.modal = Modal::Settings;
        app.settings_scroll = 8;
        let (buf, _) = draw_app(&app, 100, 30);
        let text = buffer_text(&buf);
        assert!(
            text.contains("MCP servers: fs"),
            "expected 'MCP servers: fs' in Settings modal, got:\n{text}"
        );
    }

    #[test]
    fn settings_shows_agent_details_and_guardrail() {
        let mut app = test_app();
        app.agents = vec![
            AgentConfig {
                agent_id: "cli-worker".into(),
                display_name: "CLI Worker".into(),
                backend: AgentBackend::AgentCli {
                    image: "registry.example.com/agents/cli@sha256:0000".into(),
                    command: vec!["worker".into()],
                    workspace_mount: WorkspaceMount::ReadWrite,
                    memory_limit_mb: 512,
                    timeout_secs: 60,
                    keychain_service: None,
                    keychain_account: None,
                    secret_env: None,
                    cargo_cache_dir: None,
                },
            },
            AgentConfig {
                agent_id: "local-qwen".into(),
                display_name: "Local Qwen".into(),
                backend: AgentBackend::LocalModel {
                    inference_id: "vllm".into(),
                    model: "qwen".into(),
                    temperature: 0.1,
                    max_context_tokens: 8192,
                },
            },
        ];
        app.modal = Modal::Settings;
        let (buf, _) = draw_app(&app, 120, 40);
        let text = buffer_text(&buf);
        assert!(
            text.contains("image registry.example.com/agents/cli@sha256:0000"),
            "missing image detail in:\n{text}"
        );
        assert!(
            text.contains("inference "),
            "missing inference detail in:\n{text}"
        );
        let first_40 = &AGENT_CLI_GUARDRAIL_NOTE[..40];
        assert!(
            text.contains(first_40),
            "missing guardrail note prefix {first_40:?} in:\n{text}"
        );
    }

    #[test]
    fn settings_title_counts_warnings() {
        let mut app = test_app();
        app.warnings = vec!["warning one".into(), "warning two".into()];
        app.modal = Modal::Settings;
        let (buf, _) = draw_app(&app, 100, 30);
        let text = buffer_text(&buf);
        assert!(
            text.contains("2 warning(s)"),
            "expected '2 warning(s)' in Settings title, got:\n{text}"
        );
    }

    #[test]
    fn passed_counter_shows_loop_progress() {
        let mut app = test_app();
        app.step_statuses = vec![StepStatus::Passed, StepStatus::Pending, StepStatus::Pending];
        app.config.execution_mode = ExecutionMode::Loop;
        app.config.cycle_count = 5;
        app.run_passed = 2;

        let (buf_loop, regions_loop) = draw_app(&app, 80, 24);
        let top_loop = rect_text(&buf_loop, regions_loop.top_menu);
        assert!(
            top_loop.contains("[Passed: 2/5]"),
            "expected '[Passed: 2/5]' in Loop mode, got:\n{top_loop}"
        );

        app.config.execution_mode = ExecutionMode::Run;
        let (buf_run, regions_run) = draw_app(&app, 80, 24);
        let top_run = rect_text(&buf_run, regions_run.top_menu);
        assert!(
            top_run.contains("[Passed: 1/3]"),
            "expected '[Passed: 1/3]' in Run mode, got:\n{top_run}"
        );
    }

    #[test]
    fn wrap_stream_text_breaks_at_spaces() {
        assert_eq!(
            wrap_stream_text("alpha beta gamma", 11),
            vec!["alpha beta", "  gamma"]
        );
        assert_eq!(wrap_stream_text("short", 20), vec!["short"]);
        assert!(wrap_stream_text("anything", 0).is_empty());
    }

    #[test]
    fn wrap_stream_text_hard_breaks_and_newlines() {
        assert_eq!(
            wrap_stream_text("abcdefghij", 4),
            vec!["abcd", "  ef", "  gh", "  ij"]
        );
        assert_eq!(wrap_stream_text("one\ntwo", 20), vec!["one", "  two"]);
        assert_eq!(wrap_stream_text("abc", 2), vec!["ab", "c"]);
    }

    #[test]
    fn live_stream_wraps_long_lines() {
        let mut app = test_app();
        let words = (0..400)
            .map(|i| format!("w{i}"))
            .collect::<Vec<_>>()
            .join(" ");
        app.push_stream_event(StreamEvent::notice(words));

        let (buf, regions) = draw_app(&app, 80, 30);
        let text = rect_text(&buf, inner_rect(regions.live_stream));
        assert!(text.contains("w399"), "expected w399 in:\n{text}");
        let continuation_rows = text.lines().filter(|line| line.starts_with("  w")).count();
        assert!(
            continuation_rows >= 2,
            "expected at least two continuation rows starting with '  w' in:\n{text}"
        );

        app.stream_scroll = 1;
        let (buf_scrolled, regions_scrolled) = draw_app(&app, 80, 30);
        let scrolled_text = rect_text(&buf_scrolled, inner_rect(regions_scrolled.live_stream));
        assert!(
            !scrolled_text.contains("w399"),
            "expected w399 to scroll off after stream_scroll = 1, got:\n{scrolled_text}"
        );
    }

    #[test]
    fn live_stream_rows_counts_wrapped_rows_up_to_limit() {
        let mut stream = std::collections::VecDeque::new();
        stream.push_back(StreamEvent::notice("alpha beta gamma"));
        stream.push_back(StreamEvent::notice("short"));
        assert_eq!(live_stream_rows(&stream, 11, 100), 3);
        assert_eq!(live_stream_rows(&stream, 11, 1), 1);
        assert_eq!(live_stream_rows(&stream, 0, 100), 0);
        assert_eq!(
            live_stream_rows(&std::collections::VecDeque::new(), 11, 100),
            0
        );
    }

    #[test]
    fn footer_defer_shown_only_while_awaiting() {
        let mut app = test_app();
        app.mouse_capture = false;

        let (buf_idle, regions_idle) = draw_app(&app, 100, 30);
        let footer_idle = rect_text(&buf_idle, regions_idle.footer_menu);
        assert!(!footer_idle.contains("[Defer]"));

        app.awaiting_operator = true;
        app.status = RunStatus::AwaitingOperator;
        let (buf_awaiting, regions_awaiting) = draw_app(&app, 100, 30);
        let footer_awaiting = rect_text(&buf_awaiting, regions_awaiting.footer_menu);
        assert!(footer_awaiting.contains("[Approve]"));
        assert!(footer_awaiting.contains("[Reject]"));
        assert!(footer_awaiting.contains("[Defer]"));
    }

    #[test]
    fn help_lists_new_keys() {
        let mut app = test_app();
        app.modal = Modal::Help;
        let (buf, _) = draw_app(&app, 120, 60);
        let text = buffer_text(&buf);
        assert!(
            text.contains("F5              : Refresh from disk"),
            "expected F5 help line in:\n{text}"
        );
        assert!(
            text.contains("1-5             : Focus top, steps, stages, stream, footer"),
            "expected 1-5 help line in:\n{text}"
        );
    }

    #[test]
    fn tail_scroll_is_zero_until_text_overflows() {
        let short = Paragraph::new("short")
            .block(focused_block())
            .wrap(Wrap { trim: false });
        assert_eq!(tail_scroll(&short, Rect::new(0, 0, 40, 8)), 0);
        let long = Paragraph::new("a".repeat(380))
            .block(focused_block())
            .wrap(Wrap { trim: false });
        assert_eq!(tail_scroll(&long, Rect::new(0, 0, 40, 8)), 4);
    }

    #[test]
    fn reason_modals_wrap_and_keep_the_cursor_row() {
        let mut app = test_app();
        let long = format!("{}END", "word ".repeat(80));
        app.modal = Modal::RejectFeedback {
            input: long.clone(),
        };
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(
            text.contains("END_"),
            "cursor row hidden in Reject:\n{text}"
        );
        app.modal = Modal::DeferReason { input: long };
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(text.contains("END_"), "cursor row hidden in Defer:\n{text}");
    }

    #[test]
    fn modal_scroll_max_stops_at_last_row() {
        let mut app = test_app();
        let area = Rect::new(0, 0, 80, 24);
        assert_eq!(modal_scroll_max(&app, area), 0);
        app.modal = Modal::Help;
        let max = modal_scroll_max(&app, area);
        assert!(max > 0, "Help should overflow a 12-row modal");
        assert_eq!(modal_scroll_max(&app, Rect::new(0, 0, 200, 60)), 0);
        app.help_scroll = max;
        let (buf, _) = draw_app(&app, 80, 24);
        let text = buffer_text(&buf);
        assert!(
            text.contains("Esc             : Close modal"),
            "last Help row not shown at max scroll:\n{text}"
        );
    }

    #[test]
    fn settings_modal_lists_step_defer_hook() {
        let mut app = test_app();
        app.config.hooks.on_step_defer = Some(HookConfig {
            tool: "phased:step_defer".into(),
            on_failure: HookFailure::Warn,
            args: Default::default(),
        });
        app.modal = Modal::Settings;
        let area = Rect::new(0, 0, 80, 24);
        app.settings_scroll = modal_scroll_max(&app, area);
        let (buf, _) = draw_app(&app, area.width, area.height);
        let text = rect_text(&buf, centered_modal_rect(area));
        assert!(
            text.contains("step_defer=phased:step_defer"),
            "expected 'step_defer=phased:step_defer' in Settings modal, got:\n{text}"
        );
    }

    #[test]
    fn ingest_modal_wraps_and_follows_focused_field() {
        let mut app = test_app();
        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = centered_modal_rect(area);

        let path_60 = format!("{}END60", "a/".repeat(27) + "a");
        assert_eq!(path_60.len(), 60);
        app.modal = Modal::Ingest {
            input: path_60.clone(),
            marker: "## Step ".into(),
            marker_focused: false,
        };
        let (buf, _) = draw_app(&app, area.width, area.height);
        let inner = rect_text(&buf, inner_rect(modal_rect));
        let unwrapped: String = inner.lines().map(str::trim_end).collect();
        assert!(
            unwrapped.contains(&path_60),
            "expected complete 60-char path in Ingest modal, got:\n{inner}"
        );
        assert!(
            inner.contains("Marker: ## Step "),
            "expected Marker line visible for short input, got:\n{inner}"
        );
        assert!(
            inner.contains("Tab switches field"),
            "expected hint line visible for short input, got:\n{inner}"
        );

        let path_500 = format!("{}END_PATH", "p ".repeat(246));
        assert_eq!(path_500.len(), 500);
        app.modal = Modal::Ingest {
            input: path_500,
            marker: "## Step ".into(),
            marker_focused: false,
        };
        let (buf, _) = draw_app(&app, area.width, area.height);
        let text = rect_text(&buf, modal_rect);
        assert!(
            text.contains("END_PATH"),
            "expected END_PATH visible when path focused, got:\n{text}"
        );

        let marker_500 = format!("{}END_MARK", "m ".repeat(246));
        assert_eq!(marker_500.len(), 500);
        app.modal = Modal::Ingest {
            input: "STEPPED_IMPLEMENTATION_PLAN.md".into(),
            marker: marker_500,
            marker_focused: true,
        };
        let (buf, _) = draw_app(&app, area.width, area.height);
        let text = rect_text(&buf, modal_rect);
        assert!(
            text.contains("END_MARK"),
            "expected END_MARK visible when marker focused, got:\n{text}"
        );
    }

    #[test]
    fn sanitize_strips_ansi_c0_c1_and_preserves_multiline_newlines() {
        let payload = "\x1b[31mred\x1b[0m\t\x1b]0;evil\x07ok\r\x07\x7f\u{009b}2J\u{0085}\nnext\x1b]2;st\x1b\\!\x1bM";

        let single = sanitize_single_line(payload);
        assert_eq!(single, "red ok next!");
        assert!(!single.contains('\n'));

        let multi = sanitize_multiline(payload);
        assert_eq!(multi, "red ok\nnext!");
        assert!(multi.contains('\n'));
    }

    #[test]
    fn rendered_widgets_strip_escape_and_control_sequences() {
        let assert_buffer_clean = |buf: &Buffer| {
            for y in 0..buf.area().height {
                for x in 0..buf.area().width {
                    for ch in buf[(x, y)].symbol().chars() {
                        assert!(
                            ch != '\x1b'
                                && ch != '\r'
                                && ch != '\t'
                                && ch >= '\x20'
                                && ch != '\x7f'
                                && !('\u{0080}'..='\u{009f}').contains(&ch),
                            "unsafe control char {:?} at ({x}, {y})",
                            ch
                        );
                    }
                }
            }
        };

        let mut app = test_app();
        app.project_root = PathBuf::from("/workspace/\x1b[31mproj\x1b[0m\x07");
        app.status_message = Some("\x1b]0;title\x07alert\r\tmsg\x7f".into());
        let md = "## Step 1: \x1b[1mBuild\x1b[0m\u{009b}2J\nbody\n";
        app.plan = Some(ImplementationPlan::parse(md, "## Step ").expect("parse plan"));
        app.step_statuses = vec![StepStatus::InProgress];
        app.push_stream_event(StreamEvent {
            step_number: Some(1),
            stage_index: Some(0),
            agent_id: Some("\x1b[32mag\x1b[0m".into()),
            kind: StreamEventKind::Output,
            text: "\x1b[31mline1\x1b[0m\r\n\t\x07line2\u{009b}2J".into(),
            ..StreamEvent::notice("")
        });

        let (buf_main, regions_main) = draw_app(&app, 80, 24);
        assert_buffer_clean(&buf_main);
        let header_text = rect_text(&buf_main, regions_main.header);
        assert!(header_text.contains("proj"), "header:\n{header_text}");
        assert!(header_text.contains("alert msg"), "header:\n{header_text}");
        let steps_text = rect_text(&buf_main, regions_main.steps_panel);
        assert!(steps_text.contains("Build"), "steps:\n{steps_text}");
        let stream_text = rect_text(&buf_main, regions_main.live_stream);
        assert!(stream_text.contains("line1"), "stream:\n{stream_text}");
        assert!(stream_text.contains("line2"), "stream:\n{stream_text}");

        app.warnings = vec!["\x1b[31mwarn\x1b[0m\t\x07one\u{009b}2J".into()];
        app.roles[0].role_id = "\x1b[33morch\x1b[0m".into();
        app.agents[0].agent_id = "\x1b[34mqwen\x1b[0m".into();
        app.agents[0].display_name = "\x1b]0;x\x07Local\rQwen\x7f".into();
        app.modal = Modal::Settings;

        let (buf_settings, _) = draw_app(&app, 80, 24);
        assert_buffer_clean(&buf_settings);
        let settings_text = buffer_text(&buf_settings);
        assert!(settings_text.contains("orch"), "settings:\n{settings_text}");
        assert!(
            settings_text.contains("warn one"),
            "settings:\n{settings_text}"
        );
    }

    #[test]
    fn wrap_stream_text_respects_wide_unicode_display_width() {
        let wide_rows = wrap_stream_text("你好世界测试", 6);
        assert_eq!(wide_rows, vec!["你好世", "  界测", "  试"]);
        for row in &wide_rows {
            assert!(
                display_width(row) <= 6,
                "row {row:?} exceeded width 6 (got {})",
                display_width(row)
            );
        }

        let ascii_rows = wrap_stream_text("abcdefghijklm", 6);
        for row in &ascii_rows {
            assert!(
                display_width(row) <= 6,
                "row {row:?} exceeded width 6 (got {})",
                display_width(row)
            );
        }

        // Single character wider than width = 1 must still terminate cleanly.
        let narrow_rows = wrap_stream_text("你好", 1);
        assert_eq!(narrow_rows, vec!["你", "好"]);
    }

    #[test]
    fn selector_space_confirms_and_empty_placeholders_render() {
        let mut app = test_app();
        app.agents.clear();
        app.warnings.clear();
        app.modal = Modal::Settings;
        let (buf_settings, _) = draw_app(&app, 80, 24);
        let settings_text = buffer_text(&buf_settings);
        let agents_section = settings_text
            .split("Agents:")
            .nth(1)
            .expect("Settings modal should include Agents:");
        assert!(
            agents_section.contains("(none)"),
            "expected '(none)' under Agents: in Settings modal, got:\n{settings_text}"
        );

        app.modal = Modal::Selector(Selector {
            stage: 1,
            slot: 0,
            kind: SelectorKind::Agent,
            options: Vec::new(),
            index: 0,
        });
        let (buf_selector, _) = draw_app(&app, 80, 24);
        let selector_text = buffer_text(&buf_selector);
        assert!(
            selector_text.contains("(none)"),
            "expected '(none)' in empty Selector modal, got:\n{selector_text}"
        );

        app.modal = Modal::Help;
        let (buf_help, _) = draw_app(&app, 80, 24);
        let help_text = buffer_text(&buf_help);
        assert!(
            help_text.contains("PgUp/PgDn/End"),
            "expected 'PgUp/PgDn/End' in Help modal, got:\n{help_text}"
        );
    }

    #[test]
    fn custom_theme_renders_palette_border_and_sanitized_chrome() {
        use orrery_core::theme::{BorderStyle, RgbColor, ThemeChrome, ThemeConfig, ThemePalette};

        let bg = Color::Rgb(11, 22, 33);
        let panel_bg = Color::Rgb(22, 33, 44);
        let primary = Color::Rgb(50, 210, 140);
        let custom_header = format!("\x1b[31mSOLAR-HEADER-\x1b[0m{}\x07", "X".repeat(110));
        let theme_cfg = ThemeConfig {
            palette: ThemePalette {
                bg: RgbColor::new(11, 22, 33),
                panel_bg: RgbColor::new(22, 33, 44),
                primary: RgbColor::new(50, 210, 140),
                bright: RgbColor::new(160, 250, 200),
                dim: RgbColor::new(40, 110, 80),
                dark: RgbColor::new(20, 60, 45),
                alert: RgbColor::new(235, 65, 55),
            },
            chrome: ThemeChrome {
                border_style: BorderStyle::Rounded,
                compact_header: custom_header,
                banner: vec![
                    "\x1b[32mCUSTOM-ROW-1\x1b[0m\x07".into(),
                    "CUSTOM-ROW-2\u{009b}2J".into(),
                    "\x1b]0;evil\x07CUSTOM-ROW-3".into(),
                ],
            },
        };

        let mut app = test_app();
        app.theme = Theme::from_config(&theme_cfg);
        app.config.theme = Some("solar".into());
        app.theme_warning = Some("theme 'solar' fell back on warning".into());
        app.refresh_warnings();

        // (a) 80x24: compact header truncated, [IDLE] visible, no ESC bytes, rounded corners, custom RGB palette.
        let (buf24, regions24) = draw_app(&app, 80, 24);
        let header24 = rect_text(&buf24, regions24.header);
        assert!(
            header24.contains("[IDLE]"),
            "expected [IDLE] badge in 80x24 header:\n{header24}"
        );
        assert!(
            header24.contains("SOLAR-HEADER-"),
            "expected sanitized header text in 80x24 header:\n{header24}"
        );
        assert!(
            !header24.contains('\x1b'),
            "header must not contain ESC bytes:\n{header24}"
        );
        assert_eq!(
            buf24[(regions24.header.x, regions24.header.y)].symbol(),
            "╭",
            "expected Rounded top-left corner on header panel"
        );
        assert_eq!(
            buf24[(regions24.top_menu.x, regions24.top_menu.y)].symbol(),
            "╭",
            "expected Rounded top-left corner on focused top menu panel"
        );

        let mut saw_bg = false;
        let mut saw_panel_bg = false;
        let mut saw_primary = false;
        for y in 0..buf24.area().height {
            for x in 0..buf24.area().width {
                let cell = &buf24[(x, y)];
                assert!(
                    !cell.symbol().contains('\x1b'),
                    "unexpected ESC at ({x}, {y})"
                );
                if cell.bg == bg {
                    saw_bg = true;
                }
                if cell.bg == panel_bg {
                    saw_panel_bg = true;
                }
                if cell.fg == primary {
                    saw_primary = true;
                }
            }
        }
        assert!(saw_bg, "expected cells using custom bg {bg:?}");
        assert!(
            saw_panel_bg,
            "expected cells using custom panel_bg {panel_bg:?}"
        );
        assert!(
            saw_primary,
            "expected cells using custom primary {primary:?}"
        );

        // (b) 120x40: custom 3-row banner renders inside regions.header with custom primary/bg and no ESC.
        let (buf40, regions40) = draw_app(&app, 120, 40);
        let header40_inner = inner_rect(regions40.header);
        let banner_text = rect_text(&buf40, header40_inner);
        assert!(
            banner_text.contains("CUSTOM-ROW-1")
                && banner_text.contains("CUSTOM-ROW-2")
                && banner_text.contains("CUSTOM-ROW-3"),
            "expected all 3 custom banner rows in header:\n{banner_text}"
        );
        assert!(!banner_text.contains('\x1b'));
        let first_cell = &buf40[(header40_inner.x, header40_inner.y)];
        assert_eq!(first_cell.symbol(), "C");
        assert_eq!(first_cell.fg, primary);
        assert_eq!(first_cell.bg, bg);

        // (c) Settings modal displays `Theme: solar` and includes `app.theme_warning` under `Warnings:`.
        app.modal = Modal::Settings;
        let (buf_settings_top, _) = draw_app(&app, 120, 40);
        let settings_top_text = buffer_text(&buf_settings_top);
        assert!(
            settings_top_text.contains("theme 'solar' fell back on warning"),
            "expected theme warning in Settings modal:\n{settings_top_text}"
        );
        app.settings_scroll = modal_scroll_max(&app, Rect::new(0, 0, 120, 40));
        let (buf_settings_bottom, _) = draw_app(&app, 120, 40);
        let settings_bottom_text = buffer_text(&buf_settings_bottom);
        assert!(
            settings_bottom_text.contains("Theme: solar"),
            "expected 'Theme: solar' in Settings modal:\n{settings_bottom_text}"
        );
    }

    #[test]
    fn theme_selector_renders_at_min_size_with_long_name() {
        let mut app = test_app();
        let long_ansi_name = format!("\x1b[31m{}\x1b[0m", "theme-name-".repeat(6));
        assert!(long_ansi_name.len() >= 60);
        app.modal = Modal::Selector(Selector {
            stage: 0,
            slot: 0,
            kind: SelectorKind::Theme,
            options: vec!["default".into(), long_ansi_name],
            index: 1,
        });

        let area = Rect::new(0, 0, 80, 24);
        let (buf, _) = draw_app(&app, area.width, area.height);
        let modal_rect = centered_modal_rect(area);
        let modal_text = rect_text(&buf, modal_rect);

        assert!(
            modal_text.contains(" Select Theme "),
            "expected ' Select Theme ' title inside centered modal:\n{modal_text}"
        );
        assert!(
            modal_text.contains("> "),
            "expected selection marker '> ' inside theme selector:\n{modal_text}"
        );
        for y in 0..buf.area().height {
            for x in 0..buf.area().width {
                assert!(
                    !buf[(x, y)].symbol().contains('\x1b'),
                    "unexpected ESC byte at ({x}, {y})"
                );
            }
        }
    }

    #[test]
    fn settings_modal_title_omits_read_only_when_no_warnings() {
        let mut app = test_app();
        app.warnings.clear();
        app.modal = Modal::Settings;
        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = centered_modal_rect(area);

        let (buf, _) = draw_app(&app, area.width, area.height);
        let text = rect_text(&buf, modal_rect);
        assert!(
            text.contains(" Settings "),
            "expected ' Settings ' title in Settings modal, got:\n{text}"
        );
        assert!(
            !text.contains("read-only"),
            "did not expect 'read-only' in Settings modal title, got:\n{text}"
        );

        app.warnings.push("sample warning".into());
        let (buf_warn, _) = draw_app(&app, area.width, area.height);
        let text_warn = rect_text(&buf_warn, modal_rect);
        assert!(
            text_warn.contains(" Settings — 1 warning(s) "),
            "expected ' Settings — 1 warning(s) ' title in Settings modal, got:\n{text_warn}"
        );
    }

    #[test]
    fn catalog_list_and_role_inference_forms_render_at_80x24() {
        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        let mut app = test_app();

        // 1. Render Modal::CatalogList
        app.modal = Modal::CatalogList(CatalogListState {
            tab: CatalogTab::Roles,
            selected: 0,
            scroll: 0,
        });
        let (buf_list, _) = draw_app(&app, area.width, area.height);
        let list_text = rect_text(&buf_list, modal_rect);
        assert!(
            list_text.contains(" Catalog "),
            "expected ' Catalog ' title inside catalog_modal_rect:\n{list_text}"
        );
        for y in 0..buf_list.area().height {
            for x in 0..buf_list.area().width {
                let bg = buf_list[(x, y)].bg;
                assert!(
                    bg == BG_BLACK || bg == PANEL_BG,
                    "CatalogList cell ({x}, {y}) had unexpected bg {bg:?}"
                );
            }
        }

        // 2. Render Modal::CatalogForm (Role with validation error)
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 0,
            error: Some("role_id 'user' is reserved".into()),
            kind: CatalogFormKind::Role {
                role_id: "user".into(),
                display_name: "User".into(),
                kind: orrery_core::config::RoleKind::Implementer,
                allowed_mcp_tools: String::new(),
                skills: String::new(),
                rules_markdown: "Rules".into(),
            },
        }));
        let (buf_role, _) = draw_app(&app, area.width, area.height);
        let role_text = rect_text(&buf_role, modal_rect);
        assert!(
            role_text.contains("[Save]"),
            "expected '[Save]' in Role form:\n{role_text}"
        );
        assert!(
            role_text.contains("reserved"),
            "expected validation error in Role form:\n{role_text}"
        );
        for y in 0..buf_role.area().height {
            for x in 0..buf_role.area().width {
                let bg = buf_role[(x, y)].bg;
                assert!(
                    bg == BG_BLACK || bg == PANEL_BG,
                    "Role CatalogForm cell ({x}, {y}) had unexpected bg {bg:?}"
                );
            }
        }

        // 3. Render Modal::CatalogForm (Inference with 120-char endpoint URL focused)
        let prefix = "http://192.0.2.10:8080/";
        let suffix = "END_URL";
        let pad_len = 120usize.saturating_sub(prefix.len() + suffix.len());
        let long_url = format!("{prefix}{}{suffix}", "a".repeat(pad_len));
        assert_eq!(long_url.len(), 120);
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 1,
            error: None,
            kind: CatalogFormKind::Inference {
                inference_id: "local".into(),
                endpoint_url: long_url,
                mode: orrery_core::config::InferenceMode::Single,
                lifecycle_kind: InferenceLifecycleKind::External,
                container_name: String::new(),
                compose_file: String::new(),
                compose_service: String::new(),
                unload_after_stage: true,
                startup_timeout_secs: "300".into(),
            },
        }));
        let (buf_inf, _) = draw_app(&app, area.width, area.height);
        let inf_text = rect_text(&buf_inf, modal_rect);
        assert!(
            inf_text.contains("END_URL"),
            "expected 'END_URL' tail in Inference form:\n{inf_text}"
        );
        assert!(
            inf_text.contains("[Save]"),
            "expected '[Save]' in Inference form:\n{inf_text}"
        );
        for y in 0..buf_inf.area().height {
            for x in 0..buf_inf.area().width {
                let bg = buf_inf[(x, y)].bg;
                assert!(
                    bg == BG_BLACK || bg == PANEL_BG,
                    "Inference CatalogForm cell ({x}, {y}) had unexpected bg {bg:?}"
                );
            }
        }
    }

    #[test]
    fn agent_cli_and_mcp_forms_render_guardrail_and_errors_at_80x24() {
        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        let mut app = test_app();

        // 1. AgentCli form with guardrail note and validation error
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 3,
            error: Some("container image must not use :latest".into()),
            kind: CatalogFormKind::Agent {
                agent_id: "cli-worker".into(),
                display_name: "CLI Worker".into(),
                backend_kind: AgentBackendKind::AgentCli,
                inference_id: String::new(),
                endpoint_url: String::new(),
                model: String::new(),
                temperature: "0.1".into(),
                max_context_tokens: "32768".into(),
                image: "worker:latest".into(),
                command: "runner --prompt \"fix step 1\"".into(),
                workspace_mount: orrery_core::config::WorkspaceMount::ReadWrite,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: String::new(),
                keychain_service: String::new(),
                keychain_account: String::new(),
            },
        }));
        let (buf_agent, _) = draw_app(&app, area.width, area.height);
        let agent_text = rect_text(&buf_agent, modal_rect);
        let guardrail_prefix = &AGENT_CLI_GUARDRAIL_NOTE[..30];
        assert!(
            agent_text.contains(" Add Agent "),
            "expected ' Add Agent ' title:\n{agent_text}"
        );
        assert!(
            agent_text.contains("[Save]"),
            "expected '[Save]' in AgentCli form:\n{agent_text}"
        );
        assert!(
            agent_text.contains(guardrail_prefix),
            "expected AGENT_CLI_GUARDRAIL_NOTE prefix '{guardrail_prefix}' in AgentCli form:\n{agent_text}"
        );
        assert!(
            agent_text.contains("must not use :latest"),
            "expected error text in AgentCli form:\n{agent_text}"
        );
        let mut saw_alert_fg = false;
        let mut outside_agent = String::new();
        for y in 0..buf_agent.area().height {
            for x in 0..buf_agent.area().width {
                let cell = &buf_agent[(x, y)];
                assert!(
                    cell.bg == BG_BLACK || cell.bg == PANEL_BG,
                    "AgentCli CatalogForm cell ({x}, {y}) had unexpected bg {:?}",
                    cell.bg
                );
                assert!(
                    !cell.symbol().contains('\x1b'),
                    "unexpected ESC byte at ({x}, {y})"
                );
                let in_modal = x >= modal_rect.x
                    && x < modal_rect.x + modal_rect.width
                    && y >= modal_rect.y
                    && y < modal_rect.y + modal_rect.height;
                if in_modal && cell.fg == AMBER_ALERT && cell.bg == PANEL_BG {
                    saw_alert_fg = true;
                }
                if !in_modal {
                    outside_agent.push_str(cell.symbol());
                }
            }
            outside_agent.push('\n');
        }
        assert!(
            saw_alert_fg,
            "expected alert-styled guardrail/error cells inside AgentCli modal"
        );
        assert!(
            !outside_agent.contains(guardrail_prefix),
            "guardrail note escaped catalog_modal_rect:\n{outside_agent}"
        );
        assert!(
            !outside_agent.contains("must not use :latest"),
            "error text escaped catalog_modal_rect:\n{outside_agent}"
        );

        // 2. McpServer StreamableHttp form with validation error
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: Some("mcp-http".into()),
            focused_field: 2,
            error: Some("keychain_service and keychain_account must both be set".into()),
            kind: CatalogFormKind::McpServer {
                server_id: "mcp-http".into(),
                transport_kind: McpTransportKind::StreamableHttp,
                command: String::new(),
                args: String::new(),
                endpoint_url: "https://mcp.example.com/sse".into(),
                keychain_service: "orrery".into(),
                keychain_account: String::new(),
                write_tools: "write_file:path".into(),
            },
        }));
        let (buf_mcp, _) = draw_app(&app, area.width, area.height);
        let mcp_text = rect_text(&buf_mcp, modal_rect);
        assert!(
            mcp_text.contains(" Edit MCP Server "),
            "expected ' Edit MCP Server ' title:\n{mcp_text}"
        );
        assert!(
            mcp_text.contains("[Save]"),
            "expected '[Save]' in MCP form:\n{mcp_text}"
        );
        assert!(
            mcp_text.contains("https://mcp.example.com/sse"),
            "expected endpoint URL in MCP form:\n{mcp_text}"
        );
        assert!(
            mcp_text.contains("must both be set"),
            "expected error text in MCP form:\n{mcp_text}"
        );
        let mut outside_mcp = String::new();
        for y in 0..buf_mcp.area().height {
            for x in 0..buf_mcp.area().width {
                let cell = &buf_mcp[(x, y)];
                assert!(
                    cell.bg == BG_BLACK || cell.bg == PANEL_BG,
                    "MCP CatalogForm cell ({x}, {y}) had unexpected bg {:?}",
                    cell.bg
                );
                assert!(
                    !cell.symbol().contains('\x1b'),
                    "unexpected ESC byte at ({x}, {y})"
                );
                let in_modal = x >= modal_rect.x
                    && x < modal_rect.x + modal_rect.width
                    && y >= modal_rect.y
                    && y < modal_rect.y + modal_rect.height;
                if !in_modal {
                    outside_mcp.push_str(cell.symbol());
                }
            }
            outside_mcp.push('\n');
        }
        assert!(
            !outside_mcp.contains("must both be set"),
            "MCP error text escaped catalog_modal_rect:\n{outside_mcp}"
        );
    }

    #[test]
    fn catalog_modals_sanitize_ansi_controls_and_wrap_long_fields_at_80x24() {
        let payload = "\x1b[31mevil\x1b[0m\t\x07\u{009b}2J\x1b]0;title\x07ok";
        let long_tail = format!("{}TAIL_MARK", "x".repeat(191));
        assert_eq!(long_tail.len(), 200);

        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);

        let assert_no_control_chars = |buf: &Buffer, label: &str| {
            for y in 0..buf.area().height {
                for x in 0..buf.area().width {
                    for ch in buf[(x, y)].symbol().chars() {
                        assert!(
                            ch != '\x1b'
                                && ch != '\r'
                                && ch != '\t'
                                && ch >= '\x20'
                                && ch != '\x7f'
                                && !('\u{0080}'..='\u{009f}').contains(&ch),
                            "{label}: control char {ch:?} leaked at ({x}, {y})"
                        );
                    }
                }
            }
        };

        let mut app = test_app();
        app.roles = vec![RoleConfig {
            role_id: format!("role-{payload}"),
            display_name: format!("Role {payload}"),
            kind: RoleKind::Implementer,
            allowed_mcp_tools: vec![payload.into()],
            skills: vec![payload.into()],
            rules_file: payload.into(),
        }];
        app.agents = vec![AgentConfig {
            agent_id: format!("agent-{payload}"),
            display_name: format!("Agent {payload}"),
            backend: AgentBackend::LocalModel {
                inference_id: format!("inf-{payload}"),
                model: format!("model-{payload}"),
                temperature: 0.1,
                max_context_tokens: 32_768,
            },
        }];
        app.mcp_servers = vec![McpServerConfig {
            server_id: format!("mcp-{payload}"),
            transport: McpTransportConfig::Stdio {
                command: "mcp-cmd".into(),
                args: vec![payload.into()],
            },
            write_tools: Vec::new(),
        }];
        app.inference = vec![orrery_core::config::InferenceConfig {
            inference_id: format!("inf-{payload}"),
            endpoint_url: format!("http://127.0.0.1:8080/{payload}"),
            mode: orrery_core::config::InferenceMode::Single,
            lifecycle: orrery_core::config::InferenceLifecycle::External,
            unload_after_stage: false,
            startup_timeout_secs: 60,
        }];

        // 1. CatalogList across all 4 tabs
        for tab in [
            CatalogTab::Roles,
            CatalogTab::Agents,
            CatalogTab::McpServers,
            CatalogTab::Inference,
        ] {
            app.modal = Modal::CatalogList(CatalogListState {
                tab,
                selected: 0,
                scroll: 0,
            });
            let (buf, _) = draw_app(&app, area.width, area.height);
            assert_no_control_chars(&buf, &format!("CatalogList({tab:?})"));
        }

        // 2. All 4 CatalogForm kinds with ANSI payloads and 200-char focused fields ending in TAIL_MARK
        let forms: [(&str, CatalogFormState); 4] = [
            (
                "Role",
                CatalogFormState {
                    editing_id: None,
                    focused_field: 5,
                    error: None,
                    kind: CatalogFormKind::Role {
                        role_id: payload.into(),
                        display_name: payload.into(),
                        kind: RoleKind::Implementer,
                        allowed_mcp_tools: payload.into(),
                        skills: payload.into(),
                        rules_markdown: format!("{payload}{long_tail}"),
                    },
                },
            ),
            (
                "Inference",
                CatalogFormState {
                    editing_id: None,
                    focused_field: 1,
                    error: None,
                    kind: CatalogFormKind::Inference {
                        inference_id: payload.into(),
                        endpoint_url: format!("{payload}{long_tail}"),
                        mode: orrery_core::config::InferenceMode::Single,
                        lifecycle_kind: InferenceLifecycleKind::External,
                        container_name: String::new(),
                        compose_file: String::new(),
                        compose_service: String::new(),
                        unload_after_stage: false,
                        startup_timeout_secs: "60".into(),
                    },
                },
            ),
            (
                "Agent",
                CatalogFormState {
                    editing_id: None,
                    focused_field: 4,
                    error: None,
                    kind: CatalogFormKind::Agent {
                        agent_id: payload.into(),
                        display_name: payload.into(),
                        backend_kind: AgentBackendKind::LocalModel,
                        inference_id: payload.into(),
                        endpoint_url: String::new(),
                        model: format!("{payload}{long_tail}"),
                        temperature: "0.1".into(),
                        max_context_tokens: "32768".into(),
                        image: String::new(),
                        command: String::new(),
                        workspace_mount: WorkspaceMount::None,
                        memory_limit_mb: "4096".into(),
                        timeout_secs: "1800".into(),
                        secret_env: String::new(),
                        keychain_service: String::new(),
                        keychain_account: String::new(),
                    },
                },
            ),
            (
                "McpServer",
                CatalogFormState {
                    editing_id: None,
                    focused_field: 3,
                    error: None,
                    kind: CatalogFormKind::McpServer {
                        server_id: payload.into(),
                        transport_kind: McpTransportKind::Stdio,
                        command: payload.into(),
                        args: format!("{payload}{long_tail}"),
                        endpoint_url: String::new(),
                        keychain_service: String::new(),
                        keychain_account: String::new(),
                        write_tools: payload.into(),
                    },
                },
            ),
        ];

        for (label, form) in forms {
            app.modal = Modal::CatalogForm(Box::new(form));
            let (buf, _) = draw_app(&app, area.width, area.height);
            assert_no_control_chars(&buf, &format!("CatalogForm({label})"));
            let inner_text = rect_text(&buf, inner_rect(modal_rect));
            let unwrapped: String = inner_text.lines().map(str::trim_end).collect();
            assert!(
                inner_text.contains("TAIL_MARK") || unwrapped.contains("TAIL_MARK"),
                "expected TAIL_MARK inside catalog_modal_rect for {label}:\n{inner_text}"
            );
        }

        // 3. Help modal documents r/a/m/i (Settings) and modal_scroll_max at 200x60 remains 0
        app.modal = Modal::Help;
        assert_eq!(modal_scroll_max(&app, Rect::new(0, 0, 200, 60)), 0);
        let (help_buf, _) = draw_app(&app, 200, 60);
        assert_no_control_chars(&help_buf, "Help");
        let help_text = rect_text(&help_buf, centered_modal_rect(Rect::new(0, 0, 200, 60)));
        assert!(
            help_text.contains("r/a/m/i (Settings)"),
            "expected 'r/a/m/i (Settings)' in Help modal:\n{help_text}"
        );
    }

    #[test]
    fn catalog_form_pinned_error_keeps_top_fields_visible_and_clickable_at_80x24() {
        use crossterm::event::{
            KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
        };

        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        let inner = inner_rect(modal_rect);

        let err_msg = format!(
            "\x1b[31mValidation failed:\x1b[0m {}PINNED_ERR_END",
            "detail segment ".repeat(9)
        );
        assert!(sanitize_single_line(&err_msg).len() >= 137);

        let long_account = format!("{}TAIL_MARK", "x".repeat(191));
        assert_eq!(long_account.len(), 200);

        let mut app = test_app();
        app.modal = Modal::CatalogForm(Box::new(CatalogFormState {
            editing_id: None,
            focused_field: 10,
            error: Some(err_msg),
            kind: CatalogFormKind::Agent {
                agent_id: "cli-worker".into(),
                display_name: "CLI Worker".into(),
                backend_kind: AgentBackendKind::AgentCli,
                inference_id: String::new(),
                endpoint_url: String::new(),
                model: String::new(),
                temperature: "0.1".into(),
                max_context_tokens: "32768".into(),
                image: "worker:1.0".into(),
                command: "runner --prompt \"fix\"".into(),
                workspace_mount: WorkspaceMount::ReadWrite,
                memory_limit_mb: "4096".into(),
                timeout_secs: "1800".into(),
                secret_env: "API_TOKEN".into(),
                keychain_service: "orrery".into(),
                keychain_account: long_account,
            },
        }));

        let assert_no_control_chars = |buf: &Buffer, label: &str| {
            for y in 0..buf.area().height {
                for x in 0..buf.area().width {
                    for ch in buf[(x, y)].symbol().chars() {
                        assert!(
                            ch != '\x1b'
                                && ch >= '\x20'
                                && ch != '\x7f'
                                && !('\u{0080}'..='\u{009f}').contains(&ch),
                            "{label}: control char {ch:?} leaked at ({x}, {y})"
                        );
                    }
                }
            }
        };

        // 1. With focused_field = 10, fields scroll > 0 while pinned error and [Save] stay visible.
        if let Modal::CatalogForm(form) = &app.modal {
            let layout = catalog_form_layout(form, inner, &app.theme);
            let fields_rect = layout.fields_rect.expect("fields_rect present");
            let (error_rect, _) = layout.error_banner.expect("error_banner present");
            assert_eq!(error_rect.height, 3);
            let (_, _, scroll) = catalog_form_lines_and_scroll(form, fields_rect, &app.theme);
            assert!(scroll > 0, "expected scroll > 0 for 200-char field 10");
        }
        let (buf_tail, _) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf_tail, "CatalogForm(focused=10)");
        let modal_text_tail = rect_text(&buf_tail, modal_rect);
        let inner_text_tail = rect_text(&buf_tail, inner);
        let unwrapped_tail: String = inner_text_tail.lines().map(str::trim_end).collect();
        assert!(
            inner_text_tail.contains("TAIL_MARK") || unwrapped_tail.contains("TAIL_MARK"),
            "expected TAIL_MARK inside modal:\n{modal_text_tail}"
        );
        assert!(
            inner_text_tail.contains("Validation failed:")
                && unwrapped_tail.contains("PINNED_ERR_END"),
            "expected pinned error text inside modal:\n{modal_text_tail}"
        );
        assert!(
            inner_text_tail.contains("[Save]"),
            "expected [Save] inside modal:\n{modal_text_tail}"
        );

        // 2. Tab wraps focus from field 10 -> field 0; top field, error, and [Save] stay visible.
        app.handle_key_event(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE));
        let (field0_rect, error_rect, bottom_rect) = match &app.modal {
            Modal::CatalogForm(form) => {
                assert_eq!(form.focused_field, 0);
                assert!(form.error.is_some());
                let layout = catalog_form_layout(form, inner, &app.theme);
                let (error_rect, _) = layout.error_banner.expect("error_banner present");
                let bottom_rect = layout.bottom_rect.expect("bottom_rect present");
                let geom = catalog_form_geometry(form, area, &app.theme);
                let field0_rect = geom
                    .fields
                    .iter()
                    .find_map(|(idx, r)| (*idx == 0).then_some(*r))
                    .expect("field 0 must be present in catalog_form_geometry");
                (field0_rect, error_rect, bottom_rect)
            }
            other => panic!("expected Modal::CatalogForm, got {other:?}"),
        };

        let (buf_top, regions_top) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf_top, "CatalogForm(focused=0)");
        let modal_text_top = rect_text(&buf_top, modal_rect);
        let inner_text_top = rect_text(&buf_top, inner);
        let unwrapped_top: String = inner_text_top.lines().map(str::trim_end).collect();
        assert!(
            inner_text_top.contains("> Agent ID:"),
            "expected '> Agent ID:' inside modal:\n{modal_text_top}"
        );
        assert!(
            inner_text_top.contains("Validation failed:")
                && unwrapped_top.contains("PINNED_ERR_END"),
            "expected pinned error text inside modal:\n{modal_text_top}"
        );
        assert!(
            inner_text_top.contains("[Save]"),
            "expected [Save] inside modal:\n{modal_text_top}"
        );
        assert!(
            field0_rect.y + field0_rect.height <= error_rect.y,
            "field 0 rect {field0_rect:?} must sit strictly above error_rect {error_rect:?}"
        );
        assert!(
            error_rect.y + error_rect.height <= bottom_rect.y,
            "error_rect {error_rect:?} must sit strictly above bottom_rect {bottom_rect:?}"
        );

        // 3. Move focus to field 3 and left-click field 0 -> focus returns to 0.
        if let Modal::CatalogForm(form) = &mut app.modal {
            form.focused_field = 3;
        }
        app.handle_mouse_event(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: field0_rect.x,
                row: field0_rect.y,
                modifiers: KeyModifiers::NONE,
            },
            &regions_top,
        );
        match &app.modal {
            Modal::CatalogForm(form) => assert_eq!(form.focused_field, 0),
            other => panic!("expected Modal::CatalogForm, got {other:?}"),
        }
    }

    #[test]
    fn lifecycle_modals_render_at_80x24_with_long_text_and_ansi_sanitization() {
        use orrery_core::lifecycle::{BlindSealRecord, LifecycleStage, StepDrops, TriageFinding};

        let assert_no_control_chars = |buf: &Buffer, label: &str| {
            for y in 0..buf.area.height {
                for x in 0..buf.area.width {
                    for ch in buf[(x, y)].symbol().chars() {
                        assert!(
                            !ch.is_control(),
                            "{label}: raw control char {ch:?} at ({x}, {y})"
                        );
                    }
                }
            }
        };

        let mut app = test_app();
        app.lifecycle.phase_id = "AK\x1b[31m-phase".into();
        app.lifecycle.stage = LifecycleStage::Gate1AwaitingApproval;
        app.lifecycle.drops = vec![StepDrops {
            step_id: "254".into(),
            drops: vec![format!(
                "\x1b[31mDROP_START\x1b[0m {} DROP_END\x07",
                "x".repeat(80)
            )],
        }];
        app.lifecycle.triage_findings = vec![
            TriageFinding {
                card_id: "card-1".into(),
                title: format!("\x1b[32mLong finding alpha {}\x1b[0m", "a".repeat(90)),
                class: "bug".into(),
                location: "crates/orrery-tui/src/app.rs:10".into(),
                recommended: FindingDisposition::NextPhase,
                decision: None,
            },
            TriageFinding {
                card_id: "card-2".into(),
                title: format!("Long finding beta {}", "b".repeat(90)),
                class: "debt".into(),
                location: "crates/orrery-tui/src/widgets.rs:20".into(),
                recommended: FindingDisposition::Backlog,
                decision: None,
            },
            TriageFinding {
                card_id: "card-3".into(),
                title: format!("Long finding gamma {}", "c".repeat(90)),
                class: "note".into(),
                location: "docs/tui.md:30".into(),
                recommended: FindingDisposition::Drop,
                decision: None,
            },
        ];
        app.lifecycle.blind_seal = Some(BlindSealRecord {
            review_path: PathBuf::from(".phased/reviews/phase-AK.md"),
            seal_sha256: "deadbeef0123456789abcdef0123456789abcdef0123456789abcdef01234567".into(),
            tracker_sha256: "cafebabe0123456789abcdef".into(),
            sealed_at: "2026-12-28T20:00:00Z".into(),
            verified: true,
        });
        app.lifecycle.last_issue_reason = Some("step 2 deferred: \x1b[31mboom\x07\x1b[0m".into());

        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        assert_eq!((modal_rect.width, modal_rect.height), (68, 18));

        // 1. Gate 1 Approval modal
        app.modal = Modal::Gate1Approval {
            reject_input: String::new(),
            rejecting: false,
            scroll: 0,
        };
        let (buf1, _) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf1, "Gate1Approval");
        let text1 = rect_text(&buf1, modal_rect);
        assert!(
            text1.contains("Gate 1 Plan Approval"),
            "missing title:\n{text1}"
        );
        assert!(
            text1.contains("DROP_START"),
            "missing sanitized drop:\n{text1}"
        );
        assert!(text1.contains("[Approve]"), "missing [Approve]:\n{text1}");
        assert!(text1.contains("[Lint]"), "missing [Lint]:\n{text1}");
        assert!(text1.contains("[Close]"), "missing [Close]:\n{text1}");

        // 2. Gate 2 Triage modal
        app.modal = Modal::Gate2Triage {
            selected: 0,
            decisions: vec![
                FindingDecision {
                    card_id: "card-1".into(),
                    disposition: FindingDisposition::NextPhase,
                },
                FindingDecision {
                    card_id: "card-2".into(),
                    disposition: FindingDisposition::Backlog,
                },
                FindingDecision {
                    card_id: "card-3".into(),
                    disposition: FindingDisposition::Drop,
                },
            ],
            scroll: 0,
        };
        let (buf2, _) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf2, "Gate2Triage");
        let text2 = rect_text(&buf2, modal_rect);
        assert!(
            text2.contains("Gate 2 Finding Triage"),
            "missing title:\n{text2}"
        );
        assert!(
            text2.contains("[next-phase]"),
            "missing [next-phase]:\n{text2}"
        );
        assert!(text2.contains("[backlog]"), "missing [backlog]:\n{text2}");
        assert!(text2.contains("[drop]"), "missing [drop]:\n{text2}");
        assert!(text2.contains("[Apply]"), "missing [Apply]:\n{text2}");
        assert!(text2.contains("[Cycle]"), "missing [Cycle]:\n{text2}");
        assert!(text2.contains("[Close]"), "missing [Close]:\n{text2}");

        // 3. Lifecycle Status modal (VERIFIED)
        app.modal = Modal::LifecycleStatus { scroll: 0 };
        let (buf3, _) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf3, "LifecycleStatus(verified)");
        let text3 = rect_text(&buf3, modal_rect);
        assert!(
            text3.contains("Lifecycle Status"),
            "missing title:\n{text3}"
        );
        assert!(text3.contains("[VERIFIED]"), "missing [VERIFIED]:\n{text3}");
        assert!(
            text3.contains("deadbeef01234567"),
            "missing seal_sha256:\n{text3}"
        );
        assert!(
            text3.contains("boom"),
            "missing sanitized issue reason:\n{text3}"
        );
        assert!(
            text3.contains("[Blind Review]"),
            "missing [Blind Review]:\n{text3}"
        );
        assert!(text3.contains("[Contract]"), "missing [Contract]:\n{text3}");
        assert!(
            text3.contains("[Phase-Issue]"),
            "missing [Phase-Issue]:\n{text3}"
        );
        assert!(text3.contains("[Close]"), "missing [Close]:\n{text3}");

        // 4. Lifecycle Status modal (UNVERIFIED)
        if let Some(seal) = &mut app.lifecycle.blind_seal {
            seal.verified = false;
        }
        let (buf4, _) = draw_app(&app, area.width, area.height);
        assert_no_control_chars(&buf4, "LifecycleStatus(unverified)");
        let text4 = rect_text(&buf4, modal_rect);
        assert!(
            text4.contains("[UNVERIFIED]"),
            "missing [UNVERIFIED]:\n{text4}"
        );
    }

    #[test]
    fn gate1_modal_keeps_reject_input_visible_with_long_drops_at_80x24() {
        use orrery_core::lifecycle::{LifecycleStage, StepDrops};

        let mut app = test_app();
        app.lifecycle.phase_id = "AK2".into();
        app.lifecycle.stage = LifecycleStage::Gate1AwaitingApproval;
        app.lifecycle.drops = vec![StepDrops {
            step_id: "256".into(),
            drops: (1..=16)
                .map(|i| format!("dropped legacy item {i}"))
                .collect(),
        }];

        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        let inner = inner_rect(modal_rect);

        app.modal = Modal::Gate1Approval {
            reject_input: String::new(),
            rejecting: false,
            scroll: 0,
        };
        let scroll_max_normal = modal_scroll_max(&app, area);

        let reason = "needs clearer drop justification for step 256";
        app.modal = Modal::Gate1Approval {
            reject_input: reason.into(),
            rejecting: true,
            scroll: 0,
        };
        let scroll_max_rejecting = modal_scroll_max(&app, area);
        assert_eq!(
            scroll_max_rejecting,
            scroll_max_normal + 2,
            "rejecting mode must reduce body height by 2 rows and increase modal_scroll_max"
        );

        let (buf, _) = draw_app(&app, area.width, area.height);
        let reject_row0 = rect_text(
            &buf,
            Rect::new(inner.x, inner.y + inner.height - 3, inner.width, 1),
        );
        let reject_row1 = rect_text(
            &buf,
            Rect::new(inner.x, inner.y + inner.height - 2, inner.width, 1),
        );
        let footer_row = rect_text(
            &buf,
            Rect::new(inner.x, inner.y + inner.height - 1, inner.width, 1),
        );

        assert!(
            reject_row0.contains("Reject reason"),
            "missing reject prompt above footer:\n{reject_row0}"
        );
        assert!(
            reject_row1.contains(&format!("> {reason}_")),
            "missing reject input and cursor above footer:\n{reject_row1}"
        );
        assert!(
            footer_row.contains("[Approve]"),
            "missing [Approve] on footer row:\n{footer_row}"
        );

        // Long input (> inner.width) must tail-fit so newest characters and `_` stay visible.
        let long_tail = "newest-typed-tail-259";
        let long_reason = format!("{}{long_tail}", "prefix-padding-".repeat(6));
        app.modal = Modal::Gate1Approval {
            reject_input: long_reason,
            rejecting: true,
            scroll: 0,
        };
        let (buf_long, _) = draw_app(&app, area.width, area.height);
        let long_row1 = rect_text(
            &buf_long,
            Rect::new(inner.x, inner.y + inner.height - 2, inner.width, 1),
        );
        assert!(
            long_row1.contains(&format!("{long_tail}_")),
            "tail of long reject input and cursor must stay visible:\n{long_row1}"
        );
    }

    #[test]
    fn gate2_modal_keeps_title_visible_when_location_exceeds_width_at_80x24() {
        use orrery_core::lifecycle::{LifecycleStage, TriageFinding};

        let mut app = test_app();
        app.lifecycle.phase_id = "AK2".into();
        app.lifecycle.stage = LifecycleStage::Gate2AwaitingTriage;
        let long_location = "crates/orrery-core/src/very/deep/module/path/for/testing/example_long_location.rs:1234-5678";
        assert!(long_location.len() >= 90);
        app.lifecycle.triage_findings = vec![TriageFinding {
            card_id: "card-1".into(),
            title: "Visible defect title".into(),
            class: "bug".into(),
            location: long_location.into(),
            recommended: FindingDisposition::NextPhase,
            decision: None,
        }];
        app.modal = Modal::Gate2Triage {
            selected: 0,
            decisions: vec![FindingDecision {
                card_id: "card-1".into(),
                disposition: FindingDisposition::NextPhase,
            }],
            scroll: 0,
        };

        let area = Rect::new(0, 0, 80, 24);
        let modal_rect = catalog_modal_rect(area);
        let inner = inner_rect(modal_rect);
        let list_h = gate2_list_height(inner);
        let detail_y = inner.y + 1 + u16::try_from(list_h).unwrap_or(0);

        let (buf, _) = draw_app(&app, area.width, area.height);
        let row0 = rect_text(&buf, Rect::new(inner.x, detail_y, inner.width, 1));
        let row1 = rect_text(&buf, Rect::new(inner.x, detail_y + 1, inner.width, 1));
        let row2 = rect_text(&buf, Rect::new(inner.x, detail_y + 2, inner.width, 1));

        assert!(
            row0.contains("Selected: card-1"),
            "detail row 0 missing Selected:\n{row0}"
        );
        assert!(
            row1.contains("Location: crates/orrery-core/src/"),
            "detail row 1 missing truncated Location:\n{row1}"
        );
        assert!(
            row2.contains("Title: Visible defect title"),
            "detail row 2 missing Title:\n{row2}"
        );
    }
}
