use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct User {
    pub id: String,
    pub telegram_user_id: u64,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub segment: Option<String>,
    #[serde(default)]
    pub attributes: Value,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Ticket {
    pub id: String,
    pub user_id: String,
    pub status: String,
    pub subject: String,
    pub description: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub metadata: Value,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SupportContext {
    pub ticket: Ticket,
    pub user: User,
}
