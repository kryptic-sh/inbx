use hjkl_editor_tui::spinner;
use hjkl_form::{
    Field as FormField,
    FormMode,
};
use inbx_composer::{
    Composer,
    Field as ComposerField,
};
use inbx_config::theme::{
    Rgb,
    Theme,
};
use ratatui::layout::{
    Constraint,
    Direction,
    Layout,
    Rect,
};
use ratatui::style::{
    Color,
    Modifier,
    Style,
};
use ratatui::text::{
    Line,
    Span,
};
use ratatui::widgets::{
    Block,
    Borders,
    Clear,
    List,
    ListItem,
    Paragraph,
    Wrap,
};

use super::ACTIVE_THEME;
use super::app::{
    ActivePicker,
    App,
    FolderCrudPrompt,
    Mode,
    MovePickerMode,
    Pane,
    selected_folder_last_sync,
};
use super::binds::{
    Action,
    Category,
    current_context,
};

pub(super) fn draw(f: &mut ratatui::Frame, app: &App) {
    let area = f.area();
    let outer = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Min(1), Constraint::Length(1)])
        .split(area);

    if let Some(c) = app.composer.as_ref() {
        draw_composer(f, c, &app.status, outer[0]);
        draw_status(f, app, outer[1]);
        return;
    }

    let body = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Length(28),
            Constraint::Length(40),
            Constraint::Min(20),
        ])
        .split(outer[0]);

    draw_folders(f, app, body[0]);
    draw_messages(f, app, body[1]);
    draw_preview(f, app, body[2]);
    if app.move_picker.is_some() {
        draw_move_picker(f, app, outer[0]);
    }
    if app.outbox.is_some() {
        draw_outbox(f, app, outer[0]);
    }
    if app.search.is_some() {
        draw_search(f, app, outer[0]);
    }
    if app.thread.is_some() {
        draw_thread(f, app, outer[0]);
    }
    if app.account_picker.is_some() {
        draw_account_picker(f, app, outer[0]);
    }
    if app.contacts.is_some() {
        draw_contacts(f, app, outer[0]);
    }
    if app.ical.is_some() {
        draw_ical(f, app, outer[0]);
    }
    if app.active_picker.is_some() {
        draw_active_picker(f, app, outer[0]);
    }
    if app.folder_crud.is_some() {
        draw_folder_crud(f, app, outer[0]);
    }
    if app.folder_crud_prompt.is_some() {
        draw_folder_crud_prompt(f, app, outer[0]);
    }
    if app.active_wizard.is_some() {
        draw_active_wizard(f, app, outer[0]);
    }
    if app.active_sieve_wizard.is_some() {
        draw_sieve_wizard(f, app, outer[0]);
    }
    if app.show_help {
        draw_help(f, app, outer[0]);
    }
    draw_status(f, app, outer[1]);
}

fn draw_help(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let ctx = current_context(app);
    let mut lines: Vec<String> = Vec::new();

    // Collect actions per category, preserving the canonical category order.
    let all_categories = [
        Category::Navigation,
        Category::MessageOps,
        Category::Compose,
        Category::ComposerControls,
        Category::Overlays,
        Category::Global,
    ];

    for cat in all_categories {
        let rows: Vec<_> = Action::all_rows_in(ctx)
            .filter(|(_, _, c)| *c == cat)
            .collect();
        if rows.is_empty() {
            continue;
        }
        lines.push(format!("  {}", cat.label()));
        for (key, desc, _) in rows {
            lines.push(format!("    {:<16}— {}", key.label, desc));
        }
        lines.push(String::new());
    }
    // Remove trailing blank line.
    if lines.last().map(|l| l.is_empty()).unwrap_or(false) {
        lines.pop();
    }

    let height = (lines.len() as u16 + 2).min(area.height);
    let width = 64u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let para = Paragraph::new(lines.join("\n"))
        .block(pane_block("help (any key dismisses)", true))
        .wrap(Wrap { trim: false });
    f.render_widget(para, popup);
}

fn theme() -> &'static Theme {
    ACTIVE_THEME.get_or_init(Theme::default)
}

pub(super) fn pane_block(title: &str, focused: bool) -> Block<'_> {
    let t = theme();
    let color = if focused {
        rgb(&t.focused)
    } else {
        rgb(&t.unfocused)
    };
    Block::default()
        .borders(Borders::ALL)
        .title(title)
        .border_style(Style::default().fg(color))
}

fn rgb(c: &Rgb) -> Color {
    Color::Rgb(c.0, c.1, c.2)
}

/// Friendly name for a folder. Prefers IMAP `special_use` attributes (e.g.
/// `\Trash` → `Trash`); else strips known provider prefixes (`[Gmail]/`,
/// `INBOX/`) so nested mailboxes don't carry the parent label.
fn folder_display_name(name: &str, special_use: Option<&str>) -> String {
    match special_use {
        Some("\\All") => return "All Mail".into(),
        Some("\\Archive") => return "Archive".into(),
        Some("\\Drafts") => return "Drafts".into(),
        Some("\\Sent") => return "Sent".into(),
        Some("\\Trash") => return "Trash".into(),
        Some("\\Junk") => return "Spam".into(),
        Some("\\Flagged") => return "Starred".into(),
        _ => {}
    }
    if name.eq_ignore_ascii_case("INBOX") {
        return "Inbox".into();
    }
    name.strip_prefix("[Gmail]/")
        .or_else(|| name.strip_prefix("INBOX/"))
        .unwrap_or(name)
        .to_string()
}

