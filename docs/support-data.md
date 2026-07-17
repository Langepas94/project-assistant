# Support Data

User and ticket context can be supplied through a local JSON file. The file is
loaded by the stdio MCP server and exposed through read-only tools. The LLM does
not receive the complete dataset: `/support` requests only the selected ticket
and its linked user.

## Schema

```json
{
  "users": [
    {
      "id": "USER-42",
      "name": "Анна",
      "locale": "ru-RU",
      "segment": "beta",
      "travel_preferences": ["пешие маршруты"],
      "metadata": {"timezone": "Europe/Moscow"}
    }
  ],
  "tickets": [
    {
      "id": "TICKET-1001",
      "user_id": "USER-42",
      "status": "open",
      "subject": "Не проходит авторизация",
      "description": "Бот отклоняет пароль",
      "channel": "telegram",
      "metadata": {"error_code": "AUTH_PASSWORD_REJECTED"}
    }
  ]
}
```

Required user fields are `id`. Required ticket fields are `id`, `user_id`,
`status`, `subject` and `description`. A ticket must reference an existing user.
Duplicate identifiers and broken references stop startup with an actionable
error. Optional `metadata` accepts product-specific diagnostic fields but must
not contain passwords, API keys or raw credentials.

## MCP Tools

- `get_ticket` reads one ticket by `ticket_id`.
- `get_user` reads one user by `user_id`.
- `get_ticket_context` joins one ticket with its linked user.

All tools are read-only. A production CRM adapter can implement the same tool
contracts without changing RAG or support orchestration.
