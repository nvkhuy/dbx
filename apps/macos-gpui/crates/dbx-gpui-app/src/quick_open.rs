use dbx_gpui_ui::{
    DbxTheme, TextFieldEvent, TextFieldView, badge, fuzzy_score, h_flex, kbd_chip, v_flex,
};
use gpui::{
    Context, Entity, EventEmitter, KeyDownEvent, MouseButton, SharedString, Subscription, Window,
    div, prelude::*, px,
};

#[derive(Clone, Debug)]
pub enum QuickOpenAction {
    SelectConnection(String),
    OpenTable(String),
    OpenTableStructure(String),
    LoadSavedSql { name: String, sql: String },
    ToggleTheme,
    NewConnection,
    NewTab,
    ToggleRightDock,
    OpenDemoSqlite,
    OpenSettings,
    ShowWelcome,
    ToggleSidebar,
    ToggleZenMode,
    OpenTransfer,
    OpenSchemaDiff,
    OpenDataCompare,
    OpenErDiagram,
    OpenAdminHub,
    OpenObjectBrowser,
}

#[derive(Clone, Debug)]
pub struct QuickOpenEntry {
    pub title: String,
    pub subtitle: String,
    pub category: &'static str,
    pub preview: String,
    pub action: QuickOpenAction,
}

impl QuickOpenEntry {
    pub fn simple(
        title: impl Into<String>,
        subtitle: impl Into<String>,
        category: &'static str,
        action: QuickOpenAction,
    ) -> Self {
        let t = title.into();
        let s = subtitle.into();
        let preview = format!("{category}: {t}\n{s}");
        Self {
            title: t,
            subtitle: s,
            category,
            preview,
            action,
        }
    }
}

#[derive(Clone, Debug)]
pub enum QuickOpenEvent {
    Trigger(QuickOpenAction),
    Close,
}

const SCOPE_CATEGORIES: &[(&str, &str)] = &[
    ("All", "⌘1"),
    ("Table", "⌘2"),
    ("View", "⌘3"),
    ("Connection", "⌘4"),
    ("Saved SQL", "⌘5"),
    ("History", "⌘6"),
    ("Tool", "⌘7"),
    ("Command", "⌘8"),
];

/// v1-parity 3-column Quick Open palette (`Cmd+P` / `Cmd+K`):
/// Scope Rail (8 categories) | Fuzzy Result List (with `kind:`/`db:`/`conn:` tokens) | Preview Pane.
pub struct QuickOpenView {
    theme: DbxTheme,
    query_input: Entity<TextFieldView>,
    _input_sub: Subscription,
    entries: Vec<QuickOpenEntry>,
    active_scope: &'static str,
    raw_query: String,
    filtered: Vec<usize>,
    selected_idx: usize,
}

impl EventEmitter<QuickOpenEvent> for QuickOpenView {}

