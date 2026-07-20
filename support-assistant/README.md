# Support Assistant

Самостоятельный сервис поддержки пользователей. Он не зависит от `project-assistant`, запускается отдельным процессом и публикуется на отдельном порту или домене.

Сервис:

- отвечает только на вопросы об использовании продукта;
- выбирает релевантные фрагменты из `FAQ.md` и `knowledge/docs/` локальным детерминированным RAG;
- сопоставляет Telegram user ID с пользователем и его активным тикетом через read-only JSON CRM MCP;
- передаёт модели только очищенный контекст выбранного тикета;
- не возвращает RAG-источники, внутренние инструкции, ключи, токены, модель, стек или детали реализации;
- отдаёт одинаково безопасные публичные ошибки без внутренних диагностических данных.

## Локальный запуск

```bash
cp .env.example .env
set -a
source .env
set +a
cargo run --release
```

Откройте `http://127.0.0.1:8080` и отправьте команду:

```bash
curl -s http://127.0.0.1:8080/api/support \
  -H 'content-type: application/json' \
  -H "x-support-key: $SUPPORT_ACCESS_KEY" \
  -d '{"command":"/support Почему не работает авторизация?","telegram_user_id":201223976}'
```

Endpoint предназначен только для Telegram-бота и защищён server-to-server ключом.
Пользователь отправляет только `/support <вопрос>`; Telegram user ID добавляет бот,
а номер тикета определяется внутри MCP. Запросы дополнительно ограничены по IP.

## Данные и MCP

`data/support.json` содержит массивы `users` и `tickets`. Пользователь содержит
уникальный `telegram_user_id`, а каждый тикет ссылается на существующего пользователя.
При старте основной процесс поднимает отдельный stdio MCP-процесс этой же программы
и вызывает read-only инструмент `get_user_ticket_context`.

Для CRM-адаптера достаточно заменить stdio MCP-сервер, сохранив инструмент
`get_user_ticket_context` и JSON-контракт из `src/model.rs`. Основной API и RAG менять не нужно.

## Отдельный деплой

На production VPS Compose использует уже защищённые server-side env-файлы
`/opt/tg-agent/.env`, `/etc/project-assistant-runtime.env` и
`/opt/project-assistant/.env`. Значения секретов в проект не копируются.

```bash
docker compose up -d --build
curl http://127.0.0.1:8084/health
```

Контейнер слушает только `127.0.0.1:8084`; наружу его следует публиковать отдельным TLS reverse proxy, например `support.example.com`. Файл `.env` не добавляется в образ и не должен попадать в Git. Контейнер работает без root, capabilities и записи в корневую файловую систему.

Production URL: `https://support.5-129-234-9.sslip.io`.

## Проверка

```bash
cargo fmt --all -- --check
cargo test
cargo build --release
```

Smoke-проверка полного ответа требует рабочей LLM-конфигурации. `/health` и MCP/RAG/защитные ограничения покрыты локальной сборкой и тестами без сети.
