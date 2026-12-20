import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';
import { JSDOM } from 'jsdom';

const webRoot = new URL('../../internal/monitor/web/', import.meta.url);
const html = readFileSync(new URL('index.html', webRoot), 'utf8');
// The page loads three scripts in order; the test runs them the same way.
const script = ['core.js', 'domain.js', 'app.js']
  .map((name) => readFileSync(new URL(`assets/${name}`, webRoot), 'utf8'))
  .join(';\n');
const startedAt = '2026-09-29T12:00:00.000Z';

function snapshot() {
  return {
    monitor: { started_at: startedAt, environment: 'canary', interval_ms: 1000 },
    activity: { phase: 'idle', queued: 0 },
    control: { available: true, stop_available: true },
    edge: {
      reachable: true, telemetry: 'available', status_age_ms: 0,
      status: {
        active_model: '',
        models: [{ id: 'test-model', display_name: 'Test model', capabilities: {} }],
        model_statuses: [{ id: 'test-model', available: true, active: false, context_tokens: 8192, profile: {}, capacity: {} }],
        capacity: { model: 'test-model', available: true },
        gate: { active: 0, queued: 0 }, maintenance: { draining: false },
        upstream: { reachable: true }, runtimes: [], gpu_memory: {},
      },
      inference: { active: [], recent: [] },
    },
    hardware: {}, machine: {}, energy: {}, history: {},
    sources: [], requests: [], external_activity: [],
  };
}

function operation(id, state = 'awaiting_confirmation') {
  return { id, state, action: 'switch', model: 'test-model', requested_at: startedAt };
}

function response(body) {
  return { ok: true, status: 200, json: () => Promise.resolve(body) };
}

function deferred() {
  let resolve;
  const promise = new Promise((done) => { resolve = done; });
  return { promise, resolve };
}

// Run the unchanged page script through its real DOM events and polling.
// Fetch and time are local fakes: no request or action reaches a real service.
async function page(t, snap = snapshot(), options = {}) {
  const dom = new JSDOM(html, {
    url: options.url || 'http://127.0.0.1:18095/', runScripts: 'outside-only', pretendToBeVisual: true,
  });
  t.after(() => dom.window.close());
  const { window } = dom;
  let now = Date.parse(startedAt);
  let nextTimer = 0;
  const timers = new Map();
  const posts = [];
  const state = { snapshot: snap, sampleTime: null, action: () => new Promise(() => {}) };
  window.Date.now = () => now;
  window.setTimeout = (callback, delay) => {
    const id = ++nextTimer;
    timers.set(id, { callback, at: now + delay });
    return id;
  };
  window.clearTimeout = (id) => timers.delete(id);
  if (options.withoutAbortController) window.AbortController = undefined;
  window.fetch = (url, init) => {
    if (url === '/api/actions') {
      posts.push(init);
      return state.action(init);
    }
    assert.equal(url, '/api/snapshot');
    return Promise.resolve(response({
      ...structuredClone(state.snapshot),
      generated_at: new Date(state.sampleTime ?? now).toISOString(),
    }));
  };
  const settle = () => new Promise((resolve) => setImmediate(resolve));
  async function advance(ms) {
    const target = now + ms;
    while (true) {
      const due = [...timers].filter(([, timer]) => timer.at <= target)
        .sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) break;
      now = due[1].at;
      timers.delete(due[0]);
      due[1].callback();
      await settle();
    }
    now = target;
    await settle();
  }
  window.eval(script);
  await settle();
  assert.equal(window.document.body.getAttribute('data-monitor'), 'up');
  return {
    state, posts, advance, settle,
    get: (id) => window.document.getElementById(id),
    now: () => now,
  };
}

for (const feed of ['requests', 'external_activity']) {
  test(`${feed}: historical context survives a model change and unload`, async (t) => {
    const snap = snapshot();
    const record = {
      source_id: 'other-tool', source_label: 'Other tool', label: 'Other tool',
      via: 'server-log', measured: 'server-log', model: 'old-model', started_at: startedAt,
      prompt_tokens: 4000, output_tokens: 96, cached_tokens: 0, context_tokens: 8192,
    };
    if (feed === 'external_activity') delete snap.requests;
    snap[feed] = [record];
    snap.sources = [{ id: 'other-tool', models: [{ id: 'new-model', context_loaded: 32768 }] }];
    const p = await page(t, snap);
    assert.equal(p.get('tile-context-value').textContent, '50');
    snap.sources = [];
    await p.advance(1000);
    assert.equal(p.get('tile-context-value').textContent, '50');
  });
}

