use std::collections::HashMap;

use base64::Engine as _;
use dbx_core::mq::service::*;
use dbx_core::mq::{
    ListTopicsOpts, MqClientConnectionInfo, MqExchangeInfo, MqNodeInfo, MqOverviewInfo,
    MqPolicyInfo, MqUserInfo, NamespaceRef, PeekedMessage, SendMessageRequest, SubscriptionInfo,
    TopicInfo, TopicRef,
};
use dbx_gpui_ui::{
    DbxIcon, DbxTheme, TextFieldView, badge, danger_button, h_flex, icon, primary_button,
    toolbar_button, v_flex,
};
use gpui::{Context, Entity, SharedString, Window, div, prelude::*, px};
use gpui_tokio::Tokio;

use crate::core_bridge::DbxCoreGlobal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MqTab {
    Overview,
    TopicsQueues,
    Exchanges,
    Subscriptions,
    Messages,
    Clients,
    Policies,
    Permissions,
}

/// Native GPUI Message Queue Admin Console for Apache Kafka and RabbitMQ
/// wired directly to `dbx_core::mq::service::*` (zero IPC).
pub struct MqConsoleView {
    theme: DbxTheme,
    connection_id: String,
    connection_name: SharedString,
    is_rabbitmq: bool,
    active_namespace: String,
    active_tab: MqTab,

    namespaces: Vec<String>,
    overview: Option<MqOverviewInfo>,
    nodes: Vec<MqNodeInfo>,
    topics: Vec<TopicInfo>,
    exchanges: Vec<MqExchangeInfo>,
    subscriptions: Vec<SubscriptionInfo>,
    messages: Vec<PeekedMessage>,
    clients: Vec<MqClientConnectionInfo>,
    policies: Vec<MqPolicyInfo>,
    users: Vec<MqUserInfo>,

    selected_topic: String,
    new_topic_input: Entity<TextFieldView>,
    new_partitions_input: Entity<TextFieldView>,
    msg_key_input: Entity<TextFieldView>,
    msg_payload_input: Entity<TextFieldView>,
    sub_name_input: Entity<TextFieldView>,

    loading: bool,
    status: SharedString,
}

