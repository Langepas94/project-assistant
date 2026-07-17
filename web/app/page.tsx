"use client";

import { FormEvent, useMemo, useState } from "react";

type Evidence = {
  source: string;
  title: string;
  text: string;
};

const ticket = {
  id: "TICKET-1001",
  status: "Открыт",
  subject: "Не проходит авторизация через /start",
  description: "После ввода пароля бот отвечает, что пароль неверный.",
  errorCode: "AUTH_PASSWORD_REJECTED",
  failedAttempts: 3,
  lastLogin: "12 июля, 09:15",
};

const user = {
  id: "USER-42",
  name: "Анна",
  locale: "ru-RU",
  segment: "beta",
  timezone: "Europe/Moscow",
  preferences: ["Пешие маршруты", "Поездки на выходные", "Без сложных подъёмов"],
};

const knowledge: Evidence[] = [
  {
    source: "README.md",
    title: "Авторизация в Telegram",
    text: "Доступ к боту открывается командой /start и паролем из BOT_PASSWORD. После изменения переменной сервис нужно перезапустить.",
  },
  {
    source: "README.md",
    title: "Профиль пользователя",
    text: "Агент учитывает пользовательский профиль, дополнительные предпочтения и сохранённые факты только когда они релевантны запросу.",
  },
  {
    source: "README.md",
    title: "Планирование путешествий",
    text: "Агент собирает недостающие ограничения, проверяет погоду и места, сравнивает варианты и строит конкретный маршрут после выбора пользователя.",
  },
];

function retrieve(question: string) {
  const normalized = question.toLowerCase();
  if (normalized.includes("автор") || normalized.includes("парол") || normalized.includes("start")) {
    return [knowledge[0], knowledge[1]];
  }
  if (normalized.includes("маршрут") || normalized.includes("поезд") || normalized.includes("погод")) {
    return [knowledge[2], knowledge[1]];
  }
  return knowledge.slice(0, 2);
}

function composeAnswer(question: string, evidence: Evidence[]) {
  const normalized = question.toLowerCase();
  if (normalized.includes("автор") || normalized.includes("парол") || normalized.includes("start")) {
    return `У Анны отклоняется пароль на шаге /start: код ${ticket.errorCode}, уже ${ticket.failedAttempts} неудачные попытки. Последний успешный вход был ${ticket.lastLogin}, поэтому наиболее вероятно, что после этого изменился BOT_PASSWORD. Попросите Анну использовать актуальный пароль без пробелов. Если ошибка повторится, проверьте значение BOT_PASSWORD на сервере и перезапустите tg-agent. Не отправляйте пароль в тикет.`;
  }
  if (normalized.includes("маршрут") || normalized.includes("поезд") || normalized.includes("погод")) {
    return `Для ответа учтены предпочтения Анны: ${user.preferences.join(", ").toLowerCase()}. Уточните город и даты, затем проверьте погоду и предложите несколько несложных маршрутов на выходные. После выбора пользователя агент сможет построить и проверить конкретный маршрут.`;
  }
  return `В документации найдено ${evidence.length} релевантных фрагмента, но для уверенного диагноза не хватает данных. Уточните текст ошибки, время возникновения и действие пользователя перед сбоем.`;
}

