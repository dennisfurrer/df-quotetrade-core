// WARNING: Proof of concept only. The author has not verified or audited this code, its integration with Quote.Trade, or Quote.Trade itself, including their security. Not an endorsement of Quote.Trade, its founders or their technology. Use at your own risk.
//! The platform's status (`GET /api/status`): whether it is up, its clock, its contracts and what
//! it has turned on.

use serde::Deserialize;

use crate::client::{ApiError, Call, Transport, read};

/// The platform's status.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `operational` when it is up.
    pub system: String,
    /// The venue's clock, unix ms.
    pub server_time: u64,
    #[serde(default)]
    pub contracts: Contracts,
    #[serde(default)]
    pub features: Features,
}

impl Status {
    #[must_use]
    pub fn is_operational(&self) -> bool {
        self.system.eq_ignore_ascii_case("operational")
    }
}

/// Where the venue's contracts are, as links to an explorer.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct Contracts {
    /// The PositionManager, on Polygon: where positions are published.
    #[serde(rename = "positionManager", default)]
    pub position_manager: Option<String>,
}

/// What the deployment has turned on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub struct Features {
    #[serde(default)]
    pub leveraged_trading: bool,
    #[serde(default)]
    pub dark_pool_mode: bool,
    #[serde(default)]
    pub bridge_required: bool,
}

/// `GET /api/status`.
#[must_use]
pub fn status_call() -> Call {
    Call::get("/status")
}

/// The platform's status.
pub async fn status(transport: &impl Transport) -> Result<Status, ApiError> {
    read(transport, status_call()).await
}
