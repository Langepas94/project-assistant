use crate::model::{SupportContext, Ticket, User};
use anyhow::{Context, Result};
use serde::Deserialize;
use std::{collections::HashMap, fs, path::Path};

#[derive(Deserialize)]
struct Data {
    users: Vec<User>,
    tickets: Vec<Ticket>,
}

#[derive(Clone)]
pub struct Store {
    users: HashMap<String, User>,
    tickets: HashMap<String, Ticket>,
    users_by_telegram_id: HashMap<u64, String>,
}

impl Store {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("cannot read support data: {}", path.display()))?;
        let data: Data = serde_json::from_str(&text)
            .with_context(|| format!("invalid support data: {}", path.display()))?;
        Self::from_data(data)
    }

    fn from_data(data: Data) -> Result<Self> {
        let mut users = HashMap::new();
        let mut users_by_telegram_id = HashMap::new();
        for user in data.users {
            validate_id("user", &user.id)?;
            if user.telegram_user_id == 0 {
                anyhow::bail!("invalid Telegram user id");
            }
            let id = user.id.clone();
            if users_by_telegram_id
                .insert(user.telegram_user_id, id.clone())
                .is_some()
            {
                anyhow::bail!("duplicate Telegram user id");
            }
            if users.insert(id.clone(), user).is_some() {
                anyhow::bail!("duplicate user id: {id}");
            }
        }
        let mut tickets = HashMap::new();
        for ticket in data.tickets {
            validate_id("ticket", &ticket.id)?;
            if !users.contains_key(&ticket.user_id) {
                anyhow::bail!("ticket {} references unknown user", ticket.id);
            }
            let id = ticket.id.clone();
            if tickets.insert(id.clone(), ticket).is_some() {
                anyhow::bail!("duplicate ticket id: {id}");
            }
        }
        Ok(Self {
            users,
            tickets,
            users_by_telegram_id,
        })
    }

    pub fn context(&self, ticket_id: &str) -> Result<SupportContext> {
        let ticket = self
            .tickets
            .get(ticket_id)
            .with_context(|| format!("ticket not found: {ticket_id}"))?
            .clone();
        let user = self
            .users
            .get(&ticket.user_id)
            .context("ticket user not found")?
            .clone();
        Ok(SupportContext { ticket, user })
    }

    pub fn context_for_telegram_user(&self, telegram_user_id: u64) -> Result<SupportContext> {
        let user_id = self
            .users_by_telegram_id
            .get(&telegram_user_id)
            .context("Telegram user not found")?;
        let tickets = self
            .tickets
            .values()
            .filter(|ticket| {
                ticket.user_id == *user_id && ticket.status.eq_ignore_ascii_case("open")
            })
            .collect::<Vec<_>>();
        match tickets.as_slice() {
            [ticket] => self.context(&ticket.id),
            [] => anyhow::bail!("active ticket not found"),
            _ => anyhow::bail!("multiple active tickets found"),
        }
    }
}

fn validate_id(kind: &str, value: &str) -> Result<()> {
    if value.trim().is_empty() || value.len() > 128 {
        anyhow::bail!("invalid {kind} id");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn joins_ticket_and_user() {
        let store = Store::from_data(Data {
            users: vec![
                User {
                    id: "U-1".into(),
                    telegram_user_id: 101,
                    locale: Some("ru-RU".into()),
                    segment: None,
                    attributes: Value::Null,
                },
                User {
                    id: "U-2".into(),
                    telegram_user_id: 202,
                    locale: Some("ru-RU".into()),
                    segment: None,
                    attributes: Value::Null,
                },
            ],
            tickets: vec![
                Ticket {
                    id: "T-1".into(),
                    user_id: "U-1".into(),
                    status: "open".into(),
                    subject: "Вход".into(),
                    description: "Не получается войти".into(),
                    channel: None,
                    metadata: Value::Null,
                },
                Ticket {
                    id: "T-2".into(),
                    user_id: "U-2".into(),
                    status: "open".into(),
                    subject: "Маршрут".into(),
                    description: "Не сохраняется маршрут".into(),
                    channel: None,
                    metadata: Value::Null,
                },
            ],
        })
        .unwrap();

        assert_eq!(store.context("T-1").unwrap().user.id, "U-1");
        assert_eq!(
            store.context_for_telegram_user(101).unwrap().ticket.id,
            "T-1"
        );
        assert_eq!(
            store.context_for_telegram_user(202).unwrap().ticket.id,
            "T-2"
        );
    }
}
