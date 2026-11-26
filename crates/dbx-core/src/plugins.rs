//! Local-only proxy descriptor and disabled plugin-driver placeholder.
//! Third-party plugin loading, execution, and marketplace downloads have been removed.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginRuntimeProxy {
    pub proxy_type: String,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
}

impl PluginRuntimeProxy {
    pub fn socks5(host: String, port: u16, username: String, password: String) -> Self {
        Self { proxy_type: "socks5".to_string(), host, port, username, password }
    }
}

/// Uninstantiable placeholder kept so existing match arms on `PoolKind::ExternalDriver`
/// compile without any plugin runtime, process spawning, or dynamic code loading.
#[derive(Debug)]
pub struct PluginDriverSession {
    _uninstantiable: std::convert::Infallible,
}

impl PluginDriverSession {
    pub fn is_available(&self) -> bool {
        match self._uninstantiable {}
    }

    pub fn has_in_flight_request(&self) -> bool {
        match self._uninstantiable {}
    }

    pub async fn pid(&self) -> Option<u32> {
        match self._uninstantiable {}
    }

    pub fn plugin_id(&self) -> &str {
        match self._uninstantiable {}
    }

    pub fn plugin_version(&self) -> Option<&str> {
        match self._uninstantiable {}
    }

    pub fn stderr_tail_snapshot(&self) -> String {
        match self._uninstantiable {}
    }

    pub async fn invoke<T: serde::de::DeserializeOwned>(
        &self,
        _method: &str,
        _params: serde_json::Value,
    ) -> Result<T, String> {
        match self._uninstantiable {}
    }

    pub async fn invoke_with_timeout<T: serde::de::DeserializeOwned>(
        &self,
        _method: &str,
        _params: serde_json::Value,
        _timeout: Option<Duration>,
    ) -> Result<T, String> {
        match self._uninstantiable {}
    }

    pub async fn shutdown(&self) -> Result<(), String> {
        match self._uninstantiable {}
    }

    pub async fn shutdown_confirmed(&self) -> Result<(), String> {
        match self._uninstantiable {}
    }
}
