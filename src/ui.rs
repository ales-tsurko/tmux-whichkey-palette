//! Ratatui rendering for the which-key palette.

use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Constraint, Layout, Position, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::{
    app::{App, Mode},
    search::{Entry, EntryKind},
    tree::{Action, Item},
};

/// Draw one full frame.
pub(crate) fn draw(frame: &mut Frame<'_>, app: &App) {
    let area = frame.area();
    let base = Style::default().bg(app.theme.surface).fg(app.theme.fg);
    frame.buffer_mut().set_style(area, base);
    let rows = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(0),
        Constraint::Length(1),
    ])
    .split(area);
    let (Some(header), Some(rule), Some(body), Some(footer)) = (
        rows.first().copied(),
        rows.get(1).copied(),
        rows.get(2).copied(),
        rows.get(3).copied(),
    ) else {
        return;
    };
    draw_header(frame, app, header);
    draw_rule(frame, app, rule);
    draw_body(frame, app, body);
    draw_footer(frame, app, footer);
    if matches!(app.mode, Mode::Search | Mode::Prompt) {
        let (x, y) = input_cursor(app, header);
        frame.set_cursor_position(Position::new(x, y));
    }
}

fn draw_header(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let (left, right) = header_content(app);
    draw_bar(frame, app, area, left, right, app.theme.secondary);
}

fn header_content(app: &App) -> (Line<'static>, &'static str) {
    match app.mode {
        Mode::Search => {
            let base = Style::default().bg(app.theme.surface).fg(app.theme.fg);
            let input = if app.query.is_empty() {
                Span::styled(
                    "type to filter actions, bindings and commands",
                    Style::default().fg(app.theme.rule),
                )
            } else {
                Span::styled(app.query.clone(), base)
            };
            (
                Line::from(vec![
                    Span::styled("Search  ", Style::default().fg(app.theme.secondary)),
                    input,
                ]),
                "esc clear",
            )
        }
        Mode::Prompt => {
            let base = Style::default().bg(app.theme.surface).fg(app.theme.fg);
            let input = app
                .prompt
                .as_ref()
                .map_or_else(String::new, |prompt| prompt.input.clone());
            (
                Line::from(vec![
                    Span::styled("Run  ", Style::default().fg(app.theme.secondary)),
                    Span::styled(input, base),
                ]),
                "esc cancel",
            )
        }
        Mode::Confirm => (breadcrumb_line(app), "y/n"),
        Mode::Tree => (breadcrumb_line(app), "close (esc)"),
    }
}

fn draw_bar(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    left: Line<'_>,
    right: &str,
    right_color: Color,
) {
    let buffer = frame.buffer_mut();
    let base = Style::default().bg(app.theme.surface).fg(app.theme.fg);
    buffer.set_style(area, base);
    buffer.set_line(area.x + 1, area.y, &left, area.width.saturating_sub(2));
    if right.is_empty() {
        return;
    }
    let right_width = right.width() as u16;
    let right_x = area
        .x
        .saturating_add(area.width)
        .saturating_sub(right_width + 1);
    buffer.set_stringn(
        right_x,
        area.y,
        right,
        usize::from(right_width),
        Style::default().fg(right_color),
    );
}

fn breadcrumb_line(app: &App) -> Line<'static> {
    let mut spans = vec![Span::styled(
        "Keys",
        Style::default()
            .fg(app.theme.fg)
            .add_modifier(Modifier::BOLD),
    )];
    for title in app.breadcrumbs().iter().skip(1) {
        spans.push(Span::styled(" › ", Style::default().fg(app.theme.rule)));
        spans.push(Span::styled(
            title.clone(),
            Style::default().fg(app.theme.secondary),
        ));
    }
    Line::from(spans)
}

