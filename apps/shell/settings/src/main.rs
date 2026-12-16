//! entropy-settings: Entropy_OS Settings, a terminal app.
//!
//! Laid out like chat_killer and text_killer (docs/style-guide.md): a top bar,
//! a numbered sidebar of categories, the page, a status line of [fields] and
//! a prompt line with the keys. Edits stay local until ^S applies them; the
//! dock and the step menu pick the changes up by themselves.
//!
//!   entropy-settings [--page ID]     ID: appearance, dock, menu, workspaces, …

mod pages;

use std::{collections::BTreeMap, io, time::Duration};

use crossterm::{
    event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers},
    execute,
    terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use entropy_shell::{
    Palette, Rgb, ShellConfig,
    config::SETTINGS_PAGES,
    desktop::{self, App as DesktopApp},
    palette::{self, THEMES},
};
use pages::{Ctx, Field, Row};
use ratatui::{
    Frame, Terminal,
    backend::CrosstermBackend,
    layout::{Constraint, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, Clear, Paragraph},
};

fn c(rgb: Rgb) -> Color {
    Color::Rgb(rgb.0, rgb.1, rgb.2)
}

#[derive(PartialEq)]
enum Focus {
    Side,
    Main,
}

enum Mode {
    Normal,
    /// Choosing something to add: candidates, filter text, selection, and where it goes.
    Picker { items: Vec<(String, String)>, filter: String, sel: usize, target: Target },
    /// Typing a workspace name; `index` is the one being renamed, or None for a new one.
    Rename { index: Option<usize>, buf: String },
    ConfirmQuit,
    Help,
}

#[derive(Clone, Copy)]
enum Target {
    DockSide(usize),
    DockLong(usize),
    MenuItems,
    Favorites,
    Wallpaper,
}

struct App {
    cfg: ShellConfig,
    saved: ShellConfig,
    apps: BTreeMap<String, DesktopApp>,
    browser: Option<String>,
    browser_saved: Option<String>,
    pal: Palette,
    page: usize,
    focus: Focus,
    sel: usize,
    mode: Mode,
    msg: String,
    quit: bool,
}

fn current_browser() -> Option<String> {
    let out = std::process::Command::new("xdg-settings")
        .args(["get", "default-web-browser"])
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if id.is_empty() { desktop::default_for("x-scheme-handler/https").map(|a| a.id) } else { Some(id) }
}

