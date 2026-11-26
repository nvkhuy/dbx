use std::collections::HashSet;
use std::sync::Mutex;

const CONNECTION_DEEP_LINK_PREFIX: &str = "dbx://connection/new";
const APP_OPEN_DEEP_LINK_PREFIX: &str = "dbx://open";

#[tauri::command]
pub fn pending_open_connection_links(state: tauri::State<'_, DeepLinkOpenState>) -> Vec<String> {
    dedupe_links(state.activate_connection_links())
}

#[derive(Default)]
struct PendingDeepLinks {
    links: Vec<String>,
    frontend_ready: bool,
}

#[derive(Default)]
pub struct DeepLinkOpenState {
    pending_connection_links: Mutex<PendingDeepLinks>,
}

impl DeepLinkOpenState {
    pub fn route_connection_links(&self, links: Vec<String>) -> bool {
        route_links(&self.pending_connection_links, links)
    }

    fn activate_connection_links(&self) -> Vec<String> {
        activate_links(&self.pending_connection_links)
    }
}

fn route_links(pending: &Mutex<PendingDeepLinks>, links: Vec<String>) -> bool {
    if links.is_empty() {
        return false;
    }
    let Ok(mut pending) = pending.lock() else {
        return true;
    };
    if pending.frontend_ready {
        true
    } else {
        pending.links.extend(links);
        false
    }
}

fn activate_links(pending: &Mutex<PendingDeepLinks>) -> Vec<String> {
    let Ok(mut pending) = pending.lock() else {
        return Vec::new();
    };
    pending.frontend_ready = true;
    pending.links.drain(..).collect()
}

pub fn connection_deep_links_from_args<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter().filter_map(|arg| connection_deep_link_from_arg(arg.as_ref())).collect()
}

pub fn connection_deep_link_from_arg(arg: &str) -> Option<String> {
    let trimmed = arg.trim();
    matches_deep_link_target(trimmed, CONNECTION_DEEP_LINK_PREFIX).then(|| trimmed.to_string())
}

pub fn is_app_open_deep_link(arg: &str) -> bool {
    matches_deep_link_target(arg.trim(), APP_OPEN_DEEP_LINK_PREFIX)
}

fn matches_deep_link_target(value: &str, prefix: &str) -> bool {
    let Some(rest) = value.strip_prefix(prefix) else {
        return false;
    };
    rest.is_empty() || rest.starts_with('?') || rest.starts_with('/') || rest.starts_with('#')
}

fn dedupe_links(links: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    links.into_iter().filter(|link| seen.insert(link.clone())).collect()
}