fn input_cursor(app: &App, header: Rect) -> (u16, u16) {
    let (prefix, text) = match app.mode {
        Mode::Search => ("Search  ", app.query.as_str()),
        Mode::Prompt => (
            "Run  ",
            app.prompt
                .as_ref()
                .map_or("", |prompt| prompt.input.as_str()),
        ),
        _ => ("", ""),
    };
    let x = header
        .x
        .saturating_add(1)
        .saturating_add(prefix.width() as u16)
        .saturating_add(text.width() as u16);
    (x.min(header.right().saturating_sub(1)), header.y)
}

fn draw_rule(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let buffer = frame.buffer_mut();
    let line = "─".repeat(area.width as usize);
    buffer.set_stringn(
        area.x + 1,
        area.y,
        &line,
        usize::from(area.width.saturating_sub(2)),
        Style::default().fg(app.theme.rule).bg(app.theme.surface),
    );
}

fn draw_body(frame: &mut Frame<'_>, app: &App, area: Rect) {
    if area.height == 0 || area.width == 0 {
        return;
    }
    let menu = app.current_menu();
    let (length, selected, empty) = if matches!(app.mode, Mode::Search) {
        (app.results.len(), app.result_selected, "No matches.")
    } else {
        let Some(menu) = menu else {
            return;
        };
        (
            menu.items.len(),
            app.nav.selected.unwrap_or(0),
            "This menu is empty.",
        )
    };
    draw_scroll_rows(
        frame,
        app,
        area,
        length,
        selected,
        empty,
        |frame, app, offset, row, columns, selected| {
            if matches!(app.mode, Mode::Search) {
                let entry = app
                    .results
                    .get(offset)
                    .and_then(|index| app.search.entries.get(*index));
                if let Some(entry) = entry {
                    draw_entry_row(frame, app, entry, row, columns, selected);
                }
                return;
            }
            let Some(item) = menu.and_then(|menu| menu.items.get(offset)) else {
                return;
            };
            if item.separator {
                draw_separator(frame, app, row);
            } else {
                draw_item_row(frame, app, item, row, columns, selected);
            }
        },
    );
}

