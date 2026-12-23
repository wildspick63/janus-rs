(() => {
  'use strict';

  const $ = (id) => document.getElementById(id);

  const state = {
    board: null,
    events: [],
    seenEventIds: new Set(),
    expandedTasks: new Set(),
    sse: null,
    sseStatus: 'connecting',
  };

  function esc(value) {
    return String(value ?? '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  function shortId(id) {
    if (!id) return '—';
    const s = String(id);
    return s.length > 10 ? s.slice(0, 8) : s;
  }

  function fmtTime(iso) {
    if (!iso) return '—';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return String(iso);
    const diff = Date.now() - d.getTime();
    const abs = diff < 0 ? 0 : diff;
    const sec = Math.floor(abs / 1000);
    if (sec < 60) return sec + 's ago';
    const min = Math.floor(sec / 60);
    if (min < 60) return min + 'm ago';
    const hr = Math.floor(min / 60);
    if (hr < 24) return hr + 'h ago';
    return d.toLocaleString([], { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit' });
  }

  function setText(id, value) {
    const el = $(id);
    if (el) el.textContent = value;
  }

  function setHealth(ok, text) {
    const dot = $('health-dot');
    const label = $('health-text');
    if (dot) {
      dot.className = 'dot ' + (ok ? 'dot-ok' : 'dot-err');
    }
    if (label) label.textContent = text;
  }

  function setMsg(id, text, kind) {
    const el = $(id);
    if (!el) return;
    el.textContent = text;
    el.className = 'form-msg' + (kind ? ' ' + kind : '');
  }

  function tickClock() {
    setText('clock', new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }));
  }

  async function fetchJSON(url, options) {
    const res = await fetch(url, {
      headers: { 'Content-Type': 'application/json' },
      ...(options || {}),
    });
    const text = await res.text();
    let data = null;
    try {
      data = text ? JSON.parse(text) : null;
    } catch (_) {
      data = null;
    }
    if (!res.ok) {
      const msg = (data && (data.error || data.message)) || ('Request failed (' + res.status + ')');
      throw new Error(msg);
    }
    return data;
  }

  function mergeEvents(incoming) {
    let added = false;
    for (const ev of incoming || []) {
      if (!ev || !ev.id || state.seenEventIds.has(ev.id)) continue;
      state.seenEventIds.add(ev.id);
      state.events.push(ev);
      added = true;
    }
    if (added) {
      state.events.sort((a, b) => {
        const ta = new Date(a.createdAt || 0).getTime();
        const tb = new Date(b.createdAt || 0).getTime();
        return tb - ta;
      });
      if (state.events.length > 50) {
        const dropped = state.events.splice(50);
        for (const d of dropped) state.seenEventIds.delete(d.id);
      }
    }
    return added;
  }

  function renderStats(board) {
    const stats = board.stats || {};
    const agents = stats.agents || {};
    const tasks = stats.tasks || {};
    const providers = board.providers || [];
    const harnesses = board.harnesses || [];
    const agentList = board.agents || [];
    const taskList = board.tasks || [];

    setText('stat-agents', String(agents.total ?? agentList.length));
    setText('stat-agents-meta', (agents.running ?? 0) + ' running / ' + (agents.idle ?? 0) + ' idle');
    setText('stat-tasks', String(tasks.total ?? taskList.length));
    setText('stat-tasks-meta', (tasks.completed ?? 0) + ' done / ' + (tasks.failed ?? 0) + ' failed');
    setText('stat-providers', String(providers.length));
    setText('stat-harnesses', String(harnesses.length));
  }

  function renderAgents(agents) {
    const root = $('agent-grid');
    if (!root) return;
    if (!agents || agents.length === 0) {
      root.innerHTML = '<div class="empty">No agents yet. Create one below.</div>';
      return;
    }
    root.innerHTML = agents.map((a) => {
      const status = String(a.status || 'offline');
      const name = esc(a.name || 'unnamed');
      const id = esc(shortId(a.id));
      const fullId = esc(a.id || '');
      const model = esc(a.modelId || 'no model');
      const desc = esc(a.description || 'No description');
      const statusClass = esc(status);
      return '' +
        '<article class="agent-card">' +
          '<div class="agent-head">' +
            '<span class="status-dot status-' + statusClass + '" title="' + statusClass + '"></span>' +
            '<div class="agent-name">' + name + '</div>' +
          '</div>' +
          '<div class="agent-meta">' +
            '<span class="agent-id" title="' + fullId + '">' + id + '</span>' +
            '<span class="status-pill status-pill-' + statusClass + '">' + statusClass + '</span>' +
          '</div>' +
          '<div class="agent-model">' + model + '</div>' +
          '<div class="agent-desc">' + desc + '</div>' +
        '</article>';
    }).join('');
  }

  function renderTasks(tasks) {
    const root = $('task-list');
    if (!root) return;
    if (!tasks || tasks.length === 0) {
      root.innerHTML = '<div class="empty">No tasks yet.</div>';
      return;
    }
    root.innerHTML = tasks.map((t) => {
      const status = String(t.status || 'pending');
      const statusClass = esc(status);
      const id = String(t.id || '');
      const open = state.expandedTasks.has(id);
      const agent = t.agentId ? shortId(t.agentId) : 'unassigned';
      const when = fmtTime(t.finishedAt || t.createdAt);
      const title = esc(t.title || '(untitled)');
      const prompt = esc(t.prompt || '');
      const output = esc(t.output || '');
      const err = esc(t.error || '');
      const hasDetails = Boolean(t.prompt || t.output || t.error);

      let details = '';
      if (t.prompt) {
        details += '<div class="task-block"><div class="task-label">PROMPT</div><pre class="task-pre">' + prompt + '</pre></div>';
      }
      if (t.output) {
        details += '<div class="task-block"><div class="task-label">OUTPUT</div><pre class="task-pre">' + output + '</pre></div>';
      }
      if (t.error) {
        details += '<div class="task-block"><div class="task-label">ERROR</div><pre class="task-pre task-pre-err">' + err + '</pre></div>';
      }
      if (!hasDetails) {
        details += '<div class="task-block"><div class="task-label">DETAILS</div><pre class="task-pre">No details.</pre></div>';
      }

      return '' +
        '<div class="task-row' + (open ? ' is-open' : '') + '" data-task-id="' + esc(id) + '">' +
          '<button class="task-main" type="button" data-task-toggle="' + esc(id) + '" aria-expanded="' + (open ? 'true' : 'false') + '">' +
            '<span class="status-dot status-' + statusClass + '" title="' + statusClass + '"></span>' +
            '<span class="task-title">' + title + '</span>' +
            '<span class="task-badge status-pill status-pill-' + statusClass + '">' + statusClass + '</span>' +
            '<span class="task-agent">' + esc(agent) + '</span>' +
            '<span class="task-time" title="' + esc(t.createdAt || '') + '">' + esc(when) + '</span>' +
          '</button>' +
          '<div class="task-details"' + (open ? '' : ' hidden') + '>' + details + '</div>' +
        '</div>';
    }).join('');

    root.querySelectorAll('[data-task-toggle]').forEach((btn) => {
      btn.addEventListener('click', () => {
        const id = btn.getAttribute('data-task-toggle');
        if (!id) return;
        if (state.expandedTasks.has(id)) state.expandedTasks.delete(id);
        else state.expandedTasks.add(id);
        const row = btn.closest('.task-row');
        const details = row ? row.querySelector('.task-details') : null;
        const isOpen = state.expandedTasks.has(id);
        if (row) row.classList.toggle('is-open', isOpen);
        if (details) details.hidden = !isOpen;
        btn.setAttribute('aria-expanded', isOpen ? 'true' : 'false');
      });
    });
  }

  function renderEvents() {
    const root = $('events-list');
    if (!root) return;
    if (!state.events.length) {
      root.innerHTML = '<div class="empty">No events yet.</div>';
      return;
    }
    root.innerHTML = state.events.slice(0, 50).map((ev) => {
      const level = String(ev.level || 'info').toLowerCase();
      const when = fmtTime(ev.createdAt);
      const msg = esc(ev.message || '');
      const metaParts = [];
      if (ev.taskId) metaParts.push('task:' + shortId(ev.taskId));
      if (ev.agentId) metaParts.push('agent:' + shortId(ev.agentId));
      const meta = metaParts.join(' ');
      return '' +
        '<div class="event-row">' +
          '<span class="event-time">' + esc(when) + '</span>' +
          '<span class="event-level event-level-' + esc(level) + '">' + esc(level) + '</span>' +
          '<span class="event-msg">' + msg + '</span>' +
          (meta ? '<span class="event-meta">' + esc(meta) + '</span>' : '') +
        '</div>';
    }).join('');
  }

  async function refreshBoard() {
    try {
      const board = await fetchJSON('/api/board');
      state.board = board;
      renderStats(board);
      renderAgents(board.agents || []);
      renderTasks(board.tasks || []);
      if (mergeEvents(board.events || [])) {
        renderEvents();
      } else if ((board.events || []).length === 0 && state.events.length === 0) {
        renderEvents();
      } else {
        // Ensure events reflect latest board snapshot if nothing new was added
        // but we still want to keep the list stable; no-op.
        renderEvents();
      }
      setHealth(true, 'connected');
      setText('footer-meta', 'local control plane · synced ' + new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' }));
    } catch (err) {
      setHealth(false, 'offline');
      setText('footer-meta', 'offline · ' + (err && err.message ? err.message : 'fetch failed'));
      showInlineError('board', err);
    }
  }

  function showInlineError(scope, err) {
    // Keep board errors non-intrusive: health/footer already show it.
    // This exists as a single place to extend if needed.
    void scope;
    void err;
  }

  function setSseStatus(text) {
    state.sseStatus = text;
    setText('events-status', 'sse: ' + text);
  }

  function connectSSE() {
    if (typeof EventSource === 'undefined') {
      setSseStatus('polling');
      return;
    }
    try {
      const es = new EventSource('/api/events/stream');
      state.sse = es;
      es.onopen = () => {
        setSseStatus('live');
      };
      es.onmessage = (e) => {
        try {
          const ev = JSON.parse(e.data);
          if (mergeEvents([ev])) renderEvents();
        } catch (_) {
          // Ignore malformed event payloads.
        }
      };
      es.onerror = () => {
        // EventSource retries automatically. Keep polling as fallback.
        setSseStatus('reconnecting');
      };
    } catch (_) {
      setSseStatus('polling');
    }
  }

  function bindActions() {
    const btn = $('btn-refresh');
    if (btn) {
      btn.addEventListener('click', () => {
        refreshBoard();
      });
    }
  }

  function bindForms() {
    const orch = $('form-orchestrate');
    if (orch) {
      orch.addEventListener('submit', async (e) => {
        e.preventDefault();
        const promptEl = $('orch-prompt');
        const titleEl = $('orch-title');
        const prompt = promptEl ? promptEl.value.trim() : '';
        const title = titleEl ? titleEl.value.trim() : '';
        if (!prompt) {
          setMsg('orch-msg', 'Prompt is required.', 'err');
          return;
        }
        setMsg('orch-msg', 'Dispatching…', '');
        try {
          const body = { prompt: prompt };
          if (title) body.title = title;
          const data = await fetchJSON('/api/orchestrate', {
            method: 'POST',
            body: JSON.stringify(body),
          });
          const task = data && data.task ? data.task : null;
          setMsg('orch-msg', task && task.id ? 'Dispatched task ' + shortId(task.id) + '.' : 'Task dispatched.', 'ok');
          if (promptEl) promptEl.value = '';
          if (titleEl) titleEl.value = '';
          await refreshBoard();
        } catch (err) {
          setMsg('orch-msg', err && err.message ? err.message : 'Dispatch failed.', 'err');
        }
      });
    }

    const agentForm = $('form-agent');
    if (agentForm) {
      agentForm.addEventListener('submit', async (e) => {
        e.preventDefault();
        const nameEl = $('agent-name');
        const descEl = $('agent-desc');
        const modelEl = $('agent-model');
        const name = nameEl ? nameEl.value.trim() : '';
        const description = descEl ? descEl.value.trim() : '';
        const modelId = modelEl ? modelEl.value.trim() : '';
        if (!name) {
          setMsg('agent-msg', 'Name is required.', 'err');
          return;
        }
        setMsg('agent-msg', 'Creating…', '');
        try {
          const body = { name: name };
          if (description) body.description = description;
          if (modelId) body.modelId = modelId;
          const data = await fetchJSON('/api/agents', {
            method: 'POST',
            body: JSON.stringify(body),
          });
          const createdId = data && data.id ? shortId(data.id) : '';
          setMsg('agent-msg', createdId ? 'Agent created (' + createdId + ').' : 'Agent created.', 'ok');
          if (nameEl) nameEl.value = '';
          if (descEl) descEl.value = '';
          if (modelEl) modelEl.value = '';
          await refreshBoard();
        } catch (err) {
          setMsg('agent-msg', err && err.message ? err.message : 'Create failed.', 'err');
        }
      });
    }
  }

  function init() {
    tickClock();
    setInterval(tickClock, 1000);
    bindActions();
    bindForms();
    connectSSE();
    refreshBoard();
    setInterval(refreshBoard, 4000);
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', init);
  } else {
    init();
  }
})();