impl App {
    fn page_id(&self) -> &'static str {
        SETTINGS_PAGES[self.page].0
    }

    fn rows(&self) -> Vec<Row> {
        let ctx = Ctx { cfg: &self.cfg, apps: &self.apps, browser: self.browser.as_deref() };
        match self.page_id() {
            "dock" => pages::dock(&ctx),
            "menu" => pages::menu(&ctx),
            "appearance" => pages::appearance(&ctx),
            "keyboard" => pages::keyboard(&ctx),
            "workspaces" => pages::workspaces(&ctx),
            "default-apps" => pages::default_apps(&ctx),
            "about" => pages::about(),
            _ => pages::unbuilt(SETTINGS_PAGES[self.page].1),
        }
    }

    fn dirty(&self) -> bool {
        self.cfg != self.saved || self.browser != self.browser_saved
    }

    fn selectable(&self) -> Vec<usize> {
        self.rows().iter().enumerate().filter(|(_, r)| r.selectable()).map(|(i, _)| i).collect()
    }

    fn go_page(&mut self, p: usize) {
        if p < SETTINGS_PAGES.len() {
            self.page = p;
            self.sel = self.selectable().first().copied().unwrap_or(0);
        }
    }

    fn move_sel(&mut self, down: bool) {
        let s = self.selectable();
        if s.is_empty() {
            return;
        }
        let pos = s.iter().position(|&i| i == self.sel).unwrap_or(0);
        let next = if down { (pos + 1).min(s.len() - 1) } else { pos.saturating_sub(1) };
        self.sel = s[next];
    }

    /// Keeps the selection on the same list entry after the rows are rebuilt.
    fn select_field(&mut self, f: &Field) {
        if let Some(i) = self.rows().iter().position(|r| r.field() == Some(f)) {
            self.sel = i;
        } else {
            let s = self.selectable();
            self.sel = s.iter().copied().filter(|&i| i <= self.sel).last().or(s.first().copied()).unwrap_or(0);
        }
    }

    fn current(&self) -> Option<Row> {
        self.rows().get(self.sel).cloned()
    }

    fn save(&mut self) {
        let mut notes = Vec::new();
        if let Err(e) = self.cfg.save() {
            self.msg = format!("Could not save: {e}");
            return;
        }
        let a = &self.cfg.appearance;
        let theme_changed = a.theme != self.saved.appearance.theme;
        if (theme_changed || a.bright != self.saved.appearance.bright || !palette::user_path().exists())
            && let Some(t) = palette::theme(&a.theme)
        {
            let pal = t.palette(a.bright);
            if let Err(e) = entropy_shell::config::write_atomic(&palette::user_path(), &pal.to_toml(&t.label(a.bright))) {
                notes.push(format!("theme not written: {e}"));
            }
            self.pal = pal;
        }
        if theme_changed && let Err(e) = entropy_shell::icons::follow_theme(&a.theme) {
            notes.push(format!("icons not switched: {e}"));
        }
        // Recolor running apps that follow the desktop theme (style guide §5).
        for app in &self.cfg.appearance.apply_to {
            let _ = std::process::Command::new("pkill")
                .args(["-USR1", "-x", app])
                .stderr(std::process::Stdio::null())
                .status();
        }
        if self.browser != self.browser_saved
            && let Some(id) = &self.browser
        {
            let ok = std::process::Command::new("xdg-settings")
                .args(["set", "default-web-browser", id])
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                for mime in ["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml"] {
                    let _ = std::process::Command::new("xdg-mime").args(["default", id, mime]).status();
                }
            }
            self.browser_saved = self.browser.clone();
        }
        if self.cfg.keyboard != self.saved.keyboard {
            // Show or remove the keyboard button now (entropy-keyboard --sync).
            let _ = std::process::Command::new("entropy-keyboard")
                .arg("--sync")
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        self.saved = self.cfg.clone();
        self.msg = if notes.is_empty() { "Applied.".into() } else { format!("Applied; {}", notes.join("; ")) };
    }

    fn add(&mut self) {
        let row = self.current();
        let field = row.as_ref().and_then(|r| r.field().cloned());
        let (page, target) = match (self.page_id(), &field) {
            ("dock", Some(Field::DockItem(true, i))) => ("dock", Target::DockSide(i + 1)),
            ("dock", Some(Field::DockItem(false, i))) => ("dock", Target::DockLong(i + 1)),
            ("dock", _) => ("dock", Target::DockLong(self.cfg.dock.blocks.len())),
            ("menu", Some(Field::Favorite(_))) => ("favorites", Target::Favorites),
            ("menu", _) => ("menu", Target::MenuItems),
            ("appearance", Some(Field::Wallpaper)) => return self.choose_wallpaper(),
            ("workspaces", _) => {
                if self.cfg.workspaces.names.len() < 9 {
                    self.mode = Mode::Rename { index: None, buf: String::new() };
                }
                return;
            }
            _ => return,
        };
        let ctx = Ctx { cfg: &self.cfg, apps: &self.apps, browser: None };
        let items = pages::add_candidates(&ctx, page);
        self.mode = Mode::Picker { items, filter: String::new(), sel: 0, target };
    }

    fn choose_wallpaper(&mut self) {
        let items = pages::wallpaper_candidates();
        let sel = items.iter().position(|i| i.0 == self.cfg.desktop.wallpaper).unwrap_or(0);
        self.mode = Mode::Picker { items, filter: String::new(), sel, target: Target::Wallpaper };
    }

    fn picked(&mut self, id: String, target: Target) {
        match target {
            Target::Wallpaper => self.cfg.desktop.wallpaper = id,
            Target::DockSide(at) => self.cfg.dock.side.insert(at.min(self.cfg.dock.side.len()), id),
            Target::DockLong(at) => self.cfg.dock.blocks.insert(at.min(self.cfg.dock.blocks.len()), id),
            Target::MenuItems => self.cfg.toggle_menu_item(&id),
            Target::Favorites => self.cfg.favorites.apps.push(id),
        }
    }

    fn key(&mut self, k: KeyEvent) {
        let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
        let shift = k.modifiers.contains(KeyModifiers::SHIFT);
        self.msg.clear();
        match &mut self.mode {
            Mode::Help => {
                self.mode = Mode::Normal;
                return;
            }
            Mode::ConfirmQuit => {
                match k.code {
                    KeyCode::Char('s') => {
                        self.save();
                        self.quit = true;
                    }
                    KeyCode::Char('d') => self.quit = true,
                    _ => self.mode = Mode::Normal,
                }
                return;
            }
            Mode::Picker { items, filter, sel, target } => {
                let shown: Vec<(String, String)> = items
                    .iter()
                    .filter(|(id, l)| {
                        let f = filter.to_lowercase();
                        l.to_lowercase().contains(&f) || id.to_lowercase().contains(&f)
                    })
                    .cloned()
                    .collect();
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Up => *sel = sel.saturating_sub(1),
                    KeyCode::Down => *sel = (*sel + 1).min(shown.len().saturating_sub(1)),
                    KeyCode::Backspace => {
                        filter.pop();
                        *sel = 0;
                    }
                    KeyCode::Enter => {
                        let target = *target;
                        if let Some((id, _)) = shown.get(*sel).cloned() {
                            self.mode = Mode::Normal;
                            self.picked(id, target);
                        } else if matches!(target, Target::Wallpaper) && !filter.trim().is_empty() {
                            // Nothing matched: take what was typed as a path.
                            let path = filter.trim().to_string();
                            self.mode = Mode::Normal;
                            if pages::wallpaper_path_ok(&path) {
                                self.picked(path, target);
                            } else {
                                self.msg = format!("No image at {path}");
                            }
                        }
                    }
                    KeyCode::Char(ch) if !ctrl => {
                        filter.push(ch);
                        *sel = 0;
                    }
                    _ => {}
                }
                return;
            }
            Mode::Rename { index, buf } => {
                match k.code {
                    KeyCode::Esc => self.mode = Mode::Normal,
                    KeyCode::Backspace => {
                        buf.pop();
                    }
                    KeyCode::Enter => {
                        let name = buf.trim().to_string();
                        let index = *index;
                        self.mode = Mode::Normal;
                        if !name.is_empty() {
                            match index {
                                Some(i) => self.cfg.workspaces.names[i] = name,
                                None => self.cfg.workspaces.names.push(name),
                            }
                        }
                    }
                    KeyCode::Char(ch) if !ctrl && buf.chars().count() < 24 => buf.push(ch),
                    _ => {}
                }
                return;
            }
            Mode::Normal => {}
        }

        // Keys that work everywhere.
        match k.code {
            KeyCode::Char('q') if ctrl => return self.request_quit(),
            KeyCode::Char('s') if ctrl => return self.save(),
            KeyCode::F(1) | KeyCode::Char('?') => {
                self.mode = Mode::Help;
                return;
            }
            KeyCode::Char(d @ '1'..='9') if !ctrl => {
                self.go_page(d as usize - '1' as usize);
                return;
            }
            _ => {}
        }

        if self.focus == Focus::Side {
            match k.code {
                KeyCode::Up | KeyCode::Char('k') => self.go_page(self.page.saturating_sub(1)),
                KeyCode::Down | KeyCode::Char('j') => self.go_page(self.page + 1),
                KeyCode::Enter | KeyCode::Right | KeyCode::Char('l') | KeyCode::Tab => {
                    if !self.selectable().is_empty() {
                        self.focus = Focus::Main;
                    }
                }
                KeyCode::Esc | KeyCode::Char('q') => self.request_quit(),
                _ => {}
            }
            return;
        }

        let row = self.current();
        let field = row.as_ref().and_then(|r| r.field().cloned());
        match k.code {
            KeyCode::Esc | KeyCode::Tab | KeyCode::BackTab => self.focus = Focus::Side,
            KeyCode::Up | KeyCode::Char('K') if shift || k.code == KeyCode::Char('K') => self.shift(field, -1),
            KeyCode::Down | KeyCode::Char('J') if shift || k.code == KeyCode::Char('J') => self.shift(field, 1),
            KeyCode::Up | KeyCode::Char('k') => self.move_sel(false),
            KeyCode::Down | KeyCode::Char('j') => self.move_sel(true),
            KeyCode::Left | KeyCode::Char('h') | KeyCode::Right | KeyCode::Char('l') => {
                if let Some(f) = &field {
                    let dir = if matches!(k.code, KeyCode::Left | KeyCode::Char('h')) { -1 } else { 1 };
                    pages::cycle(&mut self.cfg, f, dir);
                    self.select_field(f);
                }
            }
            KeyCode::Enter | KeyCode::Char(' ') => match (&row, &field) {
                (Some(Row::Theme { idx, .. }), _) => self.cfg.appearance.theme = THEMES[*idx].id.to_string(),
                (_, Some(Field::Browser(id))) => self.browser = Some(id.clone()),
                (_, Some(Field::Wallpaper)) => self.choose_wallpaper(),
                (_, Some(Field::WsName(i))) => {
                    self.mode = Mode::Rename { index: Some(*i), buf: self.cfg.workspaces.names[*i].clone() }
                }
                (_, Some(f)) => pages::toggle(&mut self.cfg, f),
                _ => {}
            },
            KeyCode::Char('a') => self.add(),
            KeyCode::Delete | KeyCode::Char('x') if matches!(field, Some(Field::Wallpaper)) => {
                self.cfg.desktop.wallpaper.clear()
            }
            KeyCode::Delete | KeyCode::Char('x') => {
                if let Some(f) = &field
                    && let Some((list, i)) = pages::list_mut(&mut self.cfg, f)
                {
                    // Keep at least one workspace.
                    if !(matches!(f, Field::WsName(_)) && list.len() == 1) && i < list.len() {
                        list.remove(i);
                    }
                    self.select_field(f);
                }
            }
            KeyCode::Char('q') => self.request_quit(),
            _ => {}
        }
    }

    /// Moves the selected list entry up or down.
    fn shift(&mut self, field: Option<Field>, dir: i32) {
        let Some(f) = field else { return };
        let Some((list, i)) = pages::list_mut(&mut self.cfg, &f) else { return };
        let j = i as i32 + dir;
        if j < 0 || j as usize >= list.len() {
            return;
        }
        list.swap(i, j as usize);
        let moved = match f {
            Field::DockItem(s, _) => Field::DockItem(s, j as usize),
            Field::MenuItem(_) => Field::MenuItem(j as usize),
            Field::Favorite(_) => Field::Favorite(j as usize),
            Field::WsName(_) => Field::WsName(j as usize),
            other => other,
        };
        self.select_field(&moved);
    }

    fn request_quit(&mut self) {
        if self.dirty() {
            self.mode = Mode::ConfirmQuit;
        } else {
            self.quit = true;
        }
    }

    // --- drawing -------------------------------------------------------------

    fn draw(&self, f: &mut Frame) {
        let p = &self.pal;
        let area = f.area();
        f.render_widget(Block::default().style(Style::default().bg(c(p.base))), area);
        let [top, body, status, prompt] =
            Layout::vertical([Constraint::Length(1), Constraint::Min(3), Constraint::Length(1), Constraint::Length(1)]).areas(area);
        let [side, main] = Layout::horizontal([Constraint::Length(26), Constraint::Min(20)]).areas(body);

        let white = Color::Rgb(255, 255, 255);
        let page_label = SETTINGS_PAGES[self.page].1;
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(" entropy_settings ", Style::default().fg(white).bg(c(p.accent)).add_modifier(Modifier::BOLD)),
                Span::styled(" │ ", Style::default().fg(c(p.bright))),
                Span::styled(page_label, Style::default().fg(c(p.text)).add_modifier(Modifier::BOLD)),
                Span::styled("    F1 help · Tab switch pane · ^S apply · ^Q quit", Style::default().fg(c(p.muted))),
            ]))
            .style(Style::default().bg(c(p.surface))),
            top,
        );

        // Sidebar.
        let mut lines = vec![Line::from(heading(p, "SETTINGS"))];
        for (i, (_, label, built)) in SETTINGS_PAGES.iter().enumerate() {
            let n = if i < 9 { format!(" {} ", i + 1) } else { "   ".into() };
            let active = i == self.page;
            let line = if active {
                let bg = if self.focus == Focus::Side { p.mid } else { p.deep };
                Line::from(vec![
                    Span::styled(n, Style::default().fg(white).add_modifier(Modifier::BOLD)),
                    Span::styled(format!("{label:<22}"), Style::default().fg(white).add_modifier(Modifier::BOLD)),
                ])
                .style(Style::default().bg(c(bg)))
            } else {
                Line::from(vec![
                    Span::styled(n, Style::default().fg(c(p.mid))),
                    Span::styled(*label, Style::default().fg(if *built { c(p.text) } else { c(p.muted) })),
                ])
            };
            lines.push(line);
        }
        f.render_widget(
            Paragraph::new(lines).block(Block::default().borders(Borders::RIGHT).border_style(Style::default().fg(c(p.line)))),
            side,
        );

        // Page.
        let rows = self.rows();
        let sel = if self.focus == Focus::Main { Some(self.sel) } else { None };
        let lines: Vec<Line> = rows.iter().enumerate().map(|(i, r)| self.row_line(r, sel == Some(i))).collect();
        let h = main.height as usize;
        let scroll = if self.sel + 3 > h { (self.sel + 3 - h) as u16 } else { 0 };
        f.render_widget(Paragraph::new(lines).scroll((scroll, 0)), main.inner(ratatui::layout::Margin { horizontal: 1, vertical: 0 }));

        // Status line: [fields].
        let fields = [
            page_label.to_string(),
            format!(
                "theme {}",
                palette::theme(&self.cfg.appearance.theme).map(|t| t.label(self.cfg.appearance.bright)).unwrap_or("?".into())
            ),
            if self.dirty() { "unsaved".into() } else { "saved".into() },
        ];
        let mut spans = vec![Span::raw(" ")];
        for fl in fields {
            spans.push(Span::styled("[", Style::default().fg(c(p.bright))));
            spans.push(Span::styled(fl, Style::default().fg(c(p.text))));
            spans.push(Span::styled("] ", Style::default().fg(c(p.bright))));
        }
        if !self.msg.is_empty() {
            spans.push(Span::styled(self.msg.clone(), Style::default().fg(c(p.ok))));
        }
        f.render_widget(Paragraph::new(Line::from(spans)).style(Style::default().bg(c(p.surface))), status);

        let hints = match (&self.mode, &self.focus, self.page_id()) {
            (Mode::Picker { target: Target::Wallpaper, .. }, ..) => {
                "type to filter, or a full path · ↑↓ choose · Enter use · Esc cancel"
            }
            (Mode::Picker { .. }, ..) => "type to filter · ↑↓ choose · Enter add · Esc cancel",
            (Mode::Rename { .. }, ..) => "type a name · Enter save · Esc cancel",
            (Mode::ConfirmQuit, ..) => "unsaved changes: s save and quit · d discard and quit · Esc stay",
            (_, Focus::Side, _) => "↑↓ category · Enter or Tab open · 1-9 jump · q quit",
            (_, _, "dock") => "←→ change value · Enter toggle · a add block · Del remove · Shift+↑↓ move · ^S apply",
            (_, _, "menu") => "Enter toggle · a add · Del remove · Shift+↑↓ move · ^S apply",
            (_, _, "workspaces") => "←→ count · Enter rename · a add · Del remove · Shift+↑↓ move · ^S apply",
            _ => "↑↓ choose · Enter select · ^S apply · Esc back",
        };
        f.render_widget(
            Paragraph::new(Line::from(vec![
                Span::styled(format!("[{}] ", self.page_id()), Style::default().fg(c(p.accent))),
                Span::styled(hints, Style::default().fg(c(p.muted))),
            ])),
            prompt,
        );

        match &self.mode {
            Mode::Picker { items, filter, sel, target } => {
                let title = if matches!(target, Target::Wallpaper) { " Wallpaper " } else { " Add " };
                self.draw_picker(f, area, title, items, filter, *sel)
            }
            Mode::Rename { index, buf } => {
                let title = if index.is_some() { " Rename workspace " } else { " New workspace " };
                let r = centered(area, 44, 3);
                f.render_widget(Clear, r);
                f.render_widget(
                    Paragraph::new(Line::from(vec![
                        Span::styled(buf.clone(), Style::default().fg(c(p.text))),
                        Span::styled("█", Style::default().fg(c(p.accent))),
                    ]))
                    .block(self.popup(title)),
                    r,
                );
            }
            Mode::ConfirmQuit => {
                let r = centered(area, 50, 3);
                f.render_widget(Clear, r);
                f.render_widget(
                    Paragraph::new(" s save and quit · d discard · Esc stay").style(Style::default().fg(c(p.text))).block(self.popup(" Unsaved changes ")),
                    r,
                );
            }
            Mode::Help => {
                let r = centered(area, 62, 14);
                f.render_widget(Clear, r);
                let help = [
                    ("Tab / Esc", "switch between the categories and the page"),
                    ("1-9", "jump to a category"),
                    ("↑↓ or j k", "move"),
                    ("←→ or h l", "change a ‹ value ›"),
                    ("Enter / Space", "toggle, choose, rename"),
                    ("a", "add a block, step, favorite or workspace"),
                    ("Del or x", "remove the selected entry"),
                    ("Shift+↑↓ or J K", "move the selected entry"),
                    ("^S", "apply"),
                    ("^Q", "quit"),
                ];
                let lines: Vec<Line> = help
                    .iter()
                    .map(|(k, d)| {
                        Line::from(vec![
                            Span::styled(format!(" {k:<17}"), Style::default().fg(c(p.accent))),
                            Span::styled(*d, Style::default().fg(c(p.text))),
                        ])
                    })
                    .collect();
                f.render_widget(Paragraph::new(lines).block(self.popup(" Keys ")), r);
            }
            Mode::Normal => {}
        }
    }

    fn popup<'a>(&self, title: &'a str) -> Block<'a> {
        Block::default()
            .borders(Borders::ALL)
            .border_type(if self.pal.is_bright { BorderType::Thick } else { BorderType::Plain })
            .border_style(Style::default().fg(c(self.pal.accent)))
            .title(Span::styled(title, Style::default().fg(c(self.pal.bright)).add_modifier(Modifier::BOLD)))
            .style(Style::default().bg(c(self.pal.surface)))
    }

    fn draw_picker(&self, f: &mut Frame, area: Rect, title: &str, items: &[(String, String)], filter: &str, sel: usize) {
        let p = &self.pal;
        let r = centered(area, 72, area.height.saturating_sub(6).min(22));
        f.render_widget(Clear, r);
        let fl = filter.to_lowercase();
        let shown: Vec<&(String, String)> =
            items.iter().filter(|(id, l)| l.to_lowercase().contains(&fl) || id.to_lowercase().contains(&fl)).collect();
        let mut lines = vec![
            Line::from(vec![
                Span::styled(" / ", Style::default().fg(c(p.accent))),
                Span::styled(filter.to_string(), Style::default().fg(c(p.text))),
                Span::styled("█", Style::default().fg(c(p.accent))),
            ]),
            Line::raw(""),
        ];
        let room = r.height.saturating_sub(4) as usize;
        let start = sel.saturating_sub(room.saturating_sub(1));
        for (i, (id, label)) in shown.iter().enumerate().skip(start).take(room) {
            let on = i == sel;
            let st = if on { Style::default().bg(c(p.deep)) } else { Style::default() };
            lines.push(
                Line::from(vec![
                    Span::styled(if on { " ▸ " } else { "   " }, Style::default().fg(c(p.bright))),
                    Span::styled(format!("{label:<24}"), Style::default().fg(c(p.text))),
                    Span::styled(id.clone(), Style::default().fg(c(p.muted))),
                ])
                .style(st),
            );
        }
        if shown.is_empty() {
            lines.push(Line::from(Span::styled("   nothing matches", Style::default().fg(c(p.muted)))));
        }
        f.render_widget(Paragraph::new(lines).block(self.popup(title)), r);
    }

    fn row_line(&self, r: &Row, sel: bool) -> Line<'static> {
        let p = &self.pal;
        let white = Color::Rgb(255, 255, 255);
        let st = |rgb: Rgb| Style::default().fg(c(rgb));
        let marker = || Span::styled(if sel { " ▸ " } else { "   " }, st(p.bright));
        let line = match r {
            Row::Blank => Line::raw(""),
            Row::Head(t, hint) => Line::from(vec![
                heading(p, t),
                Span::styled(if hint.is_empty() { String::new() } else { format!("   {hint}") }, st(p.muted)),
            ]),
            Row::Note(t) => Line::from(Span::styled(format!("   {t}"), st(p.muted))),
            Row::Group(t) => Line::from(Span::styled(format!("   {t}"), st(p.mid))),
            Row::Choice { label, value, .. } => {
                let v = format!("‹ {value} ›");
                Line::from(vec![
                    marker(),
                    Span::styled(format!("{label:<13}"), st(p.text)),
                    if sel {
                        Span::styled(v, Style::default().fg(white).bg(c(p.mid)).add_modifier(Modifier::BOLD))
                    } else {
                        Span::styled(v, st(p.text))
                    },
                ])
            }
            Row::Check { label, on, .. } => Line::from(vec![
                marker(),
                Span::styled(if *on { "[x] " } else { "[ ] " }, st(if *on { p.accent } else { p.muted })),
                Span::styled(label.clone(), st(if *on { p.text } else { p.text2 })),
            ]),
            Row::Item { glyph, name, kind, note, .. } => Line::from(vec![
                marker(),
                Span::styled(format!("{glyph:<3}"), st(if sel { p.bright } else { p.accent })),
                Span::styled(format!("{name:<20}"), st(p.text)),
                Span::styled(format!("{kind:<10}"), st(p.text2)),
                Span::styled(note.clone(), st(p.muted)),
            ]),
            Row::Theme { idx, current } => {
                let t = &THEMES[*idx];
                Line::from(vec![
                    marker(),
                    Span::styled("  ", Style::default().bg(c(t.palette(self.cfg.appearance.bright).accent))),
                    Span::styled(format!(" {:<12}", t.name), st(p.text)),
                    Span::styled(t.blurb, st(p.muted)),
                    Span::styled(if *current { "   ✓ chosen" } else { "" }, st(p.accent)),
                ])
            }
            Row::Info(k, v) => Line::from(vec![
                Span::styled(format!("   {k:<12}"), st(p.text2)),
                Span::styled(v.clone(), st(p.text)),
            ]),
        };
        if sel { line.style(Style::default().bg(c(p.deep))) } else { line }
    }
}