impl MqConsoleView {
    pub fn new(
        connection_id: String,
        connection_name: String,
        is_rabbitmq: bool,
        initial_namespace: String,
        theme: DbxTheme,
        cx: &mut Context<Self>,
    ) -> Self {
        let ns = if initial_namespace.is_empty() {
            if is_rabbitmq {
                "/".to_string()
            } else {
                "cluster".to_string()
            }
        } else {
            initial_namespace
        };

        let new_topic_input = cx.new(|cx| {
            TextFieldView::new(
                "mq-new-topic",
                if is_rabbitmq { "New queue name" } else { "New topic name" },
                theme,
                cx,
            )
            .with_monospace(true)
        });
        let new_partitions_input = cx.new(|cx| {
            TextFieldView::new("mq-new-parts", "Partitions (1)", theme, cx)
                .with_value("1")
                .with_monospace(true)
        });
        let msg_key_input = cx.new(|cx| {
            TextFieldView::new(
                "mq-msg-key",
                if is_rabbitmq {
                    "Routing key (optional)"
                } else {
                    "Message key (optional)"
                },
                theme,
                cx,
            )
            .with_monospace(true)
        });
        let msg_payload_input = cx.new(|cx| {
            TextFieldView::new("mq-msg-payload", r#"{"event": "hello"}"#, theme, cx)
                .with_value(r#"{"source": "dbx-gpui"}"#)
                .with_monospace(true)
        });
        let sub_name_input = cx.new(|cx| {
            TextFieldView::new("mq-sub-name", "Subscription / Consumer group", theme, cx)
                .with_value("dbx-peek")
                .with_monospace(true)
        });

        let mut view = Self {
            theme,
            connection_id,
            connection_name: SharedString::from(connection_name),
            is_rabbitmq,
            active_namespace: ns,
            active_tab: MqTab::TopicsQueues,
            namespaces: Vec::new(),
            overview: None,
            nodes: Vec::new(),
            topics: Vec::new(),
            exchanges: Vec::new(),
            subscriptions: Vec::new(),
            messages: Vec::new(),
            clients: Vec::new(),
            policies: Vec::new(),
            users: Vec::new(),
            selected_topic: String::new(),
            new_topic_input,
            new_partitions_input,
            msg_key_input,
            msg_payload_input,
            sub_name_input,
            loading: false,
            status: SharedString::from("Connecting to message broker..."),
        };
        view.refresh_active_tab(cx);
        view
    }

    pub fn set_theme(&mut self, theme: DbxTheme, cx: &mut Context<Self>) {
        self.theme = theme;
        for f in [
            &self.new_topic_input,
            &self.new_partitions_input,
            &self.msg_key_input,
            &self.msg_payload_input,
            &self.sub_name_input,
        ] {
            f.update(cx, |i, cx| i.set_theme(theme, cx));
        }
        cx.notify();
    }

    fn ns_ref(&self) -> NamespaceRef {
        NamespaceRef {
            tenant: "default".to_string(),
            namespace: self.active_namespace.clone(),
        }
    }

    fn topic_ref(&self, name: &str) -> TopicRef {
        TopicRef {
            tenant: "default".to_string(),
            namespace: self.active_namespace.clone(),
            topic: name.to_string(),
            persistent: true,
            ..Default::default()
        }
    }

    fn refresh_active_tab(&mut self, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let ns = self.ns_ref();
        let tab = self.active_tab;
        let sel_topic = self.selected_topic.clone();
        let topic_ref = self.topic_ref(&sel_topic);
        let sub_name = self.sub_name_input.read(cx).value().trim().to_string();

        self.loading = true;
        self.status = SharedString::from("Loading broker data...");
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            let namespaces: Vec<String> = mq_list_namespaces_core(&state, &conn_id, "default")
                .await
                .unwrap_or_default()
                .into_iter()
                .map(|n| n.namespace)
                .collect();

            match tab {
                MqTab::Overview => {
                    let ov = mq_get_overview_core(&state, &conn_id).await.ok();
                    let nodes = mq_list_nodes_core(&state, &conn_id).await.unwrap_or_default();
                    Ok::<_, String>((namespaces, ov, nodes, vec![], vec![], vec![], vec![], vec![], vec![], vec![]))
                }
                MqTab::TopicsQueues => {
                    let topics = mq_list_topics_core(
                        &state,
                        &conn_id,
                        ns,
                        ListTopicsOpts {
                            include_non_persistent: false,
                        },
                    )
                    .await?;
                    Ok((namespaces, None, vec![], topics, vec![], vec![], vec![], vec![], vec![], vec![]))
                }
                MqTab::Exchanges => {
                    let exchanges = mq_list_exchanges_core(&state, &conn_id, ns).await?;
                    Ok((namespaces, None, vec![], vec![], exchanges, vec![], vec![], vec![], vec![], vec![]))
                }
                MqTab::Subscriptions => {
                    let subs = if sel_topic.is_empty() {
                        Vec::new()
                    } else {
                        mq_list_subscriptions_core(&state, &conn_id, topic_ref)
                            .await
                            .unwrap_or_default()
                    };
                    Ok((namespaces, None, vec![], vec![], vec![], subs, vec![], vec![], vec![], vec![]))
                }
                MqTab::Messages => {
                    let msgs = if sel_topic.is_empty() {
                        Vec::new()
                    } else {
                        mq_peek_messages_core(&state, &conn_id, topic_ref, sub_name, 20, None)
                            .await
                            .map(|r| r.messages)
                            .unwrap_or_default()
                    };
                    Ok((namespaces, None, vec![], vec![], vec![], vec![], msgs, vec![], vec![], vec![]))
                }
                MqTab::Clients => {
                    let clients = mq_list_client_connections_core(&state, &conn_id, ns)
                        .await
                        .unwrap_or_default();
                    Ok((namespaces, None, vec![], vec![], vec![], vec![], vec![], clients, vec![], vec![]))
                }
                MqTab::Policies => {
                    let policies = mq_list_policies_core(&state, &conn_id, ns)
                        .await
                        .unwrap_or_default();
                    Ok((namespaces, None, vec![], vec![], vec![], vec![], vec![], vec![], policies, vec![]))
                }
                MqTab::Permissions => {
                    let users = mq_list_users_core(&state, &conn_id).await.unwrap_or_default();
                    Ok((namespaces, None, vec![], vec![], vec![], vec![], vec![], vec![], vec![], users))
                }
            }
        });

        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok((namespaces, ov, nodes, topics, exchanges, subs, msgs, clients, policies, users))) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    if !namespaces.is_empty() {
                        v.namespaces = namespaces;
                    }
                    match tab {
                        MqTab::Overview => {
                            v.overview = ov;
                            v.nodes = nodes;
                            v.status = SharedString::from(format!("{} broker node(s)", v.nodes.len()));
                        }
                        MqTab::TopicsQueues => {
                            if v.selected_topic.is_empty() {
                                if let Some(first) = topics.first() {
                                    v.selected_topic = first.short_name.clone();
                                }
                            }
                            v.status = SharedString::from(format!("Loaded {} item(s)", topics.len()));
                            v.topics = topics;
                        }
                        MqTab::Exchanges => {
                            v.status = SharedString::from(format!("Loaded {} exchange(s)", exchanges.len()));
                            v.exchanges = exchanges;
                        }
                        MqTab::Subscriptions => {
                            v.status = SharedString::from(format!("Loaded {} subscription(s)", subs.len()));
                            v.subscriptions = subs;
                        }
                        MqTab::Messages => {
                            v.status = SharedString::from(format!("Peeked {} message(s)", msgs.len()));
                            v.messages = msgs;
                        }
                        MqTab::Clients => {
                            v.status = SharedString::from(format!("{} active client(s)", clients.len()));
                            v.clients = clients;
                        }
                        MqTab::Policies => {
                            v.status = SharedString::from(format!("{} policy rule(s)", policies.len()));
                            v.policies = policies;
                        }
                        MqTab::Permissions => {
                            v.status = SharedString::from(format!("{} user(s)", users.len()));
                            v.users = users;
                        }
                    }
                    cx.notify();
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Broker error: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn create_topic(&mut self, cx: &mut Context<Self>) {
        let name = self.new_topic_input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let partitions = self
            .new_partitions_input
            .read(cx)
            .value()
            .trim()
            .parse::<u32>()
            .ok();
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let tref = self.topic_ref(&name);
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mq_create_topic_core(&state, &conn_id, tref, partitions).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |v, cx| {
                    v.new_topic_input.update(cx, |f, cx| f.set_value("", cx));
                    v.status = SharedString::from(format!("Created '{name}'"));
                    v.refresh_active_tab(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Create failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn delete_topic(&mut self, name: String, cx: &mut Context<Self>) {
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        let tref = self.topic_ref(&name);
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move {
            mq_delete_topic_core(&state, &conn_id, tref, false).await
        });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(())) => {
                let _ = this.update(cx, |v, cx| {
                    v.status = SharedString::from(format!("Deleted '{name}'"));
                    v.refresh_active_tab(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Delete failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }

    fn send_message(&mut self, cx: &mut Context<Self>) {
        if self.selected_topic.is_empty() {
            self.status = SharedString::from("Select a topic or queue first");
            cx.notify();
            return;
        }
        let payload = self.msg_payload_input.read(cx).value().to_string();
        let key_str = self.msg_key_input.read(cx).value().trim().to_string();
        let payload_b64 = base64::engine::general_purpose::STANDARD.encode(payload.as_bytes());
        let req = SendMessageRequest {
            topic: self.selected_topic.clone(),
            key: (!key_str.is_empty()).then_some(key_str),
            payload_base64: payload_b64,
            payload_text: Some(payload),
            headers: HashMap::new(),
            properties: None,
            partition: None,
            exchange: None,
            routing_key: None,
            namespace: self.is_rabbitmq.then(|| self.active_namespace.clone()),
        };
        let state = cx.global::<DbxCoreGlobal>().state.clone();
        let conn_id = self.connection_id.clone();
        self.loading = true;
        cx.notify();

        let task = Tokio::spawn(cx, async move { mq_send_message_core(&state, &conn_id, req).await });
        cx.spawn(async move |this, cx| match task.await {
            Ok(Ok(resp)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!(
                        "Published to {} (offset {})",
                        resp.topic, resp.offset
                    ));
                    v.refresh_active_tab(cx);
                });
            }
            Ok(Err(err)) => {
                let _ = this.update(cx, |v, cx| {
                    v.loading = false;
                    v.status = SharedString::from(format!("Send failed: {err}"));
                    cx.notify();
                });
            }
            Err(_) => {}
        })
        .detach();
    }
}

impl Render for MqConsoleView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let kind_label = if self.is_rabbitmq {
            "RabbitMQ"
        } else {
            "Apache Kafka"
        };

        let mut tabs: Vec<(MqTab, &'static str)> = vec![
            (MqTab::Overview, "Overview & Broker"),
            (
                MqTab::TopicsQueues,
                if self.is_rabbitmq { "Queues" } else { "Topics" },
            ),
        ];
        if self.is_rabbitmq {
            tabs.push((MqTab::Exchanges, "Exchanges"));
        }
        tabs.extend([
            (
                MqTab::Subscriptions,
                if self.is_rabbitmq {
                    "Subscriptions"
                } else {
                    "Consumer Groups"
                },
            ),
            (MqTab::Messages, "Messages"),
            (MqTab::Clients, "Clients"),
            (MqTab::Policies, "Policies"),
            (MqTab::Permissions, "Permissions"),
        ]);

        let mut header = h_flex()
            .h(px(38.0))
            .px(px(12.0))
            .gap(px(6.0))
            .bg(theme.bg_header)
            .border_b_1()
            .border_color(theme.border)
            .child(icon(DbxIcon::Layers, 14.0, theme.accent))
            .child(
                div()
                    .text_xs()
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(theme.text_primary)
                    .child(format!("{} ({kind_label})", self.connection_name)),
            )
            .child(badge(format!("ns: {}", self.active_namespace), &theme));

        for (t, lbl) in tabs {
            let active = self.active_tab == t;
            header = header.child(
                div()
                    .id(SharedString::from(format!("mq-tab-{lbl}")))
                    .px(px(8.0))
                    .py(px(3.0))
                    .rounded(theme.r_sm())
                    .text_xs()
                    .cursor_pointer()
                    .bg(if active {
                        theme.bg_selected
                    } else {
                        theme.bg_header
                    })
                    .text_color(if active {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.active_tab = t;
                        this.refresh_active_tab(cx);
                    }))
                    .child(lbl),
            );
        }

