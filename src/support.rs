use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct User {
    pub id: String,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub locale: Option<String>,
    #[serde(default)]
    pub segment: Option<String>,
    #[serde(default)]
    pub travel_preferences: Vec<String>,
    #[serde(default)]
    pub metadata: Value,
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

#[derive(Debug, Deserialize)]
struct SupportData {
    users: Vec<User>,
    tickets: Vec<Ticket>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct SupportContext {
    pub ticket: Ticket,
    pub user: User,
}

#[derive(Debug, Clone, Default)]
pub struct SupportStore {
    users: HashMap<String, User>,
    tickets: HashMap<String, Ticket>,
}

impl SupportStore {
    pub fn load(path: &Path) -> Result<Self> {
        let content = fs::read_to_string(path)
            .with_context(|| format!("failed to read support data: {}", path.display()))?;
        let data: SupportData = serde_json::from_str(&content)
            .with_context(|| format!("invalid support data JSON: {}", path.display()))?;
        Self::from_data(data)
    }

    fn from_data(data: SupportData) -> Result<Self> {
        let mut users = HashMap::new();
        for user in data.users {
            if user.id.trim().is_empty() {
                anyhow::bail!("support user id cannot be empty");
            }
            let id = user.id.clone();
            if users.insert(id.clone(), user).is_some() {
                anyhow::bail!("duplicate support user id: {id}");
            }
        }
        let mut tickets = HashMap::new();
        for ticket in data.tickets {
            if ticket.id.trim().is_empty() {
                anyhow::bail!("support ticket id cannot be empty");
            }
            if !users.contains_key(&ticket.user_id) {
                anyhow::bail!(
                    "support ticket {} references unknown user {}",
                    ticket.id,
                    ticket.user_id
                );
            }
            let id = ticket.id.clone();
            if tickets.insert(id.clone(), ticket).is_some() {
                anyhow::bail!("duplicate support ticket id: {id}");
            }
        }
        Ok(Self { users, tickets })
    }

    pub fn user(&self, id: &str) -> Result<&User> {
        self.users
            .get(id)
            .with_context(|| format!("support user not found: {id}"))
    }

    pub fn ticket(&self, id: &str) -> Result<&Ticket> {
        self.tickets
            .get(id)
            .with_context(|| format!("support ticket not found: {id}"))
    }

    pub fn context(&self, ticket_id: &str) -> Result<SupportContext> {
        let ticket = self.ticket(ticket_id)?.clone();
        let user = self.user(&ticket.user_id)?.clone();
        Ok(SupportContext { ticket, user })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_ticket_with_its_user() {
        let store = SupportStore::from_data(SupportData {
            users: vec![User {
                id: "user-1".to_string(),
                name: Some("Анна".to_string()),
                locale: Some("ru".to_string()),
                segment: None,
                travel_preferences: vec!["hiking".to_string()],
                metadata: Value::Null,
            }],
            tickets: vec![Ticket {
                id: "ticket-1".to_string(),
                user_id: "user-1".to_string(),
                status: "open".to_string(),
                subject: "Авторизация".to_string(),
                description: "Пароль отклонён".to_string(),
                channel: Some("telegram".to_string()),
                metadata: Value::Null,
            }],
        })
        .unwrap();

        let context = store.context("ticket-1").unwrap();

        assert_eq!(context.user.name.as_deref(), Some("Анна"));
        assert_eq!(context.ticket.user_id, "user-1");
    }

    #[test]
    fn rejects_ticket_with_unknown_user() {
        let result = SupportStore::from_data(SupportData {
            users: Vec::new(),
            tickets: vec![Ticket {
                id: "ticket-1".to_string(),
                user_id: "missing".to_string(),
                status: "open".to_string(),
                subject: "Авторизация".to_string(),
                description: "Ошибка".to_string(),
                channel: None,
                metadata: Value::Null,
            }],
        });

        assert!(result.unwrap_err().to_string().contains("unknown user"));
    }
}
