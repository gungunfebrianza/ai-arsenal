pub mod antigravity;
pub mod claude;
pub mod codex;

use std::future::Future;
use std::pin::Pin;

use crate::models::{AppSettings, ProviderSnapshot};

/// Extensible trait for live AI usage providers.
/// Add future live monitors by implementing this trait and registering them in
/// `build_live_providers`.
pub trait UsageProvider: Send + Sync {
    #[allow(dead_code)]
    fn id(&self) -> &'static str;

    fn fetch<'a>(
        &'a self,
        settings: &'a AppSettings,
    ) -> Pin<Box<dyn Future<Output = ProviderSnapshot> + Send + 'a>>;
}

pub fn build_live_providers() -> Vec<Box<dyn UsageProvider>> {
    vec![
        Box::new(antigravity::AntigravityProvider),
        Box::new(codex::CodexProvider),
        Box::new(claude::ClaudeProvider),
    ]
}