fn draw_folders(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let items: Vec<ListItem> = app
        .folders
        .iter()
        .map(|fld| {
            let name = folder_display_name(&fld.name, fld.special_use.as_deref());
            let unread = app.folder_unread.get(&fld.name).copied().unwrap_or(0);
            let label = if unread > 0 {
                format!("{name}  ({unread})")
            } else {
                name
            };
            let style = if unread > 0 {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            ListItem::new(Line::from(Span::styled(label, style)))
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("folders", app.pane == Pane::Folders))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, area, &mut app.folder_state.clone());
}

fn draw_messages(f: &mut ratatui::Frame, app: &App, area: Rect) {
    // Inner row width = pane width − borders (2). Right-pad the sender so the
    // relative-time stamp lands flush right.
    let row_width = area.width.saturating_sub(2) as usize;
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let items: Vec<ListItem> = app
        .messages
        .iter()
        .map(|m| {
            let unread = !m.flags.to_ascii_lowercase().contains("seen");
            let from = m.from_addr.clone().unwrap_or_default();
            let subj = m.subject.clone().unwrap_or_default();
            let when = m
                .date_unix
                .map(|t| format_age_short(now_unix - t))
                .unwrap_or_default();
            let from_style = if unread {
                Style::default()
                    .fg(rgb(&theme().unread))
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            let subj_style = if unread {
                Style::default().add_modifier(Modifier::BOLD)
            } else {
                Style::default()
            };
            // Truncate sender to leave room for the timestamp + 1 space.
            let when_w = when.chars().count();
            let max_from = row_width.saturating_sub(when_w + 1);
            let from_trunc = truncate(&from, max_from);
            let from_pad_w = row_width.saturating_sub(when_w);
            let from_padded = format!("{from_trunc:<pad$}", pad = from_pad_w);
            ListItem::new(vec![
                Line::from(vec![
                    Span::styled(from_padded, from_style),
                    Span::styled(when, Style::default().add_modifier(Modifier::DIM)),
                ]),
                Line::from(Span::styled(subj, subj_style)),
            ])
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("messages", app.pane == Pane::Messages))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED));
    f.render_stateful_widget(list, area, &mut app.msg_state.clone());
}

fn draw_preview(f: &mut ratatui::Frame, app: &App, area: Rect) {
    #[allow(unused_mut)]
    let mut title = app
        .current_message()
        .and_then(|m| m.subject.clone())
        .unwrap_or_else(|| "preview".into());

    #[cfg(feature = "tree-sitter")]
    {
        // Title hint while grammar is loading (cb.lang not yet in cache).
        if let Some(cb) = app
            .current_rendered
            .as_ref()
            .and_then(|r| r.code_body.as_ref())
            && app
                .grammar_cache
                .try_lock()
                .ok()
                .is_none_or(|c| !c.contains_key(cb.lang))
        {
            title = format!("{title}  [highlighting {}…]", cb.lang);
        }

        if let Some(styled) = try_draw_highlighted_preview(app) {
            let para = Paragraph::new(styled)
                .block(pane_block(&title, app.pane == Pane::Preview))
                .wrap(Wrap { trim: false })
                .scroll((app.body_scroll, 0));
            f.render_widget(para, area);
            return;
        }
    }

    // While the body is being fetched (header-only message in store), render
    // an animated spinner instead of the static placeholder text.
    let fetching = app
        .current_message()
        .map(|m| m.maildir_path.is_none())
        .unwrap_or(false);
    if fetching {
        let line = format!("  {} fetching body…", spinner::frame());
        let para = Paragraph::new(line)
            .block(pane_block(&title, app.pane == Pane::Preview))
            .wrap(Wrap { trim: false });
        f.render_widget(para, area);
        return;
    }

    let para = Paragraph::new(app.body.as_str())
        .block(pane_block(&title, app.pane == Pane::Preview))
        .wrap(Wrap { trim: false })
        .scroll((app.body_scroll, 0));
    f.render_widget(para, area);
}

/// Map a tree-sitter capture name to an inbx ratatui-0.29 `Style`.
/// Bypasses bonsai's `DotFallbackTheme` to avoid a cross-version `Color`
/// bridge (bonsai targets ratatui 0.30, inbx is on 0.29).
#[cfg(feature = "tree-sitter")]
fn style_for_capture(capture: &str) -> ratatui::style::Style {
    use ratatui::style::{
        Color,
        Modifier,
        Style,
    };
    // Dot-fallback: try the longest prefix first.
    let mut s = capture;
    loop {
        if let Some(style) = base_style(s) {
            return style;
        }
        match s.rfind('.') {
            Some(i) => s = &s[..i],
            None => return Style::default(),
        }
    }
    fn base_style(c: &str) -> Option<Style> {
        Some(match c {
            "markup.diff.added" | "diff.plus" => Style::default().fg(Color::Green),
            "markup.diff.removed" | "diff.minus" => Style::default().fg(Color::Red),
            "markup.diff.changed" => Style::default().fg(Color::Yellow),
            "markup.heading" | "diff.header" => Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
            "comment" => Style::default().fg(Color::DarkGray),
            "string" => Style::default().fg(Color::Green),
            "keyword" => Style::default().fg(Color::Magenta),
            "function" => Style::default().fg(Color::Blue),
            "type" => Style::default().fg(Color::Yellow),
            "number" | "constant" => Style::default().fg(Color::Cyan),
            _ => return None,
        })
    }
}

/// When a grammar for the current message's `code_body` is cached, return a
/// syntax-highlighted `Text`; otherwise return `None` (caller falls back to
/// plain render).
#[cfg(feature = "tree-sitter")]
fn try_draw_highlighted_preview(app: &App) -> Option<ratatui::text::Text<'static>> {
    use hjkl_bonsai::Highlighter;

    let rendered = app.current_rendered.as_ref()?;
    let cb = rendered.code_body.as_ref()?;

    // Non-blocking cache lookup — skip if lock contended.
    let cache = app.grammar_cache.try_lock().ok()?;
    let grammar = cache.get(cb.lang)?.as_ref()?.clone();
    drop(cache);

    let mut hl = Highlighter::new(grammar).ok()?;
    let spans = hl.highlight(&cb.bytes);

    let text_str = String::from_utf8_lossy(&cb.bytes).into_owned();
    let mut lines: Vec<ratatui::text::Line<'static>> = Vec::new();
    let mut current: Vec<ratatui::text::Span<'static>> = Vec::new();

    let mut last = 0usize;
    for span in &spans {
        let range = span.byte_range.clone();
        let style = style_for_capture(span.capture());

        // Flush any un-styled bytes between last span and this one.
        if range.start > last {
            let frag = text_str[last..range.start].to_owned();
            flush_text(
                &mut lines,
                &mut current,
                frag,
                ratatui::style::Style::default(),
            );
        }
        let end = range.end.min(text_str.len());
        if range.start < end {
            let frag = text_str[range.start..end].to_owned();
            flush_text(&mut lines, &mut current, frag, style);
        }
        last = range.end;
    }
    // Remainder after last span.
    if last < text_str.len() {
        let frag = text_str[last..].to_owned();
        flush_text(
            &mut lines,
            &mut current,
            frag,
            ratatui::style::Style::default(),
        );
    }
    if !current.is_empty() {
        lines.push(ratatui::text::Line::from(current));
    }

    Some(ratatui::text::Text::from(lines))
}

