use dbx_gpui_ui::{
    DbxTheme, TextFieldEvent, TextFieldView, badge, fuzzy_score, h_flex, v_flex,
};
use gpui::{
    Context, Entity, EventEmitter, KeyDownEvent, MouseButton, SharedString, Subscription, Window,
    div, prelude::*, px,
};

#[derive(Clone, Debug)]
pub enum QuickOpenAction {
    SelectConnection(String),
    OpenTable(String),
    LoadSavedSql { name: String, sql: String },
    ToggleTheme,
    NewConnection,
    NewTab,
    ToggleRightDock,
    OpenDemoSqlite,
    OpenSettings,
    ShowWelcome,
    ToggleSidebar,
    OpenTransfer,
    OpenSchemaDiff,
    OpenDataCompare,
    OpenErDiagram,
    OpenAdminHub,
}

#[derive(Clone, Debug)]
pub struct QuickOpenEntry {
    pub title: String,
    pub subtitle: String,
    pub category: &'static str,
    pub action: QuickOpenAction,
}

#[derive(Clone, Debug)]
pub enum QuickOpenEvent {
    Trigger(QuickOpenAction),
    Close,
}

/// Phase 2 Zed-style Fuzzy Quick Open Command Palette (`Cmd+K`).
pub struct QuickOpenView {
    theme: DbxTheme,
    query_input: Entity<TextFieldView>,
    _input_sub: Subscription,
    entries: Vec<QuickOpenEntry>,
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
                "Jump to table, connection, saved SQL, or command...",
                theme,
                cx,
            )
        });
        query_input.update(cx, |input, cx| input.focus(window, cx));

        let _input_sub = cx.subscribe(&query_input, |this, _input, ev: &TextFieldEvent, cx| {
            match ev {
                TextFieldEvent::Changed(q) => {
                    this.refilter(q);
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
            filtered: Vec::new(),
            selected_idx: 0,
        };
        view.refilter("");
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        self.query_input.update(cx, |i, cx| i.set_theme(theme, cx));
        cx.notify();
    }

    fn refilter(&mut self, query: &str) {
        let mut scored: Vec<(i32, usize)> = self
            .entries
            .iter()
            .enumerate()
            .filter_map(|(idx, entry)| {
                let title_score = fuzzy_score(query, &entry.title);
                let sub_score = fuzzy_score(query, &entry.subtitle).map(|s| s - 50);
                let cat_score = fuzzy_score(query, entry.category).map(|s| s - 80);
                let best = [title_score, sub_score, cat_score]
                    .into_iter()
                    .flatten()
                    .max()?;
                Some((best, idx))
            })
            .collect();

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        self.filtered = scored.into_iter().take(12).map(|(_, idx)| idx).collect();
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

        let mut list = v_flex()
            .id("quick-open-list")
            .gap(px(2.0))
            .max_h(px(340.0))
            .overflow_y_scroll();
        if self.filtered.is_empty() {
            list = list.child(
                div()
                    .p(px(12.0))
                    .text_xs()
                    .text_color(theme.text_muted)
                    .child("No matching tables, connections, or commands"),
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
                        .py(px(7.0))
                        .gap(px(8.0))
                        .rounded(px(5.0))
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
                        .on_click(cx.listener(move |_this, _ev, _window, cx| {
                            cx.emit(QuickOpenEvent::Trigger(action.clone()));
                        }))
                        .child(badge(entry.category, &theme))
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme.text_primary)
                                .child(SharedString::from(entry.title.clone())),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(theme.text_muted)
                                .child(SharedString::from(entry.subtitle.clone())),
                        ),
                );
            }
        }

        div()
            .id("quick-open-backdrop")
            .absolute()
            .inset_0()
            .flex()
            .justify_center()
            .pt(px(80.0))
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
                    .w(px(560.0))
                    .h_auto()
                    .p(px(10.0))
                    .gap(px(8.0))
                    .rounded(px(8.0))
                    .bg(theme.bg_popover)
                    .border_1()
                    .border_color(theme.border_focus)
                    .on_mouse_down(MouseButton::Left, |_ev, _window, cx| {
                        cx.stop_propagation();
                    })
                    .child(self.query_input.clone())
                    .child(list)
                    .child(
                        h_flex()
                            .pt(px(4.0))
                            .border_t_1()
                            .border_color(theme.border_subtle)
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("↑↓ navigate • ↵ open • Esc close"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.text_muted)
                                    .child("Cmd+K Quick Open"),
                            ),
                    ),
            )
    }
}
