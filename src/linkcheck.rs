//! Port for checking the availability of link artifacts.
//!
//! The kernel defines WHAT it means for a link to be “available,” but does not make network
//! requests itself: the implementation (the `linkcheck` plugin) brings in an HTTP client with a TLS
//! stack, which a project whose artifacts are files rather than links doesn't need. The
//! implementation used to live here, which meant reqwest+rustls were compiled into every platform
//! project.
use serde::Serialize;

/// Link availability status.
#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkHealth {
    /// Response received with a 2xx/3xx status code.
    Ok,
    /// Response received with an error status code.
    Broken,
    /// Host is not responding or cannot be resolved.
    Unreachable,
    /// Timed out.
    Timeout,
    /// Address forbidden by policy (private network, unsupported scheme)—see SSRF.
    Blocked,
}

/// Result of checking a single link.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct LinkCheck {
    pub status: LinkHealth,
    /// HTTP status code, if a response was received.
    pub http_code: Option<u16>,
}

#[async_trait::async_trait]
pub trait LinkChecker: Send + Sync {
    /// Whether checking is enabled (`DISABLE_LINK_CHECK` in the implementation).
    fn enabled(&self) -> bool;

    /// Check a single URL. The implementation must protect against SSRF: the user supplies the URL,
    /// but the server makes the request.
    async fn check_url(&self, url: &str) -> LinkCheck;
}

crate::port!(dyn LinkChecker, "LinkCheck");

/// Whether link checking is enabled in the application (the plugin may not be connected).
pub fn enabled(p: &crate::AppState) -> bool {
    p.get::<dyn LinkChecker>().is_some_and(|c| c.enabled())
}