/// A section heading: `accent` capitals, or in a Bright theme a badge,
/// white on the bar colour (style guide F2).
fn heading(p: &Palette, t: &str) -> Span<'static> {
    let bold = Style::default().add_modifier(Modifier::BOLD);
    if p.is_bright {
        Span::styled(format!(" {t} "), bold.fg(Color::Rgb(255, 255, 255)).bg(c(p.dim)))
    } else {
        Span::styled(format!(" {t}"), bold.fg(c(p.accent)))
    }
}

fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let w = w.min(area.width);
    let h = h.min(area.height);
    Rect { x: area.x + (area.width - w) / 2, y: area.y + (area.height - h) / 2, width: w, height: h }
}

fn main() -> anyhow::Result<()> {
    let mut start = None;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--page" => start = args.next(),
            "-h" | "--help" => {
                let ids: Vec<&str> = SETTINGS_PAGES.iter().map(|p| p.0).collect();
                println!("usage: entropy-settings [--page ID]\npages: {}", ids.join(", "));
                return Ok(());
            }
            _ => anyhow::bail!("unknown option {a} (try --help)"),
        }
    }
    let cfg = ShellConfig::load();
    let browser = current_browser();
    let mut app = App {
        saved: cfg.clone(),
        cfg,
        apps: desktop::all_apps(),
        browser_saved: browser.clone(),
        browser,
        pal: Palette::load(),
        page: 0,
        focus: Focus::Side,
        sel: 0,
        mode: Mode::Normal,
        msg: String::new(),
        quit: false,
    };
    app.go_page(0);
    if let Some(id) = start {
        if let Some(i) = SETTINGS_PAGES.iter().position(|p| p.0 == id) {
            app.go_page(i);
            if !app.selectable().is_empty() {
                app.focus = Focus::Main;
            }
        }
    }

    enable_raw_mode()?;
    let mut out = io::stdout();
    execute!(out, EnterAlternateScreen)?;
    let mut term = Terminal::new(CrosstermBackend::new(out))?;
    let result = (|| -> anyhow::Result<()> {
        while !app.quit {
            term.draw(|f| app.draw(f))?;
            if event::poll(Duration::from_millis(500))?
                && let Event::Key(k) = event::read()?
                && k.kind == KeyEventKind::Press
            {
                app.key(k);
            }
        }
        Ok(())
    })();
    disable_raw_mode()?;
    execute!(term.backend_mut(), LeaveAlternateScreen)?;
    result
}