test('unknown historical context is not invented from the current model', async (t) => {
  const snap = snapshot();
  snap.requests = [{
    source_id: 'other-tool', via: 'server-log', started_at: startedAt,
    prompt_tokens: 4000, output_tokens: 96, context_tokens: null,
  }];
  snap.sources = [{ id: 'other-tool', models: [{ id: 'new-model', context_loaded: 8192 }] }];
  const p = await page(t, snap);
  assert.equal(p.get('tile-context-value').textContent, '–');
});

test('a restarted monitor clears an old local confirmation', async (t) => {
  const snap = snapshot();
  const p = await page(t, snap);
  p.state.action = () => Promise.resolve(response({ operation: operation('op-10') }));
  p.get('load-button').click();
  await p.settle();
  assert.equal(p.get('load-button').disabled, true);
  // The old operation completes; its POST reply remains local in the page.
  snap.control.operation = operation('op-10', 'declined');
  await p.advance(1000);
  assert.equal(p.get('load-button').disabled, false);
  snap.monitor.started_at = '2026-09-29T12:00:01.000Z';
  snap.control.operation = operation('op-1', 'declined');
  await p.advance(1000);
  assert.equal(p.get('load-button').disabled, false);
  snap.control.operation = operation('op-2', 'running');
  await p.advance(1000);
  assert.match(p.get('control-status').textContent, /Carregando Test model/);
});

test('a late POST reply from the old monitor cannot restore its operation', async (t) => {
  const snap = snapshot();
  const p = await page(t, snap);
  const post = deferred();
  p.state.action = () => post.promise;
  p.get('load-button').click();
  snap.monitor.started_at = '2026-09-29T12:00:01.000Z';
  await p.advance(1000);
  post.resolve(response({ operation: operation('op-10') }));
  await p.settle();
  assert.equal(p.get('load-button').disabled, false);
  assert.doesNotMatch(p.get('control-status').textContent, /Confirme/);
});

test('native confirmation can remain pending beyond the POST deadline', async (t) => {
  const snap = snapshot();
  const p = await page(t, snap);
  snap.control.operation = operation('op-1');
  p.state.action = () => Promise.resolve(response({ operation: snap.control.operation }));
  p.get('load-button').click();
  await p.settle();
  await p.advance(5000);
  assert.equal(p.get('load-button').disabled, true);
  assert.match(p.get('control-status').textContent, /Confirme/);
  assert.equal(p.posts[0].signal.aborted, false);
  assert.equal(p.posts.length, 1);
});

for (const withoutAbortController of [false, true]) {
  test(`an unanswered action times out and never retries (AbortController: ${!withoutAbortController})`, async (t) => {
    const p = await page(t, snapshot(), { withoutAbortController });
    p.get('load-button').click();
    assert.equal(p.get('load-button').disabled, true);
    await p.advance(5000);
    assert.equal(p.posts.length, 1);
    if (!withoutAbortController) assert.equal(p.posts[0].signal.aborted, true);
    assert.equal(p.get('load-button').disabled, false);
    assert.match(p.get('control-status').textContent, /a tempo/);
  });
}

test('the timeout also bounds a response body that never finishes', async (t) => {
  const p = await page(t);
  p.state.action = () => Promise.resolve({ ok: true, status: 200, json: () => new Promise(() => {}) });
  p.get('load-button').click();
  await p.advance(5000);
  assert.equal(p.get('load-button').disabled, false);
  assert.equal(p.posts.length, 1);
});

test('an uncertain action waits for a fresh snapshot and respects a pending operation', async (t) => {
  const snap = snapshot();
  const p = await page(t, snap);
  p.state.sampleTime = p.now();
  p.get('load-button').click();
  await p.advance(5000);
  assert.equal(p.get('load-button').disabled, true);
  p.state.sampleTime = null;
  snap.control.operation = operation('op-1', 'running');
  await p.advance(1000);
  assert.equal(p.get('load-button').disabled, true);
  assert.match(p.get('control-status').textContent, /Carregando Test model/);
  assert.equal(p.posts.length, 1);
  snap.control.operation = operation('op-1', 'declined');
  await p.advance(1000);
  assert.equal(p.get('load-button').disabled, false);
});