        header = header
            .child(div().flex_1())
            .child(badge(self.status.clone(), &theme))
            .child(
                primary_button(
                    "mq-refresh",
                    if self.loading { "Loading..." } else { "Refresh" },
                    &theme,
                )
                .on_click(cx.listener(|this, _, _, cx| this.refresh_active_tab(cx))),
            );

        let body: gpui::AnyElement = match self.active_tab {
            MqTab::Overview => {
                let mut col = v_flex().p(px(14.0)).gap(px(12.0));
                if let Some(ov) = &self.overview {
                    col = col.child(
                        h_flex()
                            .flex_wrap()
                            .gap(px(10.0))
                            .child(badge(
                                format!("Ready: {}", ov.messages_ready.unwrap_or(0)),
                                &theme,
                            ))
                            .child(badge(
                                format!("Unacked: {}", ov.messages_unacked.unwrap_or(0)),
                                &theme,
                            ))
                            .child(badge(
                                format!("Queues: {}", ov.total_queues.unwrap_or(0)),
                                &theme,
                            ))
                            .child(badge(
                                format!("Exchanges: {}", ov.total_exchanges.unwrap_or(0)),
                                &theme,
                            )),
                    );
                }
                for (i, n) in self.nodes.iter().enumerate() {
                    col = col.child(
                        h_flex()
                            .id(("mq-node", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(10.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(badge(if n.running { "ONLINE" } else { "DOWN" }, &theme))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(n.name.clone()),
                            )
                            .when_some(n.mem_used, |d, m| {
                                d.child(badge(format!("Mem {} MB", m / (1024 * 1024)), &theme))
                            }),
                    );
                }
                div()
                    .id("mq-ov-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(col)
                    .into_any_element()
            }
            MqTab::TopicsQueues => {
                let mut list = v_flex().p(px(12.0)).gap(px(6.0));
                list = list.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(8.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(div().w(px(220.0)).child(self.new_topic_input.clone()))
                        .when(!self.is_rabbitmq, |el| {
                            el.child(div().w(px(100.0)).child(self.new_partitions_input.clone()))
                        })
                        .child(
                            primary_button(
                                "mq-create-topic",
                                if self.is_rabbitmq {
                                    "+ Create Queue"
                                } else {
                                    "+ Create Topic"
                                },
                                &theme,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.create_topic(cx))),
                        ),
                );
                for (i, t) in self.topics.iter().enumerate() {
                    let tname = t.short_name.clone();
                    let tdel = t.short_name.clone();
                    let active = t.short_name == self.selected_topic;
                    list = list.child(
                        h_flex()
                            .id(("mq-topic-row", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(10.0))
                            .rounded(theme.r_sm())
                            .bg(if active {
                                theme.bg_selected
                            } else {
                                theme.bg_surface
                            })
                            .border_1()
                            .border_color(theme.border_subtle)
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.selected_topic = tname.clone();
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(t.short_name.clone()),
                            )
                            .when_some(t.partitions, |d, p| {
                                d.child(badge(format!("{p} partitions"), &theme))
                            })
                            .child(
                                toolbar_button(("mq-peek-btn", i), "Messages", &theme).on_click(
                                    cx.listener({
                                        let tn = t.short_name.clone();
                                        move |this, _, _, cx| {
                                            cx.stop_propagation();
                                            this.selected_topic = tn.clone();
                                            this.active_tab = MqTab::Messages;
                                            this.refresh_active_tab(cx);
                                        }
                                    }),
                                ),
                            )
                            .child(
                                danger_button(("mq-del-btn", i), "Delete", &theme).on_click(
                                    cx.listener(move |this, _, _, cx| {
                                        cx.stop_propagation();
                                        this.delete_topic(tdel.clone(), cx);
                                    }),
                                ),
                            ),
                    );
                }
                div()
                    .id("mq-topics-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            MqTab::Exchanges => {
                let mut list = v_flex().p(px(12.0)).gap(px(4.0));
                for (i, ex) in self.exchanges.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("mq-ex", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(if ex.name.is_empty() {
                                        "(AMQP default)".to_string()
                                    } else {
                                        ex.name.clone()
                                    }),
                            )
                            .child(badge(ex.exchange_type.clone(), &theme))
                            .when(ex.durable, |d| d.child(badge("durable", &theme))),
                    );
                }
                div()
                    .id("mq-ex-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            MqTab::Subscriptions => {
                let mut list = v_flex().p(px(12.0)).gap(px(4.0));
                list = list.child(
                    div()
                        .text_xs()
                        .text_color(theme.text_muted)
                        .child(format!("Topic / Queue: {}", self.selected_topic)),
                );
                for (i, s) in self.subscriptions.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("mq-sub", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(
                                div()
                                    .flex_1()
                                    .text_xs()
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme.text_primary)
                                    .child(s.name.clone()),
                            )
                            .child(badge(format!("backlog: {}", s.msg_backlog), &theme))
                            .child(badge(format!("rate: {:.1}/s", s.msg_rate_out), &theme)),
                    );
                }
                div()
                    .id("mq-sub-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            MqTab::Messages => {
                let mut col = v_flex().p(px(12.0)).gap(px(8.0));
                col = col.child(
                    h_flex()
                        .p(px(8.0))
                        .gap(px(6.0))
                        .rounded(theme.r_sm())
                        .bg(theme.bg_elevated)
                        .border_1()
                        .border_color(theme.border_subtle)
                        .child(badge(
                            if self.selected_topic.is_empty() {
                                "No topic selected".to_string()
                            } else {
                                self.selected_topic.clone()
                            },
                            &theme,
                        ))
                        .child(div().w(px(140.0)).child(self.msg_key_input.clone()))
                        .child(div().flex_1().child(self.msg_payload_input.clone()))
                        .child(
                            primary_button("mq-send-msg", "Send Message", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.send_message(cx))),
                        ),
                );
                col = col.child(
                    h_flex()
                        .gap(px(6.0))
                        .child(div().w(px(200.0)).child(self.sub_name_input.clone()))
                        .child(
                            toolbar_button("mq-peek-now", "Peek Latest 20", &theme)
                                .on_click(cx.listener(|this, _, _, cx| this.refresh_active_tab(cx))),
                        ),
                );
                for (i, msg) in self.messages.iter().enumerate() {
                    let decoded = base64::engine::general_purpose::STANDARD
                        .decode(&msg.payload_base64)
                        .ok()
                        .and_then(|b| String::from_utf8(b).ok())
                        .unwrap_or_else(|| msg.payload_base64.clone());
                    col = col.child(
                        v_flex()
                            .id(("mq-msg", i))
                            .p(px(8.0))
                            .gap(px(4.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_editor)
                            .border_1()
                            .border_color(theme.border_subtle)
                            .child(
                                h_flex()
                                    .gap(px(6.0))
                                    .child(badge(format!("#{}", msg.position), &theme))
                                    .when_some(msg.key.clone(), |d, k| d.child(badge(format!("key={k}"), &theme)))
                                    .when_some(msg.publish_time.clone(), |d, t| {
                                        d.child(div().text_xs().text_color(theme.text_muted).child(t))
                                    }),
                            )
                            .child(
                                div()
                                    .font_family("Menlo")
                                    .text_xs()
                                    .text_color(theme.text_primary)
                                    .child(decoded),
                            ),
                    );
                }
                div()
                    .id("mq-msgs-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(col)
                    .into_any_element()
            }
            MqTab::Clients => {
                let mut list = v_flex().p(px(12.0)).gap(px(4.0));
                for (i, c) in self.clients.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("mq-cli", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(div().flex_1().text_xs().text_color(theme.text_primary).child(c.name.clone()))
                            .child(badge(c.user.clone(), &theme))
                            .child(badge(c.state.clone(), &theme))
                            .child(badge(format!("{} ch", c.channels), &theme)),
                    );
                }
                div()
                    .id("mq-cli-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            MqTab::Policies => {
                let mut list = v_flex().p(px(12.0)).gap(px(4.0));
                for (i, p) in self.policies.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("mq-pol", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(div().w(px(160.0)).text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child(p.name.clone()))
                            .child(badge(p.pattern.clone(), &theme))
                            .child(badge(p.apply_to.clone(), &theme)),
                    );
                }
                div()
                    .id("mq-pol-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
            MqTab::Permissions => {
                let mut list = v_flex().p(px(12.0)).gap(px(4.0));
                for (i, u) in self.users.iter().enumerate() {
                    list = list.child(
                        h_flex()
                            .id(("mq-usr", i))
                            .px(px(10.0))
                            .py(px(6.0))
                            .gap(px(8.0))
                            .rounded(theme.r_sm())
                            .bg(theme.bg_elevated)
                            .child(div().flex_1().text_xs().font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_primary).child(u.name.clone()))
                            .child(badge(u.tags.join(", "), &theme)),
                    );
                }
                div()
                    .id("mq-usr-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .overflow_y_scroll()
                    .child(list)
                    .into_any_element()
            }
        };

        v_flex()
            .size_full()
            .bg(theme.bg_surface)
            .child(header)
            .child(body)
    }
}
