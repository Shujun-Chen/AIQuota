//! 数据模型：订阅、窗口、余额、tooltip 块。
//!
//! 与 Python 版 collect() 产出的字典一一对应。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 单个时间窗口（5 小时 / 周 / 月）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Win {
    /// 已用百分比 0-100；None 表示缺失（绝不编造成 0/100）
    #[serde(default)]
    pub percent: Option<f64>,
    #[serde(default)]
    pub used: Option<f64>,
    #[serde(default)]
    pub limit: Option<f64>,
    #[serde(default)]
    pub reset_at: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
}

/// 余额条目。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BalanceEntry {
    #[serde(default)]
    pub currency: String,
    #[serde(default)]
    pub total: Option<f64>,
    #[serde(default)]
    pub granted: Option<f64>,
    #[serde(default)]
    pub topped_up: Option<f64>,
}

/// 积分批次。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lot {
    #[serde(default)]
    pub remaining: f64,
    #[serde(default)]
    pub expire_at_ms: i64,
    #[serde(default)]
    pub granted: Option<f64>,
    #[serde(default)]
    pub credit_type: Option<String>,
}

/// 到期批次汇总。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Expiry {
    #[serde(default)]
    pub expiring_soon: f64,
    #[serde(default)]
    pub expiring_near: f64,
    #[serde(default)]
    pub earliest: Option<i64>,
    #[serde(default)]
    pub upcoming: Vec<Lot>,
    #[serde(default)]
    pub lot_count: usize,
    /// 未过期批次的 Σgranted（积分条的分母，本工具约定口径）
    #[serde(default)]
    pub granted_total: Option<f64>,
}

/// 余额集合。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    #[serde(default)]
    pub entries: Vec<BalanceEntry>,
    #[serde(default)]
    pub expiry: Option<Expiry>,
}

/// 一个订阅的抓取结果（不含 id/title/kind）。
#[derive(Debug, Clone, Default)]
pub struct Fetched {
    pub windows: BTreeMap<String, Win>,
    pub balance: Option<Balance>,
    pub source: String,
    pub model: Option<String>,
    pub notes: Vec<String>,
}

/// 一个订阅的最终结果。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub windows: BTreeMap<String, Win>,
    pub balance: Option<Balance>,
    pub ok: bool,
    pub error: Option<String>,
    pub source: String,
    pub model: Option<String>,
    pub notes: Vec<String>,
}

/// tooltip 的一行。
#[derive(Debug, Clone, Default, Serialize)]
pub struct TipRow {
    pub label: String,
    pub value: String,
    pub note: String,
    /// 只用于查三档色；None = 无色阶（余额类）
    pub used: Option<f64>,
    /// 条长（0-100）；None = 不画条
    pub fill: Option<f64>,
    /// 是否是分组标题行（harness 名 + 小计，右侧金额加粗，子行缩进）
    #[serde(default)]
    pub is_group: bool,
}

/// tooltip 的一个块（一个订阅，或「今日 Token」）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct TipBlock {
    pub title: String,
    /// 标题左侧品牌图标对应的 kind（空字符串表示不画图标）。
    #[serde(default)]
    pub icon: String,
    /// 块类型：normal（订阅，默认）/ balance（纯余额）/ token（今日 Token）。
    #[serde(default)]
    pub kind: String,
    /// 标题旁的灰字标签（如 Coding / Go / API），空字符串不显示。
    #[serde(default)]
    pub tag: String,
    /// 标题右侧的次级文本（如「余额 ¥8.42」），弱化显示。
    #[serde(default)]
    pub subtitle: String,
    /// 标题右侧的关键大数字（如最高已用 69%、今日 Token 总量 5.28亿）。
    #[serde(default)]
    pub headline: String,
    /// 大数字对应的已用百分比（用于三档着色）。
    #[serde(default)]
    pub headline_used: Option<f64>,
    pub rows: Vec<TipRow>,
    pub lines: Vec<String>,
}

/// tooltip 整体模型。
#[derive(Debug, Clone, Default, Serialize)]
pub struct TipModel {
    pub blocks: Vec<TipBlock>,
    /// 底部页脚（例如「13:12 更新」），非空时画在卡片底部的浅灰底条里。
    #[serde(default)]
    pub footer: String,
}

/// 今日 token 分组：一个调用端（harness）及其下属模型/供应商。
#[derive(Debug, Clone, Default)]
pub struct TokenGroup {
    /// 调用端名称（如 "MCode" / "Kimi Code"）
    pub source: String,
    /// 组内 (标签, token 数)，按量降序
    pub items: Vec<(String, i64)>,
    pub subtotal: i64,
}

/// 今日 token 统计。
#[derive(Debug, Clone, Default)]
pub struct TokenStats {
    pub total: i64,
    /// 按调用端分组，按小计降序
    pub groups: Vec<TokenGroup>,
}