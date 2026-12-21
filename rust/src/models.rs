use chrono::{DateTime, Utc};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum ProviderId {
    OpenCode,
    Kimi,
    MiniMax,
    Glm,
    OpenDesign,
    DeepSeek,
}

impl ProviderId {
    /// Providers surfaced in the panel and counted in the menu bar summary.
    pub const DISPLAYED: [ProviderId; 4] = [
        ProviderId::OpenCode,
        ProviderId::Kimi,
        ProviderId::MiniMax,
        ProviderId::DeepSeek,
    ];

    pub fn raw(self) -> &'static str {
        match self {
            ProviderId::OpenCode => "opencode",
            ProviderId::Kimi => "kimi",
            ProviderId::MiniMax => "minimax",
            ProviderId::Glm => "glm",
            ProviderId::OpenDesign => "opendesign",
            ProviderId::DeepSeek => "deepseek",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            ProviderId::OpenCode => "OpenCode Go",
            ProviderId::Kimi => "Kimi",
            ProviderId::MiniMax => "MiniMax",
            ProviderId::Glm => "GLM",
            ProviderId::OpenDesign => "OpenDesign",
            ProviderId::DeepSeek => "DeepSeek",
        }
    }

    /// Only GLM is still estimated from the local usage database.
    pub fn is_local_usage(self) -> bool {
        self == ProviderId::Glm
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SnapshotKind {
    Remote,
    Local,
}

#[derive(Clone, Debug)]
pub struct QuotaWindow {
    pub id: String,
    pub label: String,
    /// Remaining percentage, 0...100.
    pub remaining: f64,
    pub resets_at: Option<DateTime<Utc>>,
    /// Set when the quota is an amount rather than a percentage (MiniMax credits,
    /// DeepSeek balance). Such rows show this text and never draw a bar.
    pub display_text: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct LocalUsageStats {
    pub calls: i64,
    pub input_tokens: i64,
    pub output_tokens: i64,
    pub cache_read_tokens: i64,
    pub last_call: Option<DateTime<Utc>>,
}

impl LocalUsageStats {
    pub fn total_tokens(&self) -> i64 {
        self.input_tokens + self.output_tokens + self.cache_read_tokens
    }
}

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub id: ProviderId,
    pub kind: SnapshotKind,
    /// Lowest remaining percentage across quota windows for remote providers.
    pub remaining: Option<f64>,
    pub windows: Vec<QuotaWindow>,
    pub subtitle: String,
    pub detail_lines: Vec<String>,
    pub local: Option<LocalUsageStats>,
    pub error: Option<String>,
    /// Standalone amount for balance-style providers (DeepSeek 余额).
    pub amount_text: Option<String>,
}

impl Snapshot {
    pub fn placeholder(id: ProviderId) -> Snapshot {
        Snapshot {
            id,
            kind: if id.is_local_usage() { SnapshotKind::Local } else { SnapshotKind::Remote },
            remaining: None,
            windows: Vec::new(),
            subtitle: if id.is_local_usage() { "本地实测 · 非官方额度".to_string() } else { "正在读取…".to_string() },
            detail_lines: Vec::new(),
            local: None,
            error: None,
            amount_text: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum FetchError {
    Missing(String),
    Http(u16, String),
    Decode(String),
    Network(String),
    Other(String),
}

impl FetchError {
    pub fn message(&self) -> String {
        match self {
            FetchError::Missing(text) => text.clone(),
            FetchError::Http(status, _) => match status {
                401 => "认证失败 (401)，凭据已失效".to_string(),
                403 => "请求被拒绝 (403)".to_string(),
                404 => "接口不存在 (404)".to_string(),
                429 => "请求过于频繁 (429)".to_string(),
                500..=599 => format!("服务端错误 ({})", status),
                other => format!("请求失败 ({})", other),
            },
            FetchError::Decode(text) => text.clone(),
            FetchError::Network(_) => "网络不可达".to_string(),
            FetchError::Other(text) => text.clone(),
        }
    }
}