export default function Home() {
  const [question, setQuestion] = useState("Почему не работает авторизация?");
  const [submittedQuestion, setSubmittedQuestion] = useState("");
  const [answer, setAnswer] = useState("");
  const [isLoading, setIsLoading] = useState(false);
  const evidence = useMemo(
    () => (submittedQuestion ? retrieve(submittedQuestion) : []),
    [submittedQuestion],
  );

  function handleSubmit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const value = question.trim();
    if (!value) return;
    setIsLoading(true);
    setSubmittedQuestion(value);
    window.setTimeout(() => {
      const retrieved = retrieve(value);
      setAnswer(composeAnswer(value, retrieved));
      setIsLoading(false);
    }, 420);
  }

  return (
    <main className="app-shell">
      <header className="topbar">
        <a className="brand" href="#top" aria-label="TripCare — главная">
          <span className="brand-mark">TC</span>
          <span>
            <strong>TripCare</strong>
            <small>Support cockpit</small>
          </span>
        </a>
        <div className="system-state">
          <span className="pulse" />
          RAG и контекст подключены
        </div>
        <div className="operator">
          <span>AT</span>
          <div>
            <strong>Оператор</strong>
            <small>Приватный доступ</small>
          </div>
        </div>
      </header>

      <section className="workspace" id="top">
        <aside className="ticket-rail" aria-label="Контекст тикета">
          <div className="section-kicker">Активный тикет</div>
          <div className="ticket-heading">
            <span className="ticket-id">{ticket.id}</span>
            <span className="status">{ticket.status}</span>
          </div>
          <h1>{ticket.subject}</h1>
          <p className="ticket-copy">{ticket.description}</p>

          <div className="signal-card">
            <span>Сигнал диагностики</span>
            <strong>{ticket.errorCode}</strong>
            <div>
              <b>{ticket.failedAttempts}</b> неудачные попытки
            </div>
          </div>

          <div className="divider" />
          <div className="section-kicker">Пользователь</div>
          <div className="user-row">
            <div className="avatar">А</div>
            <div>
              <strong>{user.name}</strong>
              <span>{user.id} · {user.segment}</span>
            </div>
          </div>
          <dl className="facts">
            <div><dt>Язык</dt><dd>{user.locale}</dd></div>
            <div><dt>Часовой пояс</dt><dd>{user.timezone}</dd></div>
            <div><dt>Последний вход</dt><dd>{ticket.lastLogin}</dd></div>
          </dl>
          <div className="preference-list">
            {user.preferences.map((preference) => <span key={preference}>{preference}</span>)}
          </div>
        </aside>

        <section className="conversation" aria-label="Работа с обращением">
          <div className="conversation-head">
            <div>
              <div className="section-kicker">AI-ассистент поддержки</div>
              <h2>Разберите обращение</h2>
            </div>
            <span className="mode-badge">Туристический агент</span>
          </div>

          <form className="question-form" onSubmit={handleSubmit}>
            <label htmlFor="question">Вопрос пользователя</label>
            <textarea
              id="question"
              value={question}
              onChange={(event) => setQuestion(event.target.value)}
              rows={4}
              placeholder="Опишите проблему пользователя"
            />
            <div className="form-footer">
              <p>Ответ будет основан на документации и данных {ticket.id}</p>
              <button type="submit" disabled={isLoading || !question.trim()}>
                {isLoading ? "Анализирую…" : "Получить ответ"}
                <span aria-hidden="true">→</span>
              </button>
            </div>
          </form>

          <section className={`answer-card ${answer ? "has-answer" : ""}`} aria-live="polite">
            <div className="answer-label">
              <span className="spark">✦</span>
              Ответ ассистента
            </div>
            {isLoading ? (
              <div className="loading-lines"><span /><span /><span /></div>
            ) : answer ? (
              <>
                <p>{answer}</p>
                <div className="answer-actions">
                  <button type="button" onClick={() => navigator.clipboard?.writeText(answer)}>Скопировать ответ</button>
                  <span>Проверено по {evidence.length} источникам</span>
                </div>
              </>
            ) : (
              <p className="empty-state">Задайте вопрос — ассистент сопоставит его с FAQ, документацией и текущим тикетом.</p>
            )}
          </section>
        </section>

        <aside className="evidence-rail" aria-label="Источники ответа">
          <div className="section-kicker">Основание ответа</div>
          <h2>RAG evidence</h2>
          <p className="rail-intro">Только релевантные фрагменты продуктовой базы.</p>
          {evidence.length ? evidence.map((item, index) => (
            <article className="evidence-card" key={`${item.title}-${index}`}>
              <div><span>0{index + 1}</span><b>{item.source}</b></div>
              <h3>{item.title}</h3>
              <p>{item.text}</p>
            </article>
          )) : (
            <div className="evidence-placeholder">
              <span>01</span><span>02</span>
              <p>Источники появятся после анализа вопроса.</p>
            </div>
          )}
          <div className="privacy-note">
            <strong>Приватный контекст</strong>
            <p>Ассистент видит только выбранный тикет и связанного пользователя.</p>
          </div>
        </aside>
      </section>
    </main>
  );
}