test('a late reply after timeout does not restore a stale confirmation', async (t) => {
  const p = await page(t);
  const post = deferred();
  p.state.action = () => post.promise;
  p.get('load-button').click();
  await p.advance(5000);
  post.resolve(response({ operation: operation('op-1') }));
  await p.settle();
  assert.equal(p.get('load-button').disabled, false);
  assert.equal(p.posts.length, 1);
});

// Two models: the public one does not fit, the other is loaded and serving.
function servingAnotherModel() {
  const snap = snapshot();
  const status = snap.edge.status;
  status.active_model = 'other-model';
  status.models.push({ id: 'other-model', display_name: 'Other model | Q4 | 32k context', capabilities: {} });
  status.model_statuses = [
    { id: 'test-model', available: false, active: false, reason: 'insufficient_physical_memory', profile: {},
      capacity: { required_physical_gib: 15.3, physical_headroom_gib: 12.9, required_commit_gib: 21.4, commit_headroom_gib: 31 } },
    { id: 'other-model', available: true, active: true, process_state: 'ready', reason: 'model_already_running', profile: {}, capacity: {} },
  ];
  status.capacity = { model: 'test-model', available: false, reason: 'insufficient_physical_memory' };
  status.ready = false;
  snap.activity = { phase: 'ready', model: 'other-model', queued: 0 };
  snap.hardware = {
    ram_used_bytes: 18e9, ram_total_bytes: 33e9, commit_used_bytes: 30e9, commit_limit_bytes: 66e9,
    model_process: { pid: 4242, count: 1, working_set_bytes: 3.6e9, private_bytes: 3.4e9, vram_dedicated_mib: 9000 },
  };
  return snap;
}

test('with another model serving, the page describes it and not the public model', async (t) => {
  const p = await page(t, servingAnotherModel());
  assert.match(p.get('status-label').textContent, /Servindo · Other model/);
  assert.doesNotMatch(p.get('status-label').textContent, /pronto|Não pronto/i);
  assert.match(p.get('fit-ram-name').textContent, /Other model/);
  assert.doesNotMatch(p.get('fit-ram-sub').textContent, /15,3/);
});

test('a model that does not fit says by how much, in numbers', async (t) => {
  const snap = servingAnotherModel();
  const p = await page(t, snap, { url: 'http://127.0.0.1:18095/#modelos' });
  const rows = [...p.get('model-rows').children];
  const refused = rows.find((row) => /Test model/.test(row.textContent));
  assert.match(refused.textContent, /Faltam 2,4 GiB de RAM física/);
  refused.click();
  await p.settle();
  assert.match(p.get('detail-action').textContent, /pede 15,3 GiB · há 12,9 livres/);
  assert.equal(p.get('detail-action').querySelector('button').disabled, true);
});

// A row is created once and updated in place: a headroom that moves with
// every browser tab must not replace the button under the operator's cursor.
test('model rows survive a poll that only moves the numbers', async (t) => {
  const snap = servingAnotherModel();
  const p = await page(t, snap, { url: 'http://127.0.0.1:18095/#modelos' });
  const before = [...p.get('model-rows').children];
  snap.edge.status.model_statuses[0].capacity.physical_headroom_gib = 13.4;
  await p.advance(3000);
  const after = [...p.get('model-rows').children];
  assert.equal(after.length, before.length);
  after.forEach((row, index) => assert.equal(row, before[index]));
  assert.match(after[0].textContent, /Faltam 1,9 GiB/);
});

test('model details distinguish the loaded profile from the public context limit', async (t) => {
  const snap = servingAnotherModel();
  const active = snap.edge.status.model_statuses[1];
  active.context_tokens = 524288;
  active.capacity = { tier: '32k', variant: 'fast' };
  active.runtime = { id: 'amd-rocm-b13171-mix', engine: 'llama.cpp', backend: 'ROCm' };
  active.profile = {
    max_output_tokens: 16384, n_predict: 32768,
    ubatch_size: 1024, draft_n_max: 1, draft_n_ubatch: 64, mmproj_offload: false,
    moe_offload: { cpu_layers: 12 }, threads: 8, cache_ram_mib: 512
  };
  const p = await page(t, snap, { url: 'http://127.0.0.1:18095/#modelos' });
  [...p.get('model-rows').children].find((row) => /Other model/.test(row.textContent)).click();
  await p.settle();
  const details = p.get('detail-facts').textContent;
  assert.match(details, /Limite de contexto/);
  assert.match(details, /Saída máx[.]32,8k/);
  assert.match(details, /Reserva de saída padrão16,4k tokens/);
  assert.match(details, /Janela carregada32k · fast/);
  assert.match(details, /Runtimeamd-rocm-b13171-mix · llama\.cpp · ROCm/);
  assert.match(details, /Microlote1[.]?024 tokens/);
  assert.match(details, /Threads da CPU8/);
  assert.match(details, /Cache de prompts512 MiB/);
  assert.match(details, /Microlote do rascunho64 tokens/);
  assert.match(details, /MTPaté 1 token por passo/);
  assert.match(details, /Projetor de visãoCPU/);
  assert.match(details, /MoE na CPU12 camadas/);
});