/// Split `frag` on newlines, appending to `current` line and pushing completed
/// lines into `lines`.
#[cfg(feature = "tree-sitter")]
fn flush_text(
    lines: &mut Vec<ratatui::text::Line<'static>>,
    current: &mut Vec<ratatui::text::Span<'static>>,
    frag: String,
    style: ratatui::style::Style,
) {
    let mut parts = frag.split('\n');
    if let Some(first) = parts.next()
        && !first.is_empty()
    {
        current.push(ratatui::text::Span::styled(first.to_owned(), style));
    }
    for part in parts {
        lines.push(ratatui::text::Line::from(std::mem::take(current)));
        if !part.is_empty() {
            current.push(ratatui::text::Span::styled(part.to_owned(), style));
        }
    }
}

fn draw_status(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    // Prepend read-receipt indicator when applicable.
    let receipt_hint;
    let message = if app.pane == Pane::Preview && app.current_receipt.is_some() {
        receipt_hint = format!(
            "[receipt requested — Y to send / N to decline]  {}",
            app.status
        );
        receipt_hint.as_str()
    } else {
        app.status.as_str()
    };
    let ctx = StatusCtx {
        mode: app.mode(),
        pane: app.pane,
        account: app.account.name.as_str(),
        folder: app.current_folder().map(|f| f.name.as_str()),
        unread: app.unread_in_current_folder(),
        last_sync_unix: selected_folder_last_sync(&app.folders, app.folder_state.selected()),
        now_unix: now,
        message,
        busy: app.busy,
    };
    let text = format_status_line(&ctx);
    let t = theme();
    let para =
        Paragraph::new(text).style(Style::default().bg(rgb(&t.status_bg)).fg(rgb(&t.status_fg)));
    f.render_widget(para, area);
}

/// Inputs to [`format_status_line`]. Bundled into a struct so the helper
/// stays pure and unit-testable without spinning up a real `App`.
pub(super) struct StatusCtx<'a> {
    pub(super) mode: Mode,
    pub(super) pane: Pane,
    pub(super) account: &'a str,
    pub(super) folder: Option<&'a str>,
    pub(super) unread: usize,
    pub(super) last_sync_unix: Option<i64>,
    pub(super) now_unix: i64,
    pub(super) message: &'a str,
    /// When true, prefix the message with an animated spinner glyph.
    pub(super) busy: bool,
}