impl QuickOpenView {
    pub fn new(
        entries: Vec<QuickOpenEntry>,
        theme: DbxTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query_input = cx.new(|cx| {
            TextFieldView::new(
                "quick-open-input",
                "Search tables, views, connections, saved SQL, commands... (kind:, db:, conn:)",
                theme,
                cx,
            )
        });
        query_input.update(cx, |input, cx| input.focus(window, cx));

        let _input_sub = cx.subscribe(&query_input, |this, _input, ev: &TextFieldEvent, cx| {
            match ev {
                TextFieldEvent::Changed(q) => {
                    this.raw_query = q.clone();
                    this.refilter();
                    cx.notify();
                }
                TextFieldEvent::Submit(_) => {
                    this.trigger_selected(cx);
                }
                TextFieldEvent::Cancel => {
                    cx.emit(QuickOpenEvent::Close);
                }
            }
        });

        let mut view = Self {
            theme,
            query_input,
            _input_sub,
            entries,
            active_scope: "All",
            raw_query: String::new(),
            filtered: Vec::new(),
            selected_idx: 0,
        };
        view.refilter();
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.query_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn refilter(&mut self) {
        let mut kind_filter: Option<String> = None;
        let mut sub_filter: Option<String> = None;
        let mut terms: Vec<&str> = Vec::new();

        for tok in self.raw_query.split_whitespace() {
            if let Some(rest) = tok.strip_prefix("kind:") {
                kind_filter = Some(rest.to_ascii_lowercase());
            } else if let Some(rest) = tok.strip_prefix("db:").or_else(|| tok.strip_prefix("conn:")) {
                sub_filter = Some(rest.to_ascii_lowercase());
            } else {
                terms.push(tok);
            }
        }
        let query = terms.join(" ");

        let mut scored: Vec<(i32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if self.active_scope != "All"
                    && !entry.category.eq_ignore_ascii_case(self.active_scope)
                {
                    return false;
                }
                if let Some(kf) = &kind_filter {
                    if !entry.category.to_ascii_lowercase().contains(kf) {
                        return false;
                    }
                }
                if let Some(sf) = &sub_filter {
                    if !entry.subtitle.to_ascii_lowercase().contains(sf)
                        && !entry.title.to_ascii_lowercase().contains(sf)
                    {
                        return false;
                    }
                }
                true
            })
            .filter_map(|(idx, entry)| {
                if query.is_empty() {
                    return Some((1000 - (idx as i32).min(900), idx));
                }
                let title_score = fuzzy_score(&query, &entry.title);
                let sub_score = fuzzy_score(&query, &entry.subtitle).map(|s| s - 50);
                let cat_score = fuzzy_score(&query, entry.category).map(|s| s - 80);
                let prev_score = fuzzy_score(&query, &entry.preview).map(|s| s - 120);
                let best = [title_score, sub_score, cat_score, prev_score]
                    .into_iter()
                    .flatten()
                    .max()?;
                Some((best, idx))
            })
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        self.filtered = scored.into_iter().take(40).map(|(_, idx)| idx).collect();
        self.selected_idx = 0;
    }

    fn trigger_selected(&mut self, cx: &mut Context<Self>) {
        if let Some(&entry_idx) = self.filtered.get(self.selected_idx) {
            if let Some(entry) = self.entries.get(entry_idx) {
                cx.emit(QuickOpenEvent::Trigger(entry.action.clone()));
            }
        }
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let cmd = event.keystroke.modifiers.platform || event.keystroke.modifiers.control;
        if cmd {
            if let Ok(n) = event.keystroke.key.parse::<usize>() {
                if (1..=SCOPE_CATEGORIES.len()).contains(&n) {
                    self.active_scope = SCOPE_CATEGORIES[n - 1].0;
                    self.refilter();
                    cx.notify();
                    return;
                }
            }
        }
        match event.keystroke.key.as_str() {
            "escape" => cx.emit(QuickOpenEvent::Close),
            "down" if !self.filtered.is_empty() => {
                self.selected_idx = (self.selected_idx + 1) % self.filtered.len();
                cx.notify();
            }
            "up" if !self.filtered.is_empty() => {
                self.selected_idx = if self.selected_idx == 0 {
                    self.filtered.len() - 1
                } else {
                    self.selected_idx - 1
                };
                cx.notify();
            }
            "enter" => self.trigger_selected(cx),
            _ => {}
        }
    }
}