test('the request table attributes timings and draft acceptance to the actual process', async (t) => {
  const snap = snapshot();
  snap.requests = [{
    model: 'test-model', started_at: startedAt, tier: '32k', variant: 'fast', runtime_id: 'test-build',
    ttft_ms: 230, first_text_ms: 1305, draft_n: 45, draft_n_accepted: 37, output_tokens: 100,
    prompt_tokens_per_second: 845, decode_tokens_per_second: 52,
  }];
  const p = await page(t, snap);
  const cells = p.get('requests-body').firstElementChild.children;
  assert.match(cells[1].title, /test-model · 32k · fast · test-build/);
  assert.match(cells[6].title, /Leitura de 845/);
  assert.match(cells[6].title, /37 de 45.*82/);
  assert.match(cells[6].title, /Aceitos equivalem a 37.* da saída/);
  assert.match(cells[7].title, /1º token em .*1º texto em/);
});

test('draft output share needs token counts and consistent proposals', async (t) => {
  const snap = snapshot();
  const record = { model: 'test-model', started_at: startedAt, draft_n: 45, draft_n_accepted: 37 };
  const title = async (fields) => {
    snap.requests = [{ ...record, ...fields }];
    const p = await page(t, snap);
    return p.get('requests-body').firstElementChild.children[6].title;
  };
  for (const fields of [{}, { output_tokens: 0 }, { output_tokens: 36 }, { output_tokens: 60, output_estimated: true }]) {
    const text = await title(fields);
    assert.match(text, /37 de 45/);
    assert.doesNotMatch(text, /equivalem/);
  }
  for (const draft_n_accepted of [46, -1, null, 0.5]) {
    assert.doesNotMatch(await title({ output_tokens: 60, draft_n_accepted }), /rascunho|equivalem/);
  }
  assert.match(await title({ output_tokens: 60, draft_n_accepted: 0 }), /0 de 45.*equivalem a 0.* da saída/);
});

test('a live stream only reports visible text once the first content arrives', async (t) => {
  const snap = snapshot();
  snap.activity = { phase: 'generating', live: {
    model: 'test-model', started_at: startedAt, phase: 'generating', tier: '32k', variant: 'fast',
    ttft_ms: 295, output_tokens: 8, elapsed_ms: 520,
  } };
  const p = await page(t, snap);
  const cells = p.get('requests-body').firstElementChild.children;
  assert.match(cells[1].title, /test-model · 32k · fast/);
  assert.match(cells[7].title, /1º token em/);
  assert.doesNotMatch(cells[7].title, /1º texto/);
  snap.activity.live.first_text_ms = 930;
  const shown = await page(t, snap);
  assert.match(shown.get('requests-body').firstElementChild.children[7].title, /1º token em .*1º texto em/);
});

test('shared GPU memory distinguishes a single server from the whole adapter', async (t) => {
  const snap = servingAnotherModel();
  snap.edge.status.gpu_memory = { state: 'ok' };
  snap.hardware.vram_shared_mib = 685;
  const proc = snap.hardware.model_process;
  proc.vram_shared_mib = 384;
  proc.shared_delta_mib = 236;
  const p = await page(t, snap);
  const item = p.get('tile-shared-sub');
  assert.match(item.textContent, /llama-server 384 MiB · \+236 MiB/);
  assert.match(item.title, /mesmo processo/);
  assert.doesNotMatch(item.textContent, /685/);
  delete proc.shared_delta_mib;
  const cold = await page(t, snap);
  assert.equal(cold.get('tile-shared-sub').textContent, 'llama-server 384 MiB');
  proc.count = 2;
  snap.edge.status.gpu_memory.state = 'pressured';
  const ambiguous = await page(t, snap);
  assert.match(ambiguous.get('tile-shared-sub').textContent, /risco de paginação/);
  assert.doesNotMatch(ambiguous.get('tile-shared-sub').textContent, /llama-server/);
});