/// Build the persistent status-line string. Format is
/// ` -- MODE --  acct · folder (N unread) · [pane] · synced 12s ago  message`.
/// Pure: identical inputs always produce identical output.
pub(super) fn format_status_line(ctx: &StatusCtx<'_>) -> String {
    let pane = match ctx.pane {
        Pane::Folders => "folders",
        Pane::Messages => "messages",
        Pane::Preview => "preview",
    };
    let folder = ctx.folder.unwrap_or("(no folder)");
    let unread = if ctx.unread == 0 {
        String::new()
    } else {
        format!(" ({} unread)", ctx.unread)
    };
    let sync = match ctx.last_sync_unix {
        None => "never synced".to_string(),
        Some(t) => {
            let delta = (ctx.now_unix - t).max(0);
            format!("synced {} ago", format_age_short(delta))
        }
    };
    let trailing = if ctx.message.is_empty() {
        String::new()
    } else if ctx.busy {
        format!("  {} {}", spinner::frame(), ctx.message)
    } else {
        format!("  {}", ctx.message)
    };
    format!(
        " -- {mode} --  {acct} · {folder}{unread} · [{pane}] · {sync}{trailing}",
        mode = ctx.mode.label(),
        acct = ctx.account,
    )
}

/// Compact relative-age formatter for the sync indicator. Returns
/// `Ns` under a minute, `Nm` under an hour, `Nh` under a day, else
/// `Nd`. Negative deltas (clock skew) clamp to `0s`.
fn format_age_short(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 60 {
        format!("{s}s")
    } else if s < 3_600 {
        format!("{}m", s / 60)
    } else if s < 86_400 {
        format!("{}h", s / 3_600)
    } else {
        format!("{}d", s / 86_400)
    }
}

fn draw_composer(f: &mut ratatui::Frame, composer: &Composer, status: &str, area: Rect) {
    f.render_widget(Clear, area);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // subject
            Constraint::Length(3), // to
            Constraint::Length(3), // cc
            Constraint::Length(3), // bcc
            Constraint::Min(5),    // body
        ])
        .split(area);

    let fields = [
        (ComposerField::Subject, "subject", layout[0]),
        (ComposerField::To, "to", layout[1]),
        (ComposerField::Cc, "cc", layout[2]),
        (ComposerField::Bcc, "bcc", layout[3]),
    ];
    for (field, label, area) in fields {
        let focused = composer.focus == field;
        draw_field(
            f,
            label,
            composer_field_text(composer, field),
            focused,
            area,
        );
        if focused {
            place_cursor(f, composer, field, area);
        }
    }

    let pgp_label = match (composer.pgp.sign, composer.pgp.encrypt) {
        (true, true) => " [sign+encrypt]",
        (true, false) => " [sign]",
        (false, true) => " [encrypt]",
        (false, false) => "",
    };
    let keys = format!(
        "body — Tab field · Ctrl-S send · Ctrl-D draft · Ctrl-Q discard · Ctrl-G s/e pgp{pgp_label}"
    );
    // The status first: a title is cut off on the right, and this is where a
    // refused send says why.
    let body_title = if status.is_empty() {
        keys
    } else {
        format!("{status} · {keys}")
    };
    let body_para = Paragraph::new(composer.body_text())
        .block(pane_block(
            &body_title,
            composer.focus == ComposerField::Body,
        ))
        .wrap(Wrap { trim: false });
    f.render_widget(body_para, layout[4]);
    if composer.focus == ComposerField::Body {
        place_cursor(f, composer, ComposerField::Body, layout[4]);
    }
}

fn place_cursor(f: &mut ratatui::Frame, composer: &Composer, field: ComposerField, area: Rect) {
    let (row, col) = match field {
        ComposerField::Body => composer.body.cursor(),
        header => composer.header_cursor(header),
    };
    // Account for the surrounding border (1px) on every side.
    let inner_w = area.width.saturating_sub(2);
    let inner_h = area.height.saturating_sub(2);
    if inner_w == 0 || inner_h == 0 {
        return;
    }
    let row = row.min(inner_h as usize - 1);
    let col = col.min(inner_w as usize - 1);
    f.set_cursor_position((area.x + 1 + col as u16, area.y + 1 + row as u16));
}

fn composer_field_text(c: &Composer, f: ComposerField) -> String {
    match f {
        ComposerField::Subject => c.subject(),
        ComposerField::To => c.to(),
        ComposerField::Cc => c.cc(),
        ComposerField::Bcc => c.bcc(),
        ComposerField::Body => c.body_text(),
    }
}