fn draw_scroll_rows(
    frame: &mut Frame<'_>,
    app: &App,
    area: Rect,
    length: usize,
    selected: usize,
    empty: &str,
    mut draw: impl FnMut(&mut Frame<'_>, &App, usize, Rect, &Columns, bool),
) {
    if length == 0 {
        frame.buffer_mut().set_stringn(
            area.x + 2,
            area.y,
            empty,
            usize::from(area.width.saturating_sub(4)),
            Style::default().fg(app.theme.secondary),
        );
        return;
    }
    let top = scroll_top(Some(selected), length, area.height);
    let columns = Columns::new(area.width);
    for offset in top..length.min(top.saturating_add(area.height as usize)) {
        let y = area.y + (offset - top) as u16;
        let row = Rect::new(area.x, y, area.width, 1);
        draw(frame, app, offset, row, &columns, offset == selected);
    }
}

fn draw_separator(frame: &mut Frame<'_>, app: &App, row: Rect) {
    let buffer = frame.buffer_mut();
    let line = "─".repeat(row.width as usize);
    buffer.set_stringn(
        row.x + 2,
        row.y,
        &line,
        usize::from(row.width.saturating_sub(4)),
        Style::default().fg(app.theme.rule).bg(app.theme.surface),
    );
}

fn draw_item_row(
    frame: &mut Frame<'_>,
    app: &App,
    item: &Item,
    row: Rect,
    columns: &Columns,
    selected: bool,
) {
    let buffer = frame.buffer_mut();
    let (row_style, label_style) = row_styles(app, selected);
    buffer.set_style(row, row_style);
    let marker_width = 1u16;
    let marker = if selected { "▌" } else { " " };
    let marker_color = if selected {
        app.theme.item_color(item.color.as_deref())
    } else {
        app.theme.rule
    };
    buffer.set_stringn(
        row.x,
        row.y,
        marker,
        usize::from(marker_width),
        Style::default().fg(marker_color).bg(row_bg(app, selected)),
    );

    let mut x = row.x + 2;
    if let Some(icon) = &item.icon {
        let icon_width = icon.width() as u16;
        buffer.set_stringn(
            x,
            row.y,
            icon,
            usize::from(icon_width.min(columns.left.saturating_sub(4))),
            Style::default()
                .fg(app.theme.item_color(item.color.as_deref()))
                .bg(row_bg(app, selected)),
        );
        x = x.saturating_add(icon_width).saturating_add(1);
    }

    let key = item.key.as_ref().map(|key| key.display().to_owned());
    let key_width = key.as_deref().map_or(0, |key| key.width() as u16 + 2);
    let chevron = matches!(item.action, Action::Child(_));
    let label_width = columns
        .left
        .saturating_sub(x.saturating_sub(row.x))
        .saturating_sub(key_width)
        .saturating_sub(4)
        .saturating_sub(u16::from(chevron));
    let label = fit(&item.label, label_width);
    buffer.set_stringn(
        x,
        row.y,
        &label,
        usize::from(label_width),
        Style::default()
            .fg(label_style.fg.unwrap_or(app.theme.fg))
            .bg(row_bg(app, selected)),
    );
    x = x.saturating_add(label.width() as u16);
    if let Some(key) = key {
        x = x.saturating_add(2);
        draw_keycap(buffer, app, key.as_str(), x, row.y, selected);
        x = x.saturating_add(key.width() as u16 + 2);
    }
    if chevron {
        buffer.set_stringn(
            x.saturating_add(1),
            row.y,
            "›",
            1,
            Style::default()
                .fg(app.theme.secondary)
                .bg(row_bg(app, selected)),
        );
    }

    if columns.hint > 0 {
        let hint = item.hint.as_deref().unwrap_or("");
        let hint = fit(hint, columns.hint);
        buffer.set_stringn(
            row.x + columns.hint_x,
            row.y,
            &hint,
            usize::from(columns.hint),
            Style::default()
                .fg(app.theme.secondary)
                .bg(row_bg(app, selected)),
        );
    }
    if columns.right > 0 {
        let detail = match &item.action {
            Action::Child(index) => app.tree.menu(*index).map_or_else(
                || "submenu".to_owned(),
                |menu| format!("{} bindings", menu.selectable().len()),
            ),
            Action::Tmux(command) | Action::Shell(command) => command.clone(),
            Action::Binding(reference) => {
                format!("{}:{}", reference.table, reference.key)
            }
            Action::Unavailable(message) => message.clone(),
        };
        draw_right(frame, app, &detail, row, columns, selected);
    }
}

fn draw_entry_row(
    frame: &mut Frame<'_>,
    app: &App,
    entry: &Entry,
    row: Rect,
    columns: &Columns,
    selected: bool,
) {
    let buffer = frame.buffer_mut();
    let (row_style, _) = row_styles(app, selected);
    buffer.set_style(row, row_style);
    let marker = if selected { "▌" } else { " " };
    let marker_color = if selected {
        app.theme.accent
    } else {
        app.theme.rule
    };
    buffer.set_stringn(
        row.x,
        row.y,
        marker,
        1,
        Style::default().fg(marker_color).bg(row_bg(app, selected)),
    );
    let kind_color = match entry.kind {
        EntryKind::Action => Color::LightYellow,
        EntryKind::Binding => Color::LightGreen,
        EntryKind::Command => Color::LightBlue,
    };
    buffer.set_stringn(
        row.x + 2,
        row.y,
        entry.kind.glyph(),
        1,
        Style::default().fg(kind_color).bg(row_bg(app, selected)),
    );
    let label_width = columns.left.saturating_sub(4);
    let label = fit(&entry.title, label_width);
    buffer.set_stringn(
        row.x + 4,
        row.y,
        &label,
        usize::from(label_width),
        Style::default().fg(app.theme.fg).bg(row_bg(app, selected)),
    );
    if columns.hint > 0 {
        let hint = format!("{} · {}", entry.category, entry.description);
        let hint = fit(&hint, columns.hint);
        buffer.set_stringn(
            row.x + columns.hint_x,
            row.y,
            &hint,
            usize::from(columns.hint),
            Style::default()
                .fg(app.theme.secondary)
                .bg(row_bg(app, selected)),
        );
    }
    if columns.right > 0 {
        draw_right(frame, app, entry.trailing(), row, columns, selected);
    }
}

fn draw_right(
    frame: &mut Frame<'_>,
    app: &App,
    text: &str,
    row: Rect,
    columns: &Columns,
    selected: bool,
) {
    let buffer = frame.buffer_mut();
    let text = fit(text, columns.right);
    let x = row
        .x
        .saturating_add(row.width)
        .saturating_sub(text.width() as u16 + 2);
    buffer.set_stringn(
        x,
        row.y,
        &text,
        usize::from(columns.right),
        Style::default()
            .fg(app.theme.secondary)
            .bg(row_bg(app, selected)),
    );
}

fn draw_keycap(buffer: &mut Buffer, app: &App, key: &str, x: u16, y: u16, selected: bool) {
    let label = format!(" {key} ");
    let width = label.width() as u16;
    let mut style = Style::default().fg(app.theme.key_fg);
    if app.theme.key_reverse {
        style = style.add_modifier(Modifier::REVERSED);
    } else if let Some(bg) = app.theme.key_bg {
        style = style.bg(bg);
    }
    if selected && app.theme.selected_bg.is_none() {
        style = style.add_modifier(Modifier::REVERSED);
    }
    buffer.set_stringn(x, y, &label, usize::from(width), style);
}

fn draw_footer(frame: &mut Frame<'_>, app: &App, area: Rect) {
    let hints = match app.mode {
        Mode::Search if app.query.is_empty() => {
            "type to search all commands   ↑↓ select   ⏎ run   esc clear"
        }
        Mode::Search => "↑↓ select   ⏎ run   esc clear",
        Mode::Prompt => "⏎ run   esc cancel",
        Mode::Confirm => "y confirm   n cancel   esc cancel",
        Mode::Tree => {
            if app.nav.stack.is_empty() {
                "↑↓ move   ⏎ run   / search   esc close"
            } else {
                "↑↓ move   ⏎ run   ← back   / search   esc close"
            }
        }
    };
    let (detail, color) = if let Some(status) = &app.status {
        (status.clone(), Color::Yellow)
    } else if let Some(prompt) = &app.prompt {
        (prompt.input.clone(), app.theme.secondary)
    } else if let Some(confirm) = &app.confirm {
        (confirm.message.clone(), app.theme.secondary)
    } else {
        let detail = match app.mode {
            Mode::Search => app
                .selected_result()
                .map_or_else(String::new, |entry| entry.detail().to_owned()),
            _ => app
                .current_item()
                .map(|item| item_detail(app, item))
                .unwrap_or_default(),
        };
        (detail, app.theme.secondary)
    };
    let width = area.width.saturating_sub(4);
    let detail = fit(&detail, width);
    let left = Line::from(Span::styled(
        hints,
        Style::default().fg(app.theme.secondary),
    ));
    draw_bar(frame, app, area, left, &detail, color);
}

fn item_detail(app: &App, item: &Item) -> String {
    match &item.action {
        Action::Child(index) => app.tree.menu(*index).map_or_else(String::new, |menu| {
            format!("{} bindings", menu.selectable().len())
        }),
        Action::Tmux(command) | Action::Shell(command) => command.clone(),
        Action::Binding(reference) => format!("{}:{}", reference.table, reference.key),
        Action::Unavailable(message) => message.clone(),
    }
}

fn row_styles(app: &App, selected: bool) -> (Style, Style) {
    if !selected {
        return (
            Style::default().bg(app.theme.surface).fg(app.theme.fg),
            Style::default().fg(app.theme.fg),
        );
    }
    if let Some(bg) = app.theme.selected_bg {
        (
            Style::default().bg(bg).fg(app.theme.selected_fg),
            Style::default().fg(app.theme.selected_fg),
        )
    } else if app.theme.selected_reverse {
        let style = Style::default()
            .fg(app.theme.selected_fg)
            .add_modifier(Modifier::REVERSED);
        (style, style)
    } else {
        (
            Style::default()
                .bg(app.theme.surface)
                .fg(app.theme.selected_fg),
            Style::default().fg(app.theme.selected_fg),
        )
    }
}

fn row_bg(app: &App, selected: bool) -> Color {
    if selected {
        app.theme.selected_bg.unwrap_or(app.theme.surface)
    } else {
        app.theme.surface
    }
}

/// Column positions for the full-width table.
#[derive(Clone, Copy, Debug)]
struct Columns {
    left: u16,
    hint_x: u16,
    hint: u16,
    right: u16,
}

impl Columns {
    fn new(width: u16) -> Self {
        let left = (width * 40 / 100).clamp(24, 64);
        let right = if width >= 120 { (width / 4).min(52) } else { 0 };
        let hint_x = left.saturating_add(2);
        let hint = width
            .saturating_sub(hint_x)
            .saturating_sub(right)
            .saturating_sub(2);
        Self {
            left,
            hint_x,
            hint,
            right,
        }
    }
}

fn scroll_top(selected: Option<usize>, length: usize, height: u16) -> usize {
    let height = height as usize;
    if height == 0 || length <= height {
        return 0;
    }
    let selected = selected.unwrap_or(0);
    selected
        .saturating_sub(height.saturating_sub(1))
        .min(length - height)
}

/// Truncate text by display width, adding an ellipsis when it does not fit.
fn fit(text: &str, width: u16) -> String {
    let width = width as usize;
    if text.width() <= width {
        return text.to_owned();
    }
    if width == 0 {
        return String::new();
    }
    let mut result = String::new();
    let mut used = 0;
    for character in text.chars() {
        let size = character.width().unwrap_or(0);
        if used + size + 1 > width {
            break;
        }
        result.push(character);
        used += size;
    }
    result.push('…');
    result
}

#[cfg(test)]
mod tests {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    use super::{draw, fit};
    use crate::{
        app::{App, ConfirmState, Mode, PromptState, test_app},
        tree::Action,
    };

    fn render(app: &App, width: u16, height: u16) {
        let backend = TestBackend::new(width, height);
        let mut terminal = Terminal::new(backend).expect("terminal");
        terminal.draw(|frame| draw(frame, app)).expect("draw frame");
    }

    #[test]
    fn renders_every_mode() {
        let mut app = test_app();
        render(&app, 140, 24);

        app.handle_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::NONE));
        render(&app, 140, 24);

        app.mode = Mode::Search;
        render(&app, 140, 24);
        app.query = "split".to_owned();
        app.results = app.search.filter("split");
        render(&app, 140, 24);
        app.results.clear();
        render(&app, 80, 10);

        app.mode = Mode::Prompt;
        app.prompt = Some(PromptState {
            input: "rename-window work".to_owned(),
            action: Action::Tmux("rename-window".to_owned()),
            return_search: false,
            confirm: false,
        });
        render(&app, 40, 8);

        app.mode = Mode::Confirm;
        app.confirm = Some(ConfirmState {
            action: Action::Tmux("kill-window".to_owned()),
            message: "Run this destructive command?".to_owned(),
            return_search: false,
        });
        render(&app, 140, 24);

        app.status = Some("status message".to_owned());
        render(&app, 140, 24);
    }

    #[test]
    fn truncates_with_ellipsis() {
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("ab", 4), "ab");
    }

    #[test]
    fn empty_width_returns_empty() {
        assert_eq!(fit("abc", 0), "");
    }
}