impl Render for QuickOpenView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;

        // Scope rail
        let mut scope_rail = v_flex()
            .w(px(140.0))
            .p(px(6.0))
            .gap(px(2.0))
            .border_r_1()
            .border_color(theme.border_subtle);
        for &(cat, shortcut) in SCOPE_CATEGORIES {
            let active = self.active_scope == cat;
            let count = if cat == "All" {
                self.entries.len()
            } else {
                self.entries
                    .iter()
                    .filter(|e| e.category.eq_ignore_ascii_case(cat))
                    .count()
            };
            scope_rail = scope_rail.child(
                h_flex()
                    .id(SharedString::from(format!("qo-scope-{cat}")))
                    .px(px(8.0))
                    .py(px(5.0))
                    .justify_between()
                    .rounded(theme.r_sm())
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_popover
                    })
                    .hover(move |s| {
                        s.bg(if active {
                            theme.bg_selected
                        } else {
                            theme.bg_hover
                        })
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_scope = cat;
                        this.refilter();
                        cx.notify();
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(if active {
                                gpui::FontWeight::SEMIBOLD
                            } else {
                                gpui::FontWeight::NORMAL
                            })
                            .text_color(if active {
                                theme.accent
                            } else {
                                theme.text_primary
                            })
                            .child(format!("{cat} ({count})")),
                    )
                    .child(div().text_xs().text_color(theme.text_muted).child(shortcut)),
            );
        }

        // Result list
        let mut list = v_flex()
            .id("quick-open-list")
            .flex_1()
            .p(px(6.0))
            .gap(px(2.0))
            .overflow_y_scroll();
        if self.filtered.is_empty() {
            list = list.child(
                div()
                    .p(px(14.0))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("No matching tables, connections, saved SQL, or commands."),
            );
        } else {
            for (row_idx, &entry_idx) in self.filtered.iter().enumerate() {
                let entry = &self.entries[entry_idx];
                let selected = row_idx == self.selected_idx;
                let action = entry.action.clone();
                list = list.child(
                    h_flex()
                        .id(("qo-row", row_idx))
                        .px(px(10.0))
                        .py(px(6.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .cursor_pointer()
                        .bg(if selected {
                            theme.bg_selected
                        } else {
                            theme.bg_popover
                        })
                        .hover(move |s| {
                            s.bg(if selected {
                                theme.bg_selected
                            } else {
                                theme.bg_hover
                            })
                        })
                        .on_click(cx.listener(move |this, _ev, _window, cx| {
                            this.selected_idx = row_idx;
                            cx.emit(QuickOpenEvent::Trigger(action.clone()));
                        }))
                        .child(badge(entry.category, &theme))
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(SharedString::from(entry.title.clone())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .truncate()
                                .child(SharedString::from(entry.subtitle.clone())),
                        ),
                );
            }
        }

        // Preview pane
        let selected_entry = self
            .filtered
            .get(self.selected_idx)
            .and_then(|&idx| self.entries.get(idx));
        let preview_pane = v_flex()
            .w(px(230.0))
            .p(px(10.0))
            .gap(px(8.0))
            .border_l_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_elevated)
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.text_muted)
                    .child("PREVIEW"),
            )
            .when_some(selected_entry, |el, entry| {
                el.child(badge(entry.category, &theme))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(theme.text_primary)
                            .child(entry.title.clone()),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.text_secondary)
                            .child(entry.subtitle.clone()),
                    )
                    .child(
                        div()
                            .p(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .text_xs()
                            .font_family("Menlo")
                            .text_color(theme.text_primary)
                            .child(entry.preview.clone()),
                    )
            });

        div()
            .id("quick-open-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .pt(px(72.0))
            .bg(theme.modal_backdrop())
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|_this, _ev, _window, cx| {
                    cx.emit(QuickOpenEvent::Close);
                }),
            )
            .child(
                v_flex()
                    .id("quick-open-card")
                    .w(px(780.0))
                    .h(px(460.0))
                    .rounded(theme.r_lg())
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .shadow_lg()
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_ev, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .p(px(10.0))
                            .border_b_1()
                            .border_color(theme.border_subtle)
                            .child(self.query_input.clone()),
                    )
                    .child(
                        h_flex()
                            .flex_1()
                            .min_h(px(0.0))
                            .items_stretch()
                            .child(scope_rail)
                            .child(list)
                            .child(preview_pane),
                    )
                    .child(
                        h_flex()
                            .px(px(12.0))
                            .py(px(6.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .justify_between()
                            .bg(theme.bg_header)
                            .child(
                                h_flex()
                                    .gap(px(8.0))
                                    .child(kbd_chip("↑↓", &theme))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Navigate"))
                                    .child(kbd_chip("↵", &theme))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Open"))
                                    .child(kbd_chip("⌘1..8", &theme))
                                    .child(div().text_xs().text_color(theme.text_muted).child("Scope")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("Tokens: kind: db: conn:"),
                            ),
                    ),
            )
    }
}