fn draw_field(f: &mut ratatui::Frame, label: &str, value: String, focused: bool, area: Rect) {
    let para = Paragraph::new(value)
        .block(pane_block(label, focused))
        .wrap(Wrap { trim: false });
    f.render_widget(para, area);
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        format!("{s:<n$}")
    } else {
        let cut: String = s.chars().take(n.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

pub(super) fn render_path(path: &str) -> String {
    let raw = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => return format!("(unable to read {path}: {e})"),
    };
    let auth = inbx_render::auth::evaluate(&raw);
    let auth_line = format!(
        "[spf={:?} dkim={:?} dmarc={:?}]",
        auth.auth.spf, auth.auth.dkim, auth.auth.dmarc
    );
    let security = inbx_render::pgp::detect(&raw);
    let security_line = match security.label {
        Some(l) => format!("[{l}]\n"),
        None => String::new(),
    };
    let mut warnings: Vec<&str> = Vec::new();
    if auth.phishing.reply_to_mismatch {
        warnings.push("reply-to mismatch");
    }
    if auth.phishing.display_name_email {
        warnings.push("display name has @");
    }
    if auth.phishing.lookalike_from {
        warnings.push("lookalike domain");
    }
    let warn_line = if warnings.is_empty() {
        String::new()
    } else {
        format!("[!! {}]\n", warnings.join("; "))
    };
    match inbx_render::render_message(&raw, inbx_render::RemotePolicy::Block) {
        Ok(r) => {
            let banner = if r.blocked_remote > 0 || !r.trackers.is_empty() {
                format!(
                    "[remote content blocked: {} url(s); trackers: {}]\n",
                    r.blocked_remote,
                    r.trackers.len()
                )
            } else {
                String::new()
            };
            format!(
                "{auth_line}\n{security_line}{warn_line}{banner}\n{}",
                r.plain
            )
        }
        Err(e) => format!(
            "{auth_line}\n{security_line}{warn_line}(render error: {e})\n\n{}",
            String::from_utf8_lossy(&raw)
        ),
    }
}

fn draw_outbox(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(ob) = app.outbox.as_ref() else {
        return;
    };
    let height = (ob.entries.len() as u16 + 4).min(area.height).max(6);
    let width = 80u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let header = Paragraph::new(format!("{} queued", ob.entries.len())).block(pane_block(
        "outbox (D drain all · d drain one · x delete · j/k · Esc)",
        true,
    ));
    f.render_widget(header, layout[0]);

    let items: Vec<ListItem> = ob
        .entries
        .iter()
        .map(|r| {
            let err = r
                .last_error
                .as_deref()
                .map(|s| truncate(s, 32))
                .unwrap_or_else(|| truncate("", 32));
            let line = format!(
                "id={:<5} att={:<3} q={:<11} err={}",
                r.id, r.attempts, r.enqueued_unix, err
            );
            ListItem::new(line)
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("entries", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut ob.state.clone());
}

fn draw_search(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(s) = app.search.as_ref() else {
        return;
    };
    let height = (s.results.len() as u16 + 5).min(area.height).max(8);
    let width = 80u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let counter = if s.results.is_empty() {
        String::new()
    } else {
        let cur = s.state.selected().map(|i| i + 1).unwrap_or(0);
        format!("  [{cur}/{}]", s.results.len())
    };
    let query_para = Paragraph::new(format!("/{}{counter}", s.query))
        .block(pane_block("search (Enter run/jump · j/k · Esc)", true));
    f.render_widget(query_para, layout[0]);

    let items: Vec<ListItem> = s
        .results
        .iter()
        .map(|m| {
            let from = m.from_addr.clone().unwrap_or_default();
            let subj = m.subject.clone().unwrap_or_default();
            let line = format!(
                "{}  {}  {}",
                truncate(&m.folder, 14),
                truncate(&from, 18),
                truncate(&subj, 40)
            );
            ListItem::new(line)
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("results", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut s.state.clone());
}

fn draw_thread(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(t) = app.thread.as_ref() else {
        return;
    };
    let height = (t.messages.len() as u16 + 4).min(area.height).max(6);
    let width = 90u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let header = Paragraph::new(format!("{} message(s) in thread", t.messages.len()))
        .block(pane_block("thread (Enter jump · j/k · Esc)", true));
    f.render_widget(header, layout[0]);

    let items: Vec<ListItem> = t
        .messages
        .iter()
        .map(|m| {
            let date = m
                .date_unix
                .map(format_date_utc)
                .unwrap_or_else(|| "          ".into());
            let from = m.from_addr.clone().unwrap_or_default();
            let subj = m.subject.clone().unwrap_or_default();
            let line = format!("{}  {}  {}", date, truncate(&from, 20), truncate(&subj, 44));
            ListItem::new(line)
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("messages", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut t.state.clone());
}

/// Format a unix timestamp as `YYYY-MM-DD` in UTC. Uses Howard Hinnant's
/// civil-from-days algorithm to avoid pulling in chrono/time for a single
/// call site.
fn format_date_utc(unix: i64) -> String {
    let days = unix.div_euclid(86_400);
    // Shift epoch to 0000-03-01.
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}")
}

fn draw_account_picker(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(picker) = app.account_picker.as_ref() else {
        return;
    };
    let height = (picker.accounts.len() as u16 + 4).min(area.height).max(6);
    let width = 60u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let header = Paragraph::new(format!("current: {}", app.account.name))
        .block(pane_block("switch account (Enter pick · j/k · Esc)", true));
    f.render_widget(header, layout[0]);

    let items: Vec<ListItem> = picker
        .accounts
        .iter()
        .map(|a| {
            let marker = if a.name == app.account.name { "*" } else { " " };
            ListItem::new(format!("{marker} {}  <{}>", a.name, a.email))
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("accounts", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut picker.state.clone());
}

fn draw_contacts(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(state) = app.contacts.as_ref() else {
        return;
    };
    let filtered = app.contacts_filtered();
    let height = (filtered.len() as u16 + 4).min(area.height).max(6);
    let width = 70u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let filter_para = Paragraph::new(format!("/{}", state.filter)).block(pane_block(
        "contacts (Esc cancel · Enter compose · j/k)",
        true,
    ));
    f.render_widget(filter_para, layout[0]);

    let items: Vec<ListItem> = filtered
        .iter()
        .map(|c| {
            let name = c.name.as_deref().unwrap_or("");
            let line = if name.is_empty() {
                c.email.clone()
            } else {
                format!("{}  <{}>", truncate(name, 28), c.email)
            };
            ListItem::new(line)
        })
        .collect();
    let list = List::new(items)
        .block(pane_block("entries", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut state.state.clone());
}

fn draw_ical(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(state) = app.ical.as_ref() else {
        return;
    };
    let lines = [
        format!("summary:   {}", state.summary),
        format!("start:     {}", state.start),
        format!("end:       {}", state.end),
        format!("location:  {}", state.location),
        format!("organizer: {}", state.organizer),
        String::new(),
        "a accept · t tentative · d decline · Esc cancel".to_string(),
    ];
    let height = (lines.len() as u16 + 2).min(area.height).max(6);
    let width = 76u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let para = Paragraph::new(lines.join("\n"))
        .block(pane_block("calendar invite", true))
        .wrap(Wrap { trim: false });
    f.render_widget(para, popup);
}

fn draw_move_picker(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(picker) = app.move_picker.as_ref() else {
        return;
    };
    let targets = app.picker_targets();
    let height = (targets.len() as u16 + 4).min(area.height).max(6);
    let width = 60u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);

    let title = match picker.mode {
        MovePickerMode::Move => "move to (Esc cancel · Enter pick)",
        MovePickerMode::Copy => "copy to (Esc cancel · Enter pick)",
    };
    let filter_para = Paragraph::new(format!("/{}", picker.filter)).block(pane_block(title, true));
    f.render_widget(filter_para, layout[0]);

    let items: Vec<ListItem> = targets
        .iter()
        .map(|name| ListItem::new(name.clone()))
        .collect();
    let list = List::new(items)
        .block(pane_block("folders", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut picker.state.clone());
}

fn draw_folder_crud(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(crud) = app.folder_crud.as_ref() else {
        return;
    };
    let height = 7u16.min(area.height);
    let width = 40u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let actions = vec![
        ListItem::new("  c  Create new folder"),
        ListItem::new("  r  Rename current folder"),
        ListItem::new("  d  Delete current folder"),
    ];
    let list = List::new(actions)
        .block(pane_block("folder (c/r/d · Esc cancel)", true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, popup, &mut crud.state.clone());
}

fn draw_folder_crud_prompt(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(prompt) = app.folder_crud_prompt.as_ref() else {
        return;
    };
    let (title, value) = match prompt {
        FolderCrudPrompt::Create(name) => ("create folder", name.as_str()),
        FolderCrudPrompt::Rename(_, new_name) => ("rename folder (new name)", new_name.as_str()),
        FolderCrudPrompt::Delete(name, _) => ("delete folder — press y to confirm", name.as_str()),
    };
    let height = 3u16.min(area.height);
    let width = 60u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let display = if matches!(prompt, FolderCrudPrompt::Delete(_, _)) {
        value.to_string()
    } else {
        format!("{value}_")
    };
    let para = Paragraph::new(display).block(pane_block(title, true));
    f.render_widget(para, popup);
}

fn draw_active_picker(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(ap) = app.active_picker.as_ref() else {
        return;
    };
    let (picker, title) = match ap {
        ActivePicker::Folder(p, _) => (p, "folder picker (Enter pick · Esc cancel)"),
        ActivePicker::Account(p, _) => (p, "account switcher (Enter pick · Esc cancel)"),
        ActivePicker::Message(p, _) => (p, "message jump (Enter jump · Esc cancel)"),
        ActivePicker::Attachment(p, _, _) => (p, "attachments (Enter save · Esc cancel)"),
        ActivePicker::Sieve(p, _) => (p, "sieve scripts (Enter edit · Esc cancel)"),
        ActivePicker::Template(p, _) => (p, "templates (Enter open · Esc cancel)"),
    };
    let entries = picker.visible_entries();
    let height = (entries.len() as u16 + 5).min(area.height).max(8);
    let width = 80u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(1)])
        .split(popup);
    let query_para = Paragraph::new(picker.query.text()).block(pane_block(title, true));
    f.render_widget(query_para, layout[0]);
    let mut list_state = ratatui::widgets::ListState::default();
    if !entries.is_empty() {
        list_state.select(Some(picker.selected));
    }
    let items: Vec<ListItem> = entries
        .into_iter()
        .map(|(label, _)| ListItem::new(label))
        .collect();
    let count_title = format!("{}/{}", picker.matched(), picker.total());
    let list = List::new(items)
        .block(pane_block(&count_title, true))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("> ");
    f.render_stateful_widget(list, layout[1], &mut list_state);
}

fn draw_active_wizard(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(wizard) = app.active_wizard.as_ref() else {
        return;
    };
    let n = wizard.form.fields.len();
    // Each field row = 3 lines (bordered), plus 2 for outer border.
    let height = ((n as u16 * 3) + 2).min(area.height).max(14);
    let width = 70u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);

    // Outer block.
    let title = "new account wizard (<Space>s save · Esc cancel)";
    let block = pane_block(title, true);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    // Each field gets a 3-line row (border + 1 content + border).
    let constraints: Vec<Constraint> = wizard
        .form
        .fields
        .iter()
        .map(|_| Constraint::Length(3))
        .collect();
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints(constraints)
        .split(inner);

    let focused_idx = wizard.form.focused();
    let in_insert = wizard.form.mode == FormMode::Insert;

    for (i, field) in wizard.form.fields.iter().enumerate() {
        let Some(&row_area) = rows.get(i) else {
            break;
        };
        let is_focused = i == focused_idx;
        match field {
            FormField::SingleLineText(tf) => {
                let text = tf.text();
                let label = &tf.meta.label;
                let required_star = if tf.meta.required { "*" } else { " " };
                let display = format!("{required_star}{label}: {text}");
                let style = if is_focused {
                    Style::default().add_modifier(Modifier::REVERSED)
                } else {
                    Style::default()
                };
                let para = Paragraph::new(display)
                    .block(Block::default().borders(Borders::ALL))
                    .style(style);
                f.render_widget(para, row_area);

                // Place cursor when this field is focused and in insert mode.
                if is_focused && in_insert {
                    let (_, col) = tf.cursor();
                    let prefix_len = required_star.len() + label.len() + 2; // ": "
                    let cursor_col = (prefix_len + col) as u16;
                    let inner_w = row_area.width.saturating_sub(2);
                    if cursor_col < inner_w {
                        f.set_cursor_position((row_area.x + 1 + cursor_col, row_area.y + 1));
                    }
                }
            }
            _ => {
                // Other field types are not used in this wizard.
            }
        }
    }
}

/// Draw the Sieve-edit wizard overlay.
fn draw_sieve_wizard(f: &mut ratatui::Frame, app: &App, area: Rect) {
    let Some(wizard) = app.active_sieve_wizard.as_ref() else {
        return;
    };
    // Name field: 3 lines. Body field: 12 lines. Total content ~15 + 2 border.
    let height = 17u16.min(area.height).max(10);
    let width = 80u16.min(area.width);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let popup = Rect {
        x,
        y,
        width,
        height,
    };
    f.render_widget(Clear, popup);

    let title = "sieve editor (<Space>s save · Esc cancel)";
    let block = pane_block(title, true);
    let inner = block.inner(popup);
    f.render_widget(block, popup);

    let focused_idx = wizard.form.focused();
    let in_insert = wizard.form.mode == FormMode::Insert;

    // Name: 3 lines; Body: remaining.
    let layout = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(3)])
        .split(inner);

    for (i, field) in wizard.form.fields.iter().enumerate() {
        let Some(&row_area) = layout.get(i) else {
            break;
        };
        let is_focused = i == focused_idx;
        match field {
            FormField::SingleLineText(tf) | FormField::MultiLineText(tf) => {
                let text = tf.text();
                let label = &tf.meta.label;
                let required_star = if tf.meta.required { "*" } else { " " };
                let display = format!("{required_star}{label}: {text}");
                let style = if is_focused {
                    Style::default().add_modifier(Modifier::REVERSED)
                } else {
                    Style::default()
                };
                let para = Paragraph::new(display)
                    .block(Block::default().borders(Borders::ALL))
                    .style(style)
                    .wrap(Wrap { trim: false });
                f.render_widget(para, row_area);

                if is_focused && in_insert {
                    let (row, col) = tf.cursor();
                    let prefix_len = required_star.len() + label.len() + 2;
                    if i == 0 {
                        // Single-line: cursor on row 0 only.
                        let cursor_col = (prefix_len + col) as u16;
                        let inner_w = row_area.width.saturating_sub(2);
                        if cursor_col < inner_w {
                            f.set_cursor_position((row_area.x + 1 + cursor_col, row_area.y + 1));
                        }
                    } else {
                        // Multi-line: account for wrapped prefix on first row.
                        let cursor_row = row_area.y + 1 + row as u16;
                        let cursor_col = if row == 0 {
                            (prefix_len + col) as u16
                        } else {
                            col as u16
                        };
                        let inner_w = row_area.width.saturating_sub(2);
                        let inner_h = row_area.height.saturating_sub(2);
                        if cursor_col < inner_w && cursor_row < row_area.y + 1 + inner_h {
                            f.set_cursor_position((row_area.x + 1 + cursor_col, cursor_row));
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_composer_status_shows_on_a_narrow_terminal() {
        let mut composer = Composer::new_blank(inbx_composer::Identity {
            email: "me@example.com".into(),
            name: None,
            signature: None,
        });
        composer.pgp = inbx_composer::PgpFlags {
            sign: true,
            encrypt: true,
        };
        let status = "pgp encrypt: no key for bob@example.com";
        let backend = ratatui::backend::TestBackend::new(80, 24);
        let mut terminal = ratatui::Terminal::new(backend).unwrap();
        terminal
            .draw(|f| {
                let area = f.area();
                draw_composer(f, &composer, status, area);
            })
            .unwrap();
        let screen: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|cell| cell.symbol())
            .collect();
        assert!(screen.contains(status), "{screen}");
    }

    fn ctx() -> StatusCtx<'static> {
        StatusCtx {
            mode: Mode::Normal,
            pane: Pane::Messages,
            account: "work",
            folder: Some("INBOX"),
            unread: 0,
            last_sync_unix: None,
            now_unix: 1_000,
            message: "",
            busy: false,
        }
    }

    #[test]
    fn status_line_normal_mode_no_sync_no_unread() {
        let s = format_status_line(&ctx());
        // Mode label, account, folder, pane, never-synced sentinel.
        assert!(s.contains("-- NORMAL --"), "{s}");
        assert!(s.contains("work · INBOX"), "{s}");
        assert!(s.contains("[messages]"), "{s}");
        assert!(s.contains("never synced"), "{s}");
        // No unread bracket when unread == 0.
        assert!(!s.contains("unread"), "{s}");
    }

    #[test]
    fn status_line_shows_unread_when_nonzero() {
        let mut c = ctx();
        c.unread = 7;
        let s = format_status_line(&c);
        assert!(s.contains("(7 unread)"), "{s}");
    }

    #[test]
    fn status_line_renders_each_mode() {
        let mut c = ctx();
        c.mode = Mode::Insert;
        assert!(format_status_line(&c).contains("-- INSERT --"));
        c.mode = Mode::Search;
        assert!(format_status_line(&c).contains("-- SEARCH --"));
        c.mode = Mode::Visual;
        assert!(format_status_line(&c).contains("-- VISUAL --"));
    }

    #[test]
    fn status_wiring_uses_selected_folder_timestamp() {
        let folders = [
            inbx_store::FolderRow {
                name: "INBOX".into(),
                delim: None,
                special_use: None,
                attrs: None,
                uidvalidity: None,
                uidnext: None,
                delta_link: None,
                last_sync_unix: Some(990),
            },
            inbx_store::FolderRow {
                name: "Archive".into(),
                delim: None,
                special_use: None,
                attrs: None,
                uidvalidity: None,
                uidnext: None,
                delta_link: None,
                last_sync_unix: Some(880),
            },
        ];
        let mut c = ctx();
        let selected = selected_folder_last_sync(&folders, Some(0));
        assert_eq!(selected, Some(990));
        c.last_sync_unix = selected;
        assert!(format_status_line(&c).contains("synced 10s ago"));

        let selected = selected_folder_last_sync(&folders, Some(1));
        assert_eq!(selected, Some(880));
        c.last_sync_unix = selected;
        assert!(format_status_line(&c).contains("synced 2m ago"));
    }

    #[test]
    fn status_line_sync_age_seconds() {
        let mut c = ctx();
        c.last_sync_unix = Some(990);
        c.now_unix = 1_000;
        assert!(format_status_line(&c).contains("synced 10s ago"));
    }

    #[test]
    fn status_line_sync_age_minutes() {
        let mut c = ctx();
        c.last_sync_unix = Some(0);
        c.now_unix = 125; // 2m 5s
        assert!(format_status_line(&c).contains("synced 2m ago"));
    }

    #[test]
    fn status_line_sync_age_hours_and_days() {
        let mut c = ctx();
        c.last_sync_unix = Some(0);
        c.now_unix = 7_200; // 2h
        assert!(format_status_line(&c).contains("synced 2h ago"));
        c.now_unix = 200_000; // > 2 days
        assert!(format_status_line(&c).contains("synced 2d ago"));
    }

    #[test]
    fn status_line_clamps_negative_clock_skew_to_zero() {
        // System clock jumps backwards: report 0s rather than panicking
        // or printing a negative number.
        let mut c = ctx();
        c.last_sync_unix = Some(2_000);
        c.now_unix = 1_000;
        assert!(format_status_line(&c).contains("synced 0s ago"));
    }

    #[test]
    fn status_line_appends_transient_message() {
        let mut c = ctx();
        c.message = "moved uid 42 → Trash";
        let s = format_status_line(&c);
        assert!(s.ends_with("moved uid 42 → Trash"), "{s}");
    }

    #[test]
    fn status_line_no_folder_fallback() {
        let mut c = ctx();
        c.folder = None;
        let s = format_status_line(&c);
        assert!(s.contains("(no folder)"), "{s}");
    }

    #[test]
    fn status_line_pane_label_tracks_focus() {
        let mut c = ctx();
        c.pane = Pane::Folders;
        assert!(format_status_line(&c).contains("[folders]"));
        c.pane = Pane::Preview;
        assert!(format_status_line(&c).contains("[preview]"));
    }
}
