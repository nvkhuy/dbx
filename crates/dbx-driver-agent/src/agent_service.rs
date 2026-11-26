//! Offline-only stub replacing remote driver/agent downloads.
//! Online registry fetches and third-party artifact downloads are disabled.

use crate::agent_manager::AgentManager;

pub async fn ensure_agent_driver_ready(agent_manager: &AgentManager, db_type: &str) -> Result<(), String> {
    if agent_manager.is_driver_installed(db_type) {
        return Ok(());
    }
    Err(format!(
        "Online driver downloads are disabled in local-only mode (requested driver: '{db_type}')."
    ))
}

pub async fn ensure_sqlite_worker_driver_ready(agent_manager: &AgentManager) -> Result<(), String> {
    ensure_agent_driver_ready(agent_manager, "sqlite-worker").await
}
