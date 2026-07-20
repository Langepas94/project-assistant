const question = document.querySelector('#question');
const command = document.querySelector('#command');
const commandMenu = document.querySelector('#commandMenu');
const answer = document.querySelector('#answer');
const evidence = document.querySelector('#evidence');
const sources = document.querySelector('#sources');
const sourceCount = document.querySelector('#sourceCount');
const branch = document.querySelector('#branch');
const commit = document.querySelector('#commit');
const projectName = document.querySelector('#projectName');
const brandProject = document.querySelector('#brandProject');
const connectionMode = document.querySelector('#connectionMode');
const reviewsSection = document.querySelector('#reviewsSection');
const reviews = document.querySelector('#reviews');
const refreshReviews = document.querySelector('#refreshReviews');
const workPlan = document.querySelector('#workPlan');
const workSummary = document.querySelector('#workSummary');
const workTools = document.querySelector('#workTools');
const workFiles = document.querySelector('#workFiles');
const workDiff = document.querySelector('#workDiff');
const applyWork = document.querySelector('#applyWork');
const cancelWork = document.querySelector('#cancelWork');
const commands = [
  { name: '/help', description: 'Ответить по README, docs и текущему состоянию проекта', template: '/help ' }
];
let activeCommand = 0;
let approvalToken = null;

question.addEventListener('submit', async event => {
  event.preventDefault();
  hideCommandMenu();
  hideWorkPlan();
  const value = command.value.trim();
  if (!value) {
    command.focus();
    return;
  }
  const button = question.querySelector('button[type="submit"]');
  button.disabled = true;
  answer.className = 'answer-card loading';
  answer.textContent = value.startsWith('/work')
    ? 'Исследую файлы проекта через MCP и готовлю воспроизводимый результат…'
    : 'Проверяю GitHub, документацию и состояние проекта через MCP…';
  try {
    if (value.startsWith('/work')) {
      await submitWork(value);
    } else {
      await submitHelp(value);
    }
  } catch (error) {
    answer.className = 'answer-card';
    answer.innerHTML = `<p class="error">${escapeHtml(error.message)}</p>`;
  } finally {
    button.disabled = false;
  }
});

async function submitHelp(value) {
  const body = await requestJson('/api/help', { command: value });
  answer.className = 'answer-card';
  answer.textContent = body.answer;
  branch.textContent = body.branch;
  commit.textContent = body.documentation_commit.slice(0, 12);
  renderSources(body.sources);
}

async function submitWork(value) {
  const body = await requestJson('/api/work/plan', { command: value });
  const prepared = body.prepared;
  answer.className = 'answer-card';
  if (prepared.result === 'search') {
    const items = prepared.matches.map(item => `${item.path}:${item.line}  ${item.text}`);
    answer.textContent = `${prepared.summary}\n\n${items.join('\n') || 'Совпадений нет'}`;
    renderWorkActivity(prepared);
    return;
  }
  approvalToken = body.approval_token;
  answer.textContent = prepared.summary;
  workPlan.hidden = false;
  workSummary.textContent = prepared.summary;
  workTools.textContent = prepared.tools.join(' → ');
  workFiles.textContent = prepared.files_read.join(', ') || 'нет';
  workDiff.textContent = prepared.diff;
  applyWork.hidden = !approvalToken;
  cancelWork.hidden = !approvalToken;
}

function renderWorkActivity(prepared) {
  workPlan.hidden = false;
  workSummary.textContent = prepared.summary;
  workTools.textContent = prepared.tools.join(' → ');
  workFiles.textContent = prepared.files_read.join(', ') || 'нет';
  workDiff.textContent = prepared.analysis
    .map(item => `${item.path}: ${item.matches} совпадений, ${item.lines} строк прочитано`)
    .join('\n');
  applyWork.hidden = true;
  cancelWork.hidden = true;
}

applyWork.addEventListener('click', async () => {
  if (!approvalToken) return;
  applyWork.disabled = true;
  cancelWork.disabled = true;
  try {
    const body = await requestJson('/api/work/apply', { approval_token: approvalToken });
    approvalToken = null;
    answer.className = 'answer-card';
    answer.textContent = body.result.changed
      ? `Файл ${body.result.path} сохранён.\n\n${body.result.diff}`
      : `Файл ${body.result.path} уже был актуален.`;
    hideWorkPlan();
  } catch (error) {
    approvalToken = null;
    answer.className = 'answer-card';
    answer.innerHTML = `<p class="error">${escapeHtml(error.message)}</p>`;
    hideWorkPlan();
  } finally {
    applyWork.disabled = false;
    cancelWork.disabled = false;
  }
});

cancelWork.addEventListener('click', async () => {
  const token = approvalToken;
  cancelWork.disabled = true;
  try {
    if (token) await requestJson('/api/work/cancel', { approval_token: token });
    hideWorkPlan();
    answer.className = 'answer-card';
    answer.textContent = 'Изменения отменены. Файлы не записывались.';
  } catch (error) {
    hideWorkPlan();
    answer.className = 'answer-card';
    answer.innerHTML = `<p class="error">${escapeHtml(error.message)}</p>`;
  } finally {
    cancelWork.disabled = false;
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

function hideWorkPlan() {
  workPlan.hidden = true;
  approvalToken = null;
}

function renderSources(items) {
  evidence.hidden = false;
  sourceCount.textContent = `${items.length} фрагментов`;
  sources.innerHTML = items.map((item, index) => `<details class="source-card"><summary>${String(index + 1).padStart(2, '0')} · ${escapeHtml(item.source)}</summary><p>${escapeHtml(item.text.slice(0, 500))}${item.text.length > 500 ? '…' : ''}</p></details>`).join('');
}

async function loadCapabilities() {
  try {
    const response = await fetch('/api/capabilities');
    const body = await response.json();
    projectName.textContent = body.project;
    brandProject.textContent = body.project;
    connectionMode.textContent = body.github ? 'GitHub RAG + MCP' : 'Local files + MCP';
    if (!body.github) reviewsSection.hidden = true;
    if (!body.local_work) return;
    commands.push({ name: '/work', description: 'Исследовать файлы, подготовить diff и применить подтверждённую запись', template: '/work ' });
    document.querySelectorAll('[data-local-work]').forEach(item => { item.hidden = false; });
  } catch (_) {
    document.querySelectorAll('[data-local-work]').forEach(item => { item.hidden = true; });
  }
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

async function requestJson(url, payload) {
  const response = await fetch(url, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload)
  });
  const body = await response.json();
  if (!response.ok) throw new Error(body.error || 'Ошибка сервера');
  return body;
}

function escapeHtml(value) {
  return String(value).replace(/[&<>'"]/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', "'": '&#39;', '"': '&quot;' })[character]);
}

command.focus();
loadCapabilities().then(() => {
  if (!reviewsSection.hidden) loadReviews();
});
