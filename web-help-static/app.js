const question = document.querySelector('#question');
const command = document.querySelector('#command');
const commandMenu = document.querySelector('#commandMenu');
const answer = document.querySelector('#answer');
const evidence = document.querySelector('#evidence');
const sources = document.querySelector('#sources');
const sourceCount = document.querySelector('#sourceCount');
const branch = document.querySelector('#branch');
const commit = document.querySelector('#commit');
const reviews = document.querySelector('#reviews');
const refreshReviews = document.querySelector('#refreshReviews');
const commands = [
  { name: '/help', description: 'Ответить по README, docs и текущему состоянию проекта', template: '/help ' }
];
let activeCommand = 0;

question.addEventListener('submit', async event => {
  event.preventDefault();
  hideCommandMenu();
  const value = command.value.trim();
  if (!value) {
    command.focus();
    return;
  }
  const button = question.querySelector('button[type="submit"]');
  button.disabled = true;
  answer.className = 'answer-card loading';
  answer.textContent = 'Проверяю GitHub, документацию и состояние проекта через MCP…';
  try {
    const response = await fetch('/api/help', {
      method: 'POST',
      headers: {
        'content-type': 'application/json'
      },
      body: JSON.stringify({ command: value })
    });
    const body = await response.json();
    if (!response.ok) throw new Error(body.error || 'Ошибка сервера');
    answer.className = 'answer-card';
    answer.textContent = body.answer;
    branch.textContent = body.branch;
    commit.textContent = body.documentation_commit.slice(0, 12);
    renderSources(body.sources);
  } catch (error) {
    answer.className = 'answer-card';
    answer.innerHTML = `<p class="error">${escapeHtml(error.message)}</p>`;
  } finally {
    button.disabled = false;
  }
});

command.addEventListener('input', () => {
  const value = command.value.trimStart();
  const token = value.split(/\s/, 1)[0];
  if (value.startsWith('/') && !value.includes(' ')) {
    renderCommandMenu(commands.filter(item => item.name.startsWith(token)));
  } else {
    hideCommandMenu();
  }
});

command.addEventListener('keydown', event => {
  if (commandMenu.hidden) return;
  const options = [...commandMenu.querySelectorAll('.command-option')];
  if (!options.length) return;
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault();
    activeCommand = (activeCommand + (event.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length;
    updateActiveCommand(options);
  } else if (event.key === 'Enter' || event.key === 'Tab') {
    event.preventDefault();
    chooseCommand(options[activeCommand].dataset.template);
  } else if (event.key === 'Escape') {
    hideCommandMenu();
  }
});

document.querySelectorAll('[data-prompt]').forEach(button => {
  button.addEventListener('click', () => {
    command.value = button.dataset.prompt;
    command.focus();
    hideCommandMenu();
  });
});

refreshReviews.addEventListener('click', loadReviews);

document.addEventListener('click', event => {
  if (!commandMenu.contains(event.target) && event.target !== command) hideCommandMenu();
});

function renderCommandMenu(items) {
  activeCommand = 0;
  commandMenu.innerHTML = items.map((item, index) => `<button class="command-option${index === 0 ? ' active' : ''}" type="button" role="option" aria-selected="${index === 0}" data-template="${item.template}"><code>${item.name}</code><span>${item.description}</span></button>`).join('');
  commandMenu.hidden = items.length === 0;
  commandMenu.querySelectorAll('.command-option').forEach(option => {
    option.addEventListener('click', () => chooseCommand(option.dataset.template));
  });
}

function updateActiveCommand(options) {
  options.forEach((option, index) => {
    option.classList.toggle('active', index === activeCommand);
    option.setAttribute('aria-selected', index === activeCommand);
  });
}

function chooseCommand(template) {
  command.value = template;
  hideCommandMenu();
  command.focus();
}

function hideCommandMenu() {
  commandMenu.hidden = true;
}

function renderSources(items) {
  evidence.hidden = false;
  sourceCount.textContent = `${items.length} фрагментов`;
  sources.innerHTML = items.map((item, index) => `<details class="source-card"><summary>${String(index + 1).padStart(2, '0')} · ${escapeHtml(item.source)}</summary><p>${escapeHtml(item.text.slice(0, 500))}${item.text.length > 500 ? '…' : ''}</p></details>`).join('');
}

async function loadReviews() {
  refreshReviews.disabled = true;
  reviews.innerHTML = '<p class="empty-state">Проверяю PR-комментарии в GitHub…</p>';
  try {
    const response = await fetch('/api/reviews');
    const body = await response.json();
    if (!response.ok) throw new Error(body.error || 'Ошибка сервера');
    renderReviews(body.reviews);
  } catch (error) {
    reviews.innerHTML = `<p class="error">${escapeHtml(error.message)}</p>`;
  } finally {
    refreshReviews.disabled = false;
  }
}

function renderReviews(items) {
  if (!items.length) {
    reviews.innerHTML = '<p class="empty-state">Для последних PR пока нет AI-review. Создайте PR или напишите в нём <code>/ai-review</code>.</p>';
    return;
  }
  reviews.innerHTML = items.map(item => `<article class="review-card"><div class="review-head"><div><span>PR #${item.number}</span><h3>${escapeHtml(item.title)}</h3></div><a href="${escapeHtml(item.url)}" target="_blank" rel="noreferrer">Открыть в GitHub</a></div><div class="review-meta"><span>commit ${escapeHtml(item.head_sha.slice(0, 12))}</span><span>${escapeHtml(new Date(item.updated_at).toLocaleString('ru-RU'))}</span></div><pre>${escapeHtml(item.review)}</pre></article>`).join('');
}

function escapeHtml(value) {
  return String(value).replace(/[&<>'"]/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', "'": '&#39;', '"': '&quot;' })[character]);
}

command.focus();
loadReviews();
