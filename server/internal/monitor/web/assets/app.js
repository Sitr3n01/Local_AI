// Local AI monitor. One snapshot a second from /api/snapshot, rendered with
// textContent and DOM nodes only (core.js): nothing the edge or the machine
// reports is ever parsed as HTML. Four tabs: Monitor (what is happening now),
// Modelos (what fits and what to do about it), Rodada (a run, start to end)
// and Conexão.
(function () {
  'use strict';

  var core = window.CIA.core;
  var domain = window.CIA.domain;
  var $ = core.$;
  var isNum = core.isNum;
  var setText = core.setText;
  var setTone = core.setTone;
  var setAttr = core.setAttr;
  var show = core.show;
  var node = core.node;
  var DASH = core.DASH;

  var POLL_MS = 1000;
  var MAX_BACKOFF_MS = 5000;
  var FETCH_TIMEOUT_MS = 3000;
  var RUN_POLL_MS = 10000;
  var RECENT_RESULT_MS = 10 * 60 * 1000;
  var LOCAL_ERROR_MS = 15000;
  var DISMISS_MS = 60 * 60 * 1000;
  var THEME_KEY = 'cia-monitor-theme';
  var TAB_KEY = 'cia-monitor-tab';
  var SELECT_KEY = 'cia-monitor-selected';
  var RUN_KEY = 'cia-monitor-run';
  var DISMISS_KEY = 'cia-monitor-dismissed';
  var TABS = ['monitor', 'modelos', 'rodada', 'conexao'];

  var app = {
    snapshot: null,
    clockOffset: 0,
    lastOk: 0,
    monitorDown: false,
    failures: 0,
    timer: null,
    inFlight: false,
    currentTab: 'monitor',
    lastAnnounced: '',
    selectedModel: core.storageGet(SELECT_KEY) || '',
    actionInFlight: false,
    actionRefreshAfter: 0,
    monitorStartedAt: '',
    localOperation: null,
    localError: null,
    lastInference: null,
    seenResult: '',
    dismissed: loadDismissed(),
    run: { requests: null, timeline: null, history: null, fetchedAt: 0, inFlight: false, timer: null },
    runFilter: 'all'
  };

  function loadDismissed() {
    try {
      var parsed = JSON.parse(core.storageGet(DISMISS_KEY) || '{}');
      return parsed && typeof parsed === 'object' ? parsed : {};
    } catch (error) {
      return {};
    }
  }

  // serverNow is the monitor's clock, so a countdown the monitor started does
  // not drift with the browser's.
  function serverNow() {
    return Date.now() - app.clockOffset;
  }

  function statusOf(snap) {
    return snap && snap.edge ? snap.edge.status : null;
  }

  function edgeDown(snap) {
    return !snap.edge || snap.edge.reachable === false;
  }

  function sourceById(snap, id) {
    var list = Array.isArray(snap.sources) ? snap.sources : [];
    for (var index = 0; index < list.length; index++) {
      if (list[index].id === id) {
        return list[index];
      }
    }
    return null;
  }

  // ------------------------------------------------------------------ operation

  function operationNumber(operation) {
    var match = operation && /^op-(\d+)$/.exec(operation.id || '');
    return match ? parseInt(match[1], 10) : 0;
  }

  // The POST answers at once; the snapshot catches up within a second. Until
  // it does, the operation the POST returned is the freshest one known.
  function currentOperation(snap) {
    var reported = snap && snap.control ? snap.control.operation : null;
    var local = app.localOperation;
    if (local && (!reported || operationNumber(local) > operationNumber(reported))) {
      return local;
    }
    return reported || null;
  }

  function operationPending(operation) {
    return !!operation && (operation.state === 'awaiting_confirmation' || operation.state === 'running');
  }

  function controlShown(snap) {
    return !!(snap && snap.control && snap.control.reason !== 'disabled');
  }

  // blocker names the first reason no action may start now, or ''.
  function blocker(snap, operation) {
    var control = snap.control || {};
    var status = statusOf(snap);
    var activity = snap.activity || {};
    if (!control.available) {
      return domain.CONTROL_REASONS[control.reason] || 'Os controles de modelo estão indisponíveis.';
    }
    if (edgeDown(snap) || !status) {
      return 'O edge está indisponível.';
    }
    if (app.actionInFlight || operationPending(operation)) {
      return 'Já há uma operação em andamento.';
    }
    if (app.actionRefreshAfter > 0) {
      return 'Aguardando uma atualização do estado da operação.';
    }
    if (activity.progress) {
      return 'Um modelo está sendo carregado.';
    }
    if (activity.live || activity.queued > 0 || (status.gate && (status.gate.active > 0 || status.gate.queued > 0))) {
      return 'Aguarde a requisição em andamento terminar.';
    }
    if (status.maintenance && status.maintenance.draining) {
      return 'O edge está em manutenção.';
    }
    return '';
  }

  function requestAction(action, model, source) {
    if (app.actionInFlight || app.actionRefreshAfter > 0 || (!model && !source)) {
      return;
    }
    app.actionInFlight = true;
    app.localError = null;
    renderAll();
    var instance = app.monitorStartedAt;
    var controller = typeof AbortController === 'function' ? new AbortController() : null;
    var timedOut = false;
    var timeout;
    var expiry = new Promise(function (resolve, reject) {
      timeout = window.setTimeout(function () {
        timedOut = true;
        if (controller) {
          controller.abort();
        }
        reject(new Error('action_timeout'));
      }, FETCH_TIMEOUT_MS);
    });
    var request = fetch('/api/actions', {
      method: 'POST',
      cache: 'no-store',
      credentials: 'same-origin',
      headers: { 'Content-Type': 'application/json', 'X-CIA-Monitor-Action': '1', Accept: 'application/json' },
      body: JSON.stringify(source ? { action: action, source: source } : { action: action, model: model }),
      signal: controller ? controller.signal : undefined
    }).then(function (response) {
      return response.json().catch(function () { return {}; }).then(function (body) {
        return { ok: response.ok, status: response.status, body: body };
      });
    });
    // Only the winning reply may change state: a response arriving after the
    // deadline or from a previous monitor instance cannot revive its operation.
    Promise.race([request, expiry]).then(function (reply) {
      if (app.monitorStartedAt !== instance) {
        return;
      }
      if (reply.ok && reply.body.operation) {
        app.localOperation = reply.body.operation;
      } else {
        app.localError = { code: reply.body.error || 'http_' + reply.status, at: Date.now(), stop: !!source };
      }
    }).catch(function () {
      if (app.monitorStartedAt !== instance) {
        return;
      }
      app.localError = { code: timedOut ? 'action_timeout' : 'monitor_unreachable', at: Date.now(), stop: !!source };
      // Acceptance is uncertain: wait for a snapshot taken after this failure
      // before allowing another action, and never retry the mutation.
      app.actionRefreshAfter = Date.now();
    }).then(function () {
      window.clearTimeout(timeout);
      app.actionInFlight = false;
      renderAll();
      poll();
    });
  }

  // ------------------------------------------------------------------ pill

  function renderPill(snap) {
    var pill = $('status-pill');
    var tone = 'muted';
    var label = 'Conectando…';
    var live = false;
    var hint = '';
    if (app.monitorDown) {
      tone = 'danger';
      label = 'Monitor sem resposta';
    } else if (snap) {
      var status = statusOf(snap);
      var activity = snap.activity || {};
      var phase = activity.phase;
      var operation = currentOperation(snap);
      var external = activity.external;
      if (edgeDown(snap)) {
        if (phase === 'external' && external) {
          tone = 'accent';
          label = 'Em uso · ' + external.label;
          live = true;
          hint = 'O cia-edge não responde; o uso vem de outra ferramenta.';
        } else {
          tone = 'danger';
          label = 'Edge offline';
        }
      } else if (operation && operation.state === 'awaiting_confirmation') {
        tone = 'info';
        label = 'Confirme no Windows';
        live = true;
      } else if (activity.progress) {
        tone = 'info';
        live = true;
        label = (activity.progress.stage === 'unloading' ? 'Descarregando · ' : 'Carregando · ') + domain.shortName(status, activity.progress.model) +
          (activity.progress.stage === 'loading' && isNum(activity.progress.ratio) ? ' · ' + core.percent(activity.progress.ratio) : '');
      } else if (phase === 'draining') {
        tone = 'warn';
        label = 'Manutenção';
      } else if (phase === 'generating' || phase === 'prompt' || phase === 'working') {
        tone = 'accent';
        live = true;
        label = (phase === 'prompt' ? 'Lendo o prompt · ' : 'Gerando · ') + domain.shortName(status, activity.model);
      } else if (phase === 'queued') {
        tone = 'warn';
        live = true;
        label = 'Na fila · ' + activity.queued;
      } else if (phase === 'external' && external) {
        tone = 'accent';
        live = true;
        label = 'Em uso · ' + external.label;
      } else if (status && status.upstream && !status.upstream.reachable) {
        tone = 'warn';
        label = 'Roteador sem resposta';
      } else if (phase === 'ready') {
        tone = 'accent';
        label = 'Servindo · ' + domain.shortName(status, activity.model);
      } else if (status) {
        var publicFit = domain.fit(status, domain.publicModel(status));
        tone = 'muted';
        label = publicFit.fits ? 'Ocioso · pronto para carregar' : 'Ocioso';
        hint = publicFit.fits ? '' : domain.shortName(status, domain.publicModel(status)) + ': ' + publicFit.text;
      } else {
        label = 'Aguardando o status do edge';
      }
    }
    setTone(pill, tone);
    setAttr(pill, 'data-live', live ? 'true' : 'false');
    if (pill.title !== hint) {
      pill.title = hint;
    }
    setText('status-label', label);
  }

  // ------------------------------------------------------------------ advisories

  function pageNotices(snap) {
    var notices = [];
    if (edgeDown(snap)) {
      notices.push({ key: 'edge-down', tone: 'danger', title: 'O cia-edge não respondeu em ' + snap.monitor.control_url,
        detail: 'O monitor tenta de novo a cada segundo e continua mostrando o que a máquina revela.' });
    } else if (snap.edge.telemetry === 'unavailable') {
      notices.push({ key: 'telemetry', tone: 'info', title: 'Este edge ainda não publica telemetria por requisição',
        detail: 'Velocidade e a lista de requisições aparecem depois que o edge for atualizado pelo processo de release.' });
    }
    if (snap.coverage && snap.coverage.external_activity_only > 0) {
      notices.push({ key: 'coverage', tone: 'info', title: snap.coverage.external_activity_only + ' ferramenta(s) externa(s) sem contagem por requisição',
        detail: 'O monitor mostra só a atividade observável; para medir tokens e cache, a ferramenta precisa passar pelo edge ou publicar log por resposta.' });
    }
    return notices;
  }

  function advisoryKey(advisory) {
    return advisory.code + '|' + (advisory.process || '');
  }

  function renderAdvisories(snap) {
    var now = Date.now();
    var items = pageNotices(snap);
    (Array.isArray(snap.advisories) ? snap.advisories : []).forEach(function (advisory) {
      var key = advisoryKey(advisory);
      if (app.dismissed[key] && app.dismissed[key] > now) {
        return;
      }
      var text = domain.advisoryText(advisory);
      items.push({ key: key, tone: advisory.severity === 'danger' ? 'danger' : 'warn', title: text.title, detail: text.detail, dismissible: true });
    });
    core.keyedList($('advisories'), items, function (item) { return item.key; }, function (item) {
      var dismiss = null;
      if (item.dismissible) {
        dismiss = node('button', { className: 'button', attrs: { type: 'button', 'data-variant': 'secondary' } }, ['Ignorar por 1 h']);
        dismiss.addEventListener('click', function () {
          app.dismissed[item.key] = Date.now() + DISMISS_MS;
          core.storageSet(DISMISS_KEY, JSON.stringify(app.dismissed));
          renderAdvisories(app.snapshot);
        });
      }
      return node('div', { className: 'banner', attrs: { role: item.tone === 'danger' ? 'alert' : null } }, [
        core.svgIcon('i-alert'),
        node('div', { className: 'banner-text' }, [node('p', { className: 'banner-title' }), node('p', { className: 'banner-detail' })]),
        dismiss ? node('div', { className: 'banner-actions' }, [dismiss]) : null
      ]);
    }, function (element, item) {
      setTone(element, item.tone);
      setText(element.querySelector('.banner-title'), item.title);
      setText(element.querySelector('.banner-detail'), item.detail);
    });
  }

  // ------------------------------------------------------------------ hero

  function factList(facts) {
    var container = $('hero-facts');
    core.keyedList(container, facts, function (fact) { return fact.label; }, function () {
      return node('div', {}, [node('dt'), node('dd', {}, [node('span', { className: 'num' }), node('span', { className: 'fact-unit' })])]);
    }, function (element, fact) {
      setText(element.querySelector('dt'), fact.label);
      setText(element.querySelector('.num'), fact.value);
      setText(element.querySelector('.fact-unit'), fact.unit || '');
      setTone(element.querySelector('dd'), fact.tone || null);
    });
  }

  function renderSteps(steps) {
    var list = $('hero-steps');
    show(list, steps.length > 0);
    core.keyedList(list, steps, function (step) { return step.key; }, function () {
      return node('li', { className: 'step' }, [
        node('span', { className: 'step-mark' }),
        node('span', { className: 'step-text' }, [node('span', { className: 'step-label' }), node('span', { className: 'step-detail' })])
      ]);
    }, function (element, step, index) {
      setAttr(element, 'data-state', step.state);
      var mark = element.querySelector('.step-mark');
      var symbol = step.state === 'done' ? 'i-check' : step.state === 'failed' ? 'i-x' : '';
      if (mark.getAttribute('data-symbol') !== symbol + index) {
        mark.setAttribute('data-symbol', symbol + index);
        mark.replaceChildren(symbol ? core.svgIcon(symbol) : document.createTextNode(String(index + 1)));
      }
      setText(element.querySelector('.step-label'), step.label);
      setText(element.querySelector('.step-detail'), step.detail || '');
    });
  }

  function setProgress(mode, ratio, tone, legend) {
    var progress = $('hero-progress');
    if (!mode) {
      show(progress, false);
      return;
    }
    setAttr(progress, 'data-mode', mode);
    setTone(progress, tone);
    var bar = $('hero-progress-bar');
    if (mode === 'determinate') {
      core.setWidth(bar, ratio);
    } else if (bar.style.width) {
      bar.style.width = '';
    }
    setText('hero-progress-legend', legend || '');
    show('hero-progress-legend', !!legend);
    show(progress, true);
  }

  function switchSteps(operation, progress, status) {
    var steps = [];
    var confirmed = operation && (operation.state === 'running' || operation.state === 'succeeded');
    var awaiting = operation && operation.state === 'awaiting_confirmation';
    if (operation) {
      steps.push({ key: 'confirm', label: awaiting ? 'Confirmar no Windows' : 'Confirmado', detail: awaiting ? 'janela aberta' : 'Windows · ' + core.clock(operation.confirmed_at),
        state: awaiting ? 'active' : confirmed ? 'done' : 'todo' });
    }
    var replaces = (progress && progress.replaces) || (operation && operation.replaces) || '';
    var stage = progress ? progress.stage : '';
    if (replaces) {
      steps.push({ key: 'unload', label: 'Descarregar ' + domain.shortName(status, replaces),
        detail: stage === 'unloading' ? 'liberando a memória' : stage === 'loading' ? 'memória liberada' : '',
        state: stage === 'unloading' ? 'active' : stage === 'loading' ? 'done' : 'todo' });
    }
    var ratio = progress && isNum(progress.ratio) ? progress.ratio : null;
    steps.push({ key: 'load', label: 'Carregar pesos',
      detail: stage === 'loading' ? (ratio !== null ? core.percent(ratio) + ' na VRAM' : 'iniciando o processo') : '',
      state: stage === 'loading' ? 'active' : 'todo' });
    steps.push({ key: 'ready', label: 'Pronto', detail: 'aceitando requisições', state: 'todo' });
    return steps;
  }

  function loadLegend(progress) {
    var parts = [];
    if (isNum(progress.vram_mib) && isNum(progress.vram_target_mib)) {
      parts.push(core.gibFromMiB(progress.vram_mib) + ' de ' + core.gibFromMiB(progress.vram_target_mib) + ' GiB na VRAM');
    } else if (isNum(progress.vram_target_mib)) {
      parts.push('o modelo vai ocupar ' + core.gibFromMiB(progress.vram_target_mib) + ' GiB da VRAM');
    }
    if (isNum(progress.ram_bytes) && isNum(progress.ram_target_bytes)) {
      parts.push(core.gib(progress.ram_bytes) + ' de ' + core.gib(progress.ram_target_bytes) + ' GiB na RAM');
    }
    var hardware = app.snapshot.hardware || {};
    if (isNum(hardware.disk_read_bytes_per_second) && hardware.disk_read_bytes_per_second > 50e6) {
      var read = core.throughput(hardware.disk_read_bytes_per_second);
      parts.push('lendo do disco a ' + read.value + ' ' + read.unit);
    }
    if (isNum(progress.ratio)) {
      parts.push('estimativa pela memória do processo do modelo');
    }
    return parts.join(' · ');
  }

  function externalSummary(snap, external, generating) {
    var source = sourceById(snap, external.source_id);
    var model = source && source.models && source.models[0] ? source.models[0] : null;
    var parts = [];
    if (model) {
      parts.push(model.id + (model.quantization ? ' · ' + model.quantization : ''));
      if (isNum(model.context_loaded)) {
        parts.push('janela ' + core.tokens(model.context_loaded));
      }
    } else if (source && (source.status === 'no-api' || source.status === 'protected')) {
      parts.push('modelo não identificado' + (source.status === 'protected' ? ' (API protegida)' : ''));
    }
    if (source && isNum(source.vram_dedicated_mib)) {
      parts.push(core.size(source.vram_dedicated_mib) + ' na VRAM');
    }
    parts.push(generating ? (external.basis === 'slots' ? 'atividade informada pelo servidor' : 'atividade inferida pelo uso da GPU') : 'aguardando pedidos');
    return parts.join(' · ');
  }

  // heroNotice explains, in numbers, why the model the page is about does not
  // fit, and who holds what it would need.
  function heroNotice(snap, id) {
    var status = statusOf(snap);
    var notice = $('hero-notice');
    if (!id || !status) {
      show(notice, false);
      return;
    }
    var verdict = domain.fit(status, id);
    var outlook = domain.vramOutlook(snap, id);
    var vramTight = outlook && outlook.ratio >= 0.97;
    if (verdict.fits && !vramTight) {
      show(notice, false);
      return;
    }
    var consumers = Array.isArray(snap.hardware.memory_consumers) ? snap.hardware.memory_consumers.slice(0, 5) : [];
    var key = JSON.stringify([id, verdict.text, verdict.detail, outlook ? Math.round(outlook.total / 100) : null,
      verdict.resource === 'ram' ? consumers.map(function (c) { return [c.name, Math.round(c.working_set_bytes / 1e8)]; }) : null]);
    core.replaceIfChanged(notice, key, function () {
      var children = [];
      var name = domain.shortName(status, id);
      if (!verdict.fits) {
        children.push(node('p', { className: 'hero-notice-title' }, [node('strong', { text: name + ' não cabe agora: ' }), core.lowerFirst(verdict.text) + '.']));
        if (verdict.detail) {
          children.push(node('p', { className: 'hero-notice-line', text: 'O modelo ' + verdict.detail + '.' }));
        }
        if (verdict.resource === 'ram' && consumers.length) {
          children.push(node('div', { className: 'consumer-chips' }, [node('span', { className: 'label', text: 'Quem ocupa a RAM:' })].concat(consumers.map(function (consumer) {
            return node('span', { className: 'consumer-chip' }, [consumer.name.replace(/\.exe$/i, '') + ' ', node('strong', { text: core.gib(consumer.working_set_bytes) + ' GiB' })]);
          }))));
        }
      } else {
        children.push(node('p', { className: 'hero-notice-title' }, [node('strong', { text: name + ' cabe, mas a VRAM fica no limite.' })]));
      }
      if (outlook && outlook.ratio >= 0.97) {
        children.push(node('p', { className: 'hero-notice-line', text: 'Na VRAM: ' + core.gibFromMiB(outlook.others) + ' GiB já ocupados + ' + core.gibFromMiB(outlook.model) +
          ' GiB do modelo = ' + core.gibFromMiB(outlook.total) + ' de ' + core.gibFromMiB(outlook.device) + ' GiB' +
          (outlook.over > 0 ? ' — o driver paginaria ~' + core.gibFromMiB(outlook.over) + ' GiB pela PCIe.' : ' (' + core.percent(outlook.ratio) + ').') }));
      }
      return children;
    });
    setTone(notice, verdict.fits ? 'warn' : 'danger');
    show(notice, true);
  }

  function renderHero(snap) {
    var status = statusOf(snap);
    var activity = snap.activity || { phase: 'idle' };
    var phase = activity.phase || 'idle';
    var operation = currentOperation(snap);
    var progress = activity.progress || null;
    var live = activity.live || null;
    var external = activity.external || null;
    var hero = $('hero');
    var eyebrow;
    var title;
    var sub;
    var facts = [];
    var steps = [];
    var noticeModel = '';
    setProgress(null);

    if (edgeDown(snap)) {
      if (phase === 'external' && external) {
        eyebrow = { text: 'Em uso em outra ferramenta', tone: 'accent' };
        title = external.label;
        sub = externalSummary(snap, external, true);
        setProgress('indeterminate', null, 'accent');
      } else {
        eyebrow = { text: 'Edge offline', tone: 'danger' };
        title = 'O cia-edge não está respondendo';
        sub = external ? 'Outra ferramenta mantém um modelo: ' + external.label + ' · ' + externalSummary(snap, external, false) :
          'O monitor tenta de novo a cada segundo em ' + snap.monitor.control_url + '.';
      }
    } else if (operation && operation.state === 'awaiting_confirmation') {
      var expires = core.parseTime(operation.expires_at);
      var remaining = expires ? Math.max(0, expires.getTime() - serverNow()) : null;
      eyebrow = { text: 'Confirmação pendente', tone: 'info' };
      title = 'Confirme na janela do Windows';
      sub = operation.action === 'stop_source' ? 'Encerrar ' + operation.target + '.' :
        (operation.action === 'unload' ? 'Descarregar ' : 'Carregar ') + domain.prettyName(status, operation.model) +
        (operation.replaces ? ' no lugar de ' + domain.shortName(status, operation.replaces) : '') + '. Sem resposta, nada é feito.';
      facts.push({ label: 'Expira em', value: remaining === null ? DASH : Math.ceil(remaining / 1000) + ' s', tone: 'info' });
      if (operation.action === 'switch') {
        steps = switchSteps(operation, null, status);
      }
      setProgress('determinate', remaining === null ? 0 : remaining / 45000, 'info');
    } else if (progress) {
      var name = domain.prettyName(status, progress.model);
      var byOperation = operation && operation.state === 'running' && operation.model === progress.model;
      eyebrow = { text: progress.replaces ? 'Troca em andamento' : progress.stage === 'unloading' ? 'Descarregando' : 'Carregando', tone: 'info' };
      title = (progress.stage === 'unloading' && !progress.replaces ? 'Descarregando ' : 'Carregando ') + name;
      sub = byOperation ? 'Pedido pelo painel e confirmado no Windows às ' + core.clock(operation.confirmed_at) :
        'A primeira requisição pediu este modelo; ela espera na fila do edge até ele carregar';
      if (progress.replaces && progress.stage === 'loading') {
        sub += ' · ' + domain.shortName(status, progress.replaces) + ' já foi descarregado';
      }
      facts.push({ label: 'Decorrido', value: core.duration(progress.elapsed_ms) });
      if (isNum(progress.typical_ms)) {
        var left = progress.typical_ms - (progress.elapsed_ms || 0);
        facts.push({ label: 'Restante', value: left > 0 ? '~' + core.duration(left) : 'quase', tone: left > 0 ? null : 'warn' });
        facts.push({ label: 'Cargas anteriores', value: core.duration(progress.typical_ms), unit: 'mediana de ' + progress.samples });
      }
      steps = switchSteps(byOperation ? operation : null, progress, status);
      if (progress.stage === 'loading' && isNum(progress.ratio)) {
        setProgress('determinate', progress.ratio, 'info', loadLegend(progress));
      } else {
        setProgress('indeterminate', null, 'info', progress.stage === 'loading' ? loadLegend(progress) : 'liberando a memória do modelo anterior');
      }
    } else if (phase === 'generating' || phase === 'prompt' || phase === 'working') {
      var model = activity.model;
      eyebrow = { text: phase === 'generating' ? 'Gerando' : phase === 'prompt' ? 'Lendo o prompt' : 'Processando', tone: phase === 'generating' ? 'accent' : 'info' };
      title = domain.prettyName(status, model);
      var subParts = [];
      if (live) {
        subParts.push(domain.routeLabel(live.route) || 'requisição');
        if (live.cold_start) {
          subParts.push('esperou o modelo carregar');
        }
        if (!live.stream) {
          subParts.push('sem streaming: os números chegam ao final');
        }
      }
      if (activity.queued > 0) {
        subParts.push('+' + activity.queued + ' na fila');
      }
      sub = subParts.join(' · ');
      if (live) {
        var ceiling = isNum(live.max_output_tokens) ? live.max_output_tokens : domain.outputCeiling(status, model);
        facts.push({ label: 'Velocidade', value: live.phase === 'generating' ? core.rate(live.tokens_per_second) : DASH, unit: 'tok/s', tone: 'accent' });
        facts.push({ label: 'Saída', value: core.int(live.output_tokens), unit: ceiling ? '/ ' + core.tokens(ceiling) : '' });
        facts.push({ label: '1º token', value: core.duration(live.ttft_ms) });
        if (isNum(live.first_text_ms) && live.first_text_ms !== live.ttft_ms) {
          facts.push({ label: '1º texto', value: core.duration(live.first_text_ms) });
        }
        facts.push({ label: 'Decorrido', value: core.duration(live.elapsed_ms) });
        if (phase === 'generating' && ceiling) {
          setProgress('determinate', live.output_tokens / ceiling, 'accent', core.int(live.output_tokens) + ' de ' + core.int(ceiling) + ' tokens de saída (' + core.percent(live.output_tokens / ceiling) + ')');
        } else {
          setProgress('indeterminate', null, phase === 'generating' ? 'accent' : 'info');
        }
      } else {
        setProgress('indeterminate', null, 'info');
      }
    } else if (phase === 'queued') {
      eyebrow = { text: 'Na fila', tone: 'warn' };
      title = activity.queued + ' ' + core.plural(activity.queued, 'requisição aguarda', 'requisições aguardam');
      sub = 'A vaga de execução está ocupada; elas entram na ordem em que chegaram.';
    } else if (phase === 'draining') {
      eyebrow = { text: 'Manutenção', tone: 'warn' };
      title = 'O edge está drenando';
      sub = 'Requisições novas são recusadas até a manutenção terminar.';
    } else if (phase === 'external' && external) {
      eyebrow = { text: 'Em uso em outra ferramenta', tone: 'accent' };
      title = external.label;
      sub = externalSummary(snap, external, true);
      if (isNum(external.tokens_per_second)) {
        facts.push({ label: 'Velocidade', value: core.rate(external.tokens_per_second), unit: 'tok/s', tone: 'accent' });
      }
      setProgress('indeterminate', null, 'accent');
    } else if (phase === 'ready') {
      var active = activity.model;
      var stat = snap.load_stats ? snap.load_stats[active] : null;
      var process = snap.hardware.model_process;
      var entry = domain.modelStatus(status, active);
      eyebrow = { text: 'Pronto', tone: 'accent' };
      title = domain.prettyName(status, active);
      sub = 'Carregado · aguardando requisições' + (stat ? ' · carregou em ' + core.duration(stat.last_ms) : '');
      if (process && isNum(process.vram_dedicated_mib)) {
        facts.push({ label: 'VRAM do modelo', value: core.gibFromMiB(process.vram_dedicated_mib), unit: 'GiB' });
      }
      if (entry && isNum(entry.context_tokens)) {
        facts.push({ label: 'Janela', value: core.tokens(entry.context_tokens), unit: 'tokens' });
      }
      var last = Array.isArray(snap.requests) ? snap.requests[0] : null;
      if (last) {
        facts.push({ label: 'Última requisição', value: core.ago(last.started_at, serverNow()) });
      }
      if (external) {
        sub += ' · ' + external.label + ' também mantém um modelo';
      }
    } else if (phase === 'external_ready' && external) {
      eyebrow = { text: 'Outra ferramenta', tone: 'muted' };
      title = 'Modelo carregado em ' + external.label;
      sub = externalSummary(snap, external, false);
      noticeModel = app.selectedModel;
    } else {
      var publicID = domain.publicModel(status);
      var publicFit = status ? domain.fit(status, publicID) : null;
      eyebrow = { text: 'Ocioso', tone: 'muted' };
      title = 'Nenhum modelo carregado';
      if (!status) {
        sub = 'Aguardando o status do edge.';
      } else if (publicFit && publicFit.fits) {
        sub = 'O próximo pedido carrega ' + domain.shortName(status, publicID) + ', que cabe agora' + (isNum(publicFit.margin) ? ' com ' + core.one(publicFit.margin) + ' GiB de margem de RAM.' : '.');
      } else {
        sub = 'O modelo público, ' + domain.shortName(status, publicID) + ', não cabe agora: ' + (publicFit ? core.lowerFirst(publicFit.text) : DASH) + '.';
      }
      noticeModel = domain.lens(snap, app.selectedModel, operation).id;
    }

    hero.setAttribute('data-phase', phase);
    setText('hero-eyebrow', eyebrow.text);
    setTone('hero-eyebrow', eyebrow.tone);
    setText('hero-title', title);
    setText('hero-sub', sub);
    show('hero-sub', !!sub);
    factList(facts);
    renderSteps(steps);
    heroNotice(snap, noticeModel);

    if (app.lastAnnounced !== eyebrow.text + title) {
      app.lastAnnounced = eyebrow.text + title;
      setText('phase-announcer', eyebrow.text + ': ' + title);
    }
    var rateNow = live && live.phase === 'generating' && isNum(live.tokens_per_second) ? ' · ' + core.rate(live.tokens_per_second) + ' tok/s' : '';
    document.title = (title || 'Monitor') + rateNow + ' · Local AI';
  }

  // ------------------------------------------------------------------ control bar

  function optionSuffix(status, id) {
    var verdict = domain.fit(status, id);
    if (verdict.active) {
      return 'carregado';
    }
    if (verdict.starting) {
      return 'carregando';
    }
    if (verdict.fits) {
      return verdict.reclaim ? 'cabe na troca' : 'cabe';
    }
    if (isNum(verdict.short) && verdict.resource) {
      return 'faltam ' + core.one(verdict.short) + ' GiB ' + (verdict.resource === 'ram' ? 'de RAM' : 'de commit');
    }
    return core.lowerFirst(verdict.text);
  }

  function selectable(status, id) {
    var verdict = domain.fit(status, id);
    return verdict.known && (verdict.fits || verdict.active);
  }

  // chosenModel keeps the operator's pick; before there is one it opens on
  // something useful to load - not the model already loaded.
  function chosenModel(status) {
    var active = status.active_model || '';
    if (app.selectedModel && domain.modelStatus(status, app.selectedModel)) {
      return app.selectedModel;
    }
    var publicID = domain.publicModel(status);
    if (publicID && publicID !== active) {
      return publicID;
    }
    var list = domain.models(status);
    for (var index = 0; index < list.length; index++) {
      if (list[index].id !== active && selectable(status, list[index].id)) {
        return list[index].id;
      }
    }
    return active || (list[0] ? list[0].id : '');
  }

  function chooseModel(id) {
    app.selectedModel = id;
    core.storageSet(SELECT_KEY, id || null);
    renderAll();
  }

  function renderControls(snap) {
    var shown = controlShown(snap);
    show('control', shown);
    if (!shown) {
      return;
    }
    var status = statusOf(snap);
    var operation = currentOperation(snap);
    var blocked = blocker(snap, operation);
    var select = $('model-select');
    var load = $('load-button');
    var unload = $('unload-button');
    var note = $('control-note');
    if (!status) {
      select.disabled = true;
      load.disabled = true;
      show(unload, false);
      setText(note, blocked);
      renderControlStatus(snap, operation);
      return;
    }
    var active = status.active_model || '';
    // While an operation is pending the list shows what it is doing.
    var selected = operationPending(operation) && operation.model && domain.modelStatus(status, operation.model) ? operation.model : chosenModel(status);
    // With the edge down the verdicts are a memory of a status that may no
    // longer hold; the list then names the models and nothing more.
    var offline = edgeDown(snap);
    var options = domain.models(status).map(function (model) {
      return {
        id: model.id,
        text: domain.prettyName(status, model.id) + (offline ? '' : ' — ' + optionSuffix(status, model.id)),
        disabled: !offline && !selectable(status, model.id)
      };
    });
    core.keyedList(select, options, function (option) { return option.id; }, function (option) {
      var element = node('option');
      element.value = option.id;
      return element;
    }, function (element, option) {
      setText(element, option.text);
      element.disabled = option.disabled;
    });
    if (select.value !== selected) {
      select.value = selected;
    }
    select.disabled = app.actionInFlight || app.actionRefreshAfter > 0 || operationPending(operation);

    var verdict = domain.fit(status, selected);
    var outlook = domain.vramOutlook(snap, selected);
    var short = domain.shortName(status, selected);
    setText('load-label', active && active !== selected ? 'Trocar para ' + short : 'Carregar ' + short);
    var reason = blocked || (selected === active ? 'Este modelo já está carregado.' : '') || (!verdict.fits ? verdict.text + (verdict.detail ? ' — ' + verdict.detail : '') + '.' : '');
    load.disabled = reason !== '';
    load.title = reason;
    show(unload, !!active);
    setText('unload-label', 'Descarregar ' + domain.shortName(status, active));
    unload.disabled = blocked !== '';
    unload.title = blocked || 'Encerra o processo de ' + domain.displayName(status, active) + ' e libera a memória';

    var noteText = reason;
    var noteTone = blocked ? 'muted' : !verdict.fits && selected !== active ? 'danger' : null;
    if (!noteText) {
      var parts = [];
      if (active) {
        parts.push('Descarrega ' + domain.shortName(status, active) + ' primeiro');
      }
      if (isNum(verdict.margin)) {
        parts.push((active ? 'cabe na troca com ' : 'cabe com ') + core.one(verdict.margin) + ' GiB de margem');
      }
      if (outlook && outlook.ratio >= 0.97) {
        parts.push('a VRAM ficaria em ' + core.percent(outlook.ratio) + (outlook.over > 0 ? ' e paginaria ~' + core.gibFromMiB(outlook.over) + ' GiB' : ''));
        noteTone = 'warn';
      }
      noteText = parts.join(' · ') + (parts.length ? '.' : '');
    }
    setText(note, noteText);
    setTone(note, noteTone);
    renderControlStatus(snap, operation);
  }

  // The result of the last operation stays on screen until the next one or
  // ten minutes, whichever comes first: confirming in the Windows dialog takes
  // the operator away from the page.
  function operationResult(snap, operation) {
    var status = statusOf(snap);
    var now = Date.now();
    if (app.localError && now - app.localError.at < LOCAL_ERROR_MS && !operationPending(operation)) {
      return { text: domain.actionError(app.localError.code), tone: 'danger', stop: app.localError.stop };
    }
    if (!operation) {
      if (snap.control && !snap.control.available) {
        return { text: domain.CONTROL_REASONS[snap.control.reason] || '', tone: 'muted' };
      }
      return null;
    }
    var isStop = operation.action === 'stop_source';
    var name = isStop ? operation.target : domain.shortName(status, operation.model);
    var finished = core.parseTime(operation.finished_at);
    var recent = !finished || serverNow() - finished.getTime() < RECENT_RESULT_MS;
    var when = finished ? ' (' + core.shortClock(operation.finished_at) + ')' : '';
    switch (operation.state) {
      case 'awaiting_confirmation':
        return { text: 'Confirme na janela do Windows que abriu. Sem resposta em 45 s, nada é feito.', tone: 'info', busy: true, stop: isStop };
      case 'running':
        return { text: isStop ? 'Encerrando ' + name + '…' : (operation.action === 'unload' ? 'Descarregando ' : 'Carregando ') + name + '…', tone: 'info', busy: true, stop: isStop };
      case 'succeeded':
        return recent ? {
          text: (isStop ? name + ' encerrado: o modelo foi liberado' : name + (operation.action === 'unload' ? ' descarregado' : ' carregado')) +
            (isNum(operation.duration_ms) ? ' em ' + core.duration(operation.duration_ms) : '') + when + '.', tone: 'accent', stop: isStop
        } : null;
      case 'failed':
        return recent ? { text: domain.actionError(operation.error) + when, tone: 'danger', stop: isStop } : null;
      case 'declined':
        return recent ? { text: 'Operação cancelada na confirmação' + when + '.', tone: 'muted', stop: isStop } : null;
      case 'expired':
        return recent ? { text: 'A confirmação expirou; nada foi feito' + when + '.', tone: 'muted', stop: isStop } : null;
    }
    return null;
  }

  function renderControlStatus(snap, operation) {
    var result = operationResult(snap, operation);
    var line = $('control-status');
    setText(line, result ? result.text : '');
    setTone(line, result ? result.tone : null);
    setAttr(line, 'data-busy', result && result.busy ? 'true' : 'false');
    show(line, !!result && !!result.text);
    ['sources-status', 'other-status'].forEach(function (id) {
      var element = $(id);
      var shown = !!result && !!result.stop && !!result.text;
      setText(element, shown ? result.text : '');
      setTone(element, shown ? result.tone : null);
      setAttr(element, 'data-busy', shown && result.busy ? 'true' : 'false');
      show(element, shown);
    });
  }

  // ------------------------------------------------------------------ fits

  function setMeter(prefix, segments) {
    ['a', 'b', 'c'].forEach(function (slot, index) {
      var element = $(prefix + '-' + slot);
      var segment = segments[index] || null;
      core.setWidth(element, segment ? segment.ratio : 0);
      setAttr(element, 'data-fill', segment ? segment.fill : null);
    });
  }

  function setFit(prefix, card) {
    setText(prefix + '-name', card.name);
    setText(prefix + '-value', card.value);
    setText(prefix + '-unit', card.unit);
    var chip = $(prefix + '-chip');
    setText(chip, card.chip || '');
    setTone(chip, card.chipTone || 'muted');
    show(chip, !!card.chip);
    setMeter(prefix, card.segments || []);
    setText(prefix + '-sub', card.sub || DASH);
    setTone(prefix + '-sub', card.subTone || null);
  }

  function renderFits(snap) {
    var status = edgeDown(snap) ? null : statusOf(snap);
    var hardware = snap.hardware || {};
    var operation = currentOperation(snap);
    var lens = domain.lens(snap, chosenModelSafe(snap), operation);
    var id = lens.id;
    var entry = status ? domain.modelStatus(status, id) : null;
    var capacity = entry ? entry.capacity || {} : {};
    var progress = snap.activity && snap.activity.progress;
    var process = hardware.model_process;
    var loaded = !!(status && status.active_model && status.active_model === id && !progress);
    var admitted = !!(status && status.active_model && status.active_model === id);
    var short = id ? domain.shortName(status, id) : '';
    var verdict = status && id ? domain.fit(status, id) : null;

    // VRAM
    var total = isNum(hardware.vram_total_mib) ? hardware.vram_total_mib : isNum(capacity.device_vram_gib) ? capacity.device_vram_gib * 1024 : null;
    var used = hardware.vram_dedicated_mib;
    var vram = { name: 'VRAM', value: core.gibFromMiB(used), unit: total ? '/ ' + core.gibFromMiB(total) + ' GiB' : 'GiB', segments: [] };
    if (isNum(used) && total) {
      var modelMiB = process && isNum(process.vram_dedicated_mib) ? process.vram_dedicated_mib : 0;
      var others = Math.max(used - modelMiB, 0);
      var occupancy = used / total;
      if (progress && progress.stage === 'loading' && isNum(progress.vram_target_mib)) {
        var have = isNum(progress.vram_mib) ? progress.vram_mib : 0;
        var end = others + progress.vram_target_mib;
        vram.name = 'VRAM · ' + short + ' carregando';
        vram.segments = [{ ratio: others / total, fill: 'base' }, { ratio: have / total, fill: 'info' }, { ratio: Math.max(progress.vram_target_mib - have, 0) / total, fill: 'stripe-info' }];
        vram.chip = end > total ? 'apertado' : core.percent(end / total);
        vram.chipTone = end > total * 0.97 ? 'warn' : 'muted';
        vram.sub = 'Ao terminar: ' + core.gibFromMiB(end) + ' de ' + core.gibFromMiB(total) + ' GiB' + (end > total ? ' — paginaria ~' + core.gibFromMiB(end - total) + ' GiB' : '');
        vram.subTone = end > total ? 'warn' : null;
      } else if (loaded) {
        vram.name = 'VRAM · ' + short;
        vram.segments = [{ ratio: others / total, fill: 'base' }, { ratio: modelMiB / total, fill: 'model' }];
        vram.chip = core.percent(occupancy);
        vram.chipTone = occupancy >= 0.97 ? 'danger' : occupancy >= 0.92 ? 'warn' : 'muted';
        var state = status.gpu_memory ? status.gpu_memory.state : '';
        vram.sub = 'Modelo ' + core.gibFromMiB(modelMiB) + ' GiB · resto do sistema ' + core.gibFromMiB(others) + ' GiB' +
          (state === 'pressured' ? ' · risco de paginação' : state === 'elevated' ? ' · ocupação alta' : '');
        vram.subTone = state === 'pressured' ? 'danger' : state === 'elevated' || occupancy >= 0.95 ? 'warn' : null;
      } else if (id && status) {
        var outlook = domain.vramOutlook(snap, id);
        vram.name = 'VRAM · se carregar ' + short;
        if (outlook) {
          var over = outlook.total > outlook.device;
          vram.segments = [{ ratio: others / total, fill: 'base' }, null, { ratio: outlook.model / total, fill: over ? 'stripe-warn' : 'stripe-ok' }];
          vram.chip = over ? 'apertado' : core.percent(outlook.ratio);
          vram.chipTone = over || outlook.ratio >= 0.97 ? 'warn' : 'accent';
          vram.sub = 'Com o modelo: ' + core.gibFromMiB(outlook.total) + ' de ' + core.gibFromMiB(outlook.device) + ' GiB' +
            (over ? ' — paginaria ~' + core.gibFromMiB(outlook.over) + ' GiB' : '');
          vram.subTone = over ? 'warn' : null;
        } else {
          vram.segments = [{ ratio: occupancy, fill: 'base' }];
          vram.sub = core.percent(occupancy) + ' ocupada';
        }
      } else {
        vram.segments = [{ ratio: occupancy, fill: 'base' }];
        vram.sub = core.percent(occupancy) + ' ocupada';
      }
    }
    setFit('fit-vram', vram);

    // RAM física and commit share one shape: what is unavailable, and what
    // the lens model would take on top.
    function memoryCard(label, usedBytes, totalBytes, headroomGiB, requiredGiB, modelBytes, kind) {
      var card = { name: label, value: core.gib(usedBytes), unit: isNum(totalBytes) ? '/ ' + core.gib(totalBytes) + ' GiB' : 'GiB', segments: [] };
      if (!isNum(usedBytes) || !isNum(totalBytes) || totalBytes <= 0) {
        return card;
      }
      var ratio = usedBytes / totalBytes;
      if (admitted && progress) {
        // Already admitted and on its way in: what it holds so far, not a
        // verdict it has already passed.
        var holding = isNum(modelBytes) ? modelBytes : 0;
        card.name = label + ' · ' + short + ' carregando';
        card.segments = [{ ratio: Math.max(usedBytes - holding, 0) / totalBytes, fill: 'base' }, { ratio: holding / totalBytes, fill: 'info' }];
        card.chip = 'admitido';
        card.chipTone = 'accent';
        card.sub = isNum(requiredGiB) ? 'Pediu ' + core.one(requiredGiB) + ' GiB ao ser admitido · ' + core.percent(ratio) + ' em uso' : core.percent(ratio) + ' em uso';
        return card;
      }
      if (loaded && isNum(modelBytes)) {
        card.name = label + ' · ' + short;
        card.segments = [{ ratio: Math.max(usedBytes - modelBytes, 0) / totalBytes, fill: 'base' }, { ratio: modelBytes / totalBytes, fill: 'model' }];
        card.chip = core.percent(ratio);
        card.chipTone = ratio >= 0.95 ? 'danger' : ratio >= 0.9 ? 'warn' : 'muted';
        card.sub = short + ' ' + core.gib(modelBytes) + ' GiB · ' + core.percent(ratio) + ' em uso';
        return card;
      }
      if (id && status && isNum(headroomGiB) && isNum(requiredGiB) && !loaded) {
        var unavailable = Math.max(totalBytes - headroomGiB * core.GIB, 0);
        var fits = headroomGiB >= requiredGiB;
        card.name = label + (progress ? ' · ' + short + ' carregando' : ' · se carregar ' + short);
        card.segments = [{ ratio: unavailable / totalBytes, fill: 'base' }, null, { ratio: requiredGiB * core.GIB / totalBytes, fill: fits ? 'stripe-ok' : 'stripe-danger' }];
        card.chip = fits ? 'cabe' : 'faltam ' + core.one(requiredGiB - headroomGiB) + ' GiB';
        card.chipTone = fits ? 'accent' : 'danger';
        card.sub = 'Pede ' + core.one(requiredGiB) + ' GiB · ' + (kind === 'ram' ? 'há ' + core.one(headroomGiB) + ' livres' : 'folga ' + core.one(headroomGiB) + ' GiB') +
          (verdict && verdict.reclaim ? ' na troca' : '');
        card.subTone = fits ? null : 'danger';
        return card;
      }
      card.segments = [{ ratio: ratio, fill: 'base' }];
      card.chip = core.percent(ratio);
      card.chipTone = ratio >= 0.95 ? 'danger' : ratio >= 0.9 ? 'warn' : 'muted';
      card.sub = core.percent(ratio) + (kind === 'ram' ? ' em uso' : ' do limite');
      return card;
    }
    setFit('fit-ram', memoryCard('RAM física', hardware.ram_used_bytes, hardware.ram_total_bytes, capacity.physical_headroom_gib,
      capacity.required_physical_gib, process ? process.private_bytes : null, 'ram'));
    setFit('fit-commit', memoryCard('Commit', hardware.commit_used_bytes, hardware.commit_limit_bytes, capacity.commit_headroom_gib,
      capacity.required_commit_gib, null, 'commit'));

    // GPU: how busy, and with what.
    var engines = hardware.gpu_engines || {};
    var gpu = { name: 'GPU', value: isNum(hardware.gpu_util) ? core.int(hardware.gpu_util) : DASH, unit: '%', segments: [] };
    if (isNum(hardware.gpu_util)) {
      gpu.segments = [{ ratio: hardware.gpu_util / 100, fill: loaded || (snap.activity && snap.activity.live) ? 'model' : 'base' }];
    }
    var engineParts = [];
    [['compute', 'compute'], ['3d', '3D'], ['video', 'vídeo'], ['copy', 'cópia']].forEach(function (pair) {
      if (isNum(engines[pair[0]]) && engines[pair[0]] >= 1) {
        engineParts.push(pair[1] + ' ' + core.int(engines[pair[0]]) + '%');
      }
    });
    var videoHog = (hardware.gpu_processes || []).filter(function (p) { return isNum(p.video_util) && p.video_util >= 10 && p.name.toLowerCase() !== 'llama-server.exe'; })[0];
    if (videoHog) {
      gpu.chip = 'vídeo ' + core.int(videoHog.video_util) + '%';
      gpu.chipTone = 'warn';
    }
    gpu.sub = (engineParts.join(' · ') || hardware.gpu_name || 'utilização do motor mais ocupado') + (videoHog ? ' · ' + videoHog.name : '');
    gpu.subTone = videoHog ? 'warn' : null;
    setFit('fit-gpu', gpu);
  }

  function chosenModelSafe(snap) {
    var status = statusOf(snap);
    return status ? chosenModel(status) : app.selectedModel;
  }

  // ------------------------------------------------------------------ sensors

  function setTile(name, value, sub, tag, tagTone) {
    setText('tile-' + name + '-value', value);
    setText('tile-' + name + '-sub', sub || DASH);
    var chip = $('tile-' + name + '-tag');
    if (chip) {
      setText(chip, tag || '');
      setTone(chip, tagTone || 'muted');
      show(chip, !!tag);
    }
  }

  // renderContext describes the last measured request's context: how full its
  // window was, how much of the prompt came from the cache. The window is the
  // one the request ran with, recorded with it; the model a tool runs now may
  // be another, and is never used to fill in a window the record lacks.
  function renderContext(snap) {
    var status = statusOf(snap);
    var records = (Array.isArray(snap.requests) ? snap.requests : []).concat(
      (Array.isArray(snap.external_activity) ? snap.external_activity : []).filter(function (record) { return record.measured === 'server-log'; }));
    records.sort(function (a, b) {
      var x = core.parseTime(a.started_at);
      var y = core.parseTime(b.started_at);
      return (y ? y.getTime() : 0) - (x ? x.getTime() : 0);
    });
    var latest = records.filter(function (record) { return isNum(record.prompt_tokens); })[0];
    var tile = document.querySelector('.tile[data-tile="context"]');
    var parts = { cache: $('tile-context-cache'), fresh: $('tile-context-new'), out: $('tile-context-out') };
    if (!latest) {
      setTile('context', DASH, snap.edge.telemetry === 'unavailable' ? 'sem telemetria por requisição' : 'nenhuma requisição medida ainda');
      [parts.cache, parts.fresh, parts.out].forEach(function (element) { core.setWidth(element, 0); });
      setTone(tile, null);
      return;
    }
    var prompt = latest.prompt_tokens;
    var output = isNum(latest.output_tokens) ? latest.output_tokens : 0;
    var cached = isNum(latest.cached_tokens) ? latest.cached_tokens : null;
    var used = prompt + output;
    var contextWindow = isNum(latest.context_tokens) && latest.context_tokens > 0 ? latest.context_tokens : null;
    var fill = contextWindow ? used / contextWindow : null;
    var external = latest.via === 'server-log' || latest.measured === 'server-log';
    var entry = external ? null : domain.modelStatus(status, latest.model);
    var threshold = entry && entry.profile && isNum(entry.profile.compact_threshold_tokens) ? entry.profile.compact_threshold_tokens : null;
    var sub = [core.tokens(used) + (contextWindow ? ' de ' + core.tokens(contextWindow) : '') + ' tokens'];
    if (cached !== null && prompt > 0) {
      sub.push('cache ' + core.percent(cached / prompt));
    }
    if (threshold) {
      sub.push('compacta em ' + core.tokens(threshold));
    }
    sub.push(external ? latest.source_label || latest.label || '' : domain.shortName(status, latest.model));
    var tone = fill === null ? null : fill >= 0.9 ? 'danger' : fill >= 0.75 ? 'warn' : null;
    setTile('context', fill === null ? DASH : core.int(fill * 100), sub.filter(Boolean).join(' · '),
      tone === 'danger' ? 'quase cheio' : tone === 'warn' ? 'alto' : '', tone);
    setTone(tile, tone);
    var base = contextWindow || used || 1;
    core.setWidth(parts.cache, cached !== null ? cached / base : 0);
    setAttr(parts.cache, 'data-fill', 'model');
    core.setWidth(parts.fresh, (prompt - (cached || 0)) / base);
    setAttr(parts.fresh, 'data-fill', 'info');
    core.setWidth(parts.out, output / base);
    setAttr(parts.out, 'data-fill', 'warn');
    $('tile-context-sub').title = 'Última requisição medida, ' + core.clock(latest.started_at) + ': verde é o prompt que veio do cache, azul o prompt novo, âmbar a saída.';
  }

  function renderSensors(snap) {
    renderContext(snap);
    var hardware = snap.hardware || {};
    var history = snap.history || {};
    var activity = snap.activity || {};
    var live = activity.live;
    var external = activity.phase === 'external' ? activity.external : null;
    var requests = Array.isArray(snap.requests) ? snap.requests : [];
    var lastMeasured = requests.filter(function (record) { return isNum(record.decode_tokens_per_second); })[0];

    if (external && isNum(external.tokens_per_second)) {
      setTile('speed', core.rate(external.tokens_per_second), external.label + ' · informado pelo servidor', 'ao vivo', 'accent');
    } else if (activity.phase === 'generating' && live) {
      setTile('speed', core.rate(live.tokens_per_second), core.int(live.output_tokens) + ' tokens · 1º em ' + core.duration(live.ttft_ms), 'ao vivo', 'accent');
    } else if (lastMeasured) {
      setTile('speed', core.rate(lastMeasured.decode_tokens_per_second), 'leitura ' + core.rate(lastMeasured.prompt_tokens_per_second) + ' tok/s · ' +
        domain.shortName(statusOf(snap), lastMeasured.model) + ' · ' + core.shortClock(lastMeasured.started_at), 'última', 'muted');
    } else {
      setTile('speed', DASH, snap.edge.telemetry === 'unavailable' ? 'telemetria indisponível neste edge' : 'nenhuma requisição ainda');
    }
    core.drawSpark('speed', history.tokens_per_second, Math.max(10, core.seriesMax(history.tokens_per_second) * 1.15));

    var energy = snap.energy || {};
    var powerParts = [];
    if (isNum(energy.session_wh)) {
      powerParts.push('sessão ' + core.energyText(energy.session_wh));
      if (isNum(energy.observed_seconds) && energy.observed_seconds >= 60) {
        powerParts.push('média ' + core.int(energy.session_wh * 3600 / energy.observed_seconds) + ' W');
      }
    }
    setTile('power', isNum(hardware.power_w) ? core.int(hardware.power_w) : DASH,
      isNum(hardware.power_w) ? powerParts.join(' · ') || 'consumo da placa' : hardware.gpu_name ? 'o driver não informa a energia desta GPU' : DASH,
      hardware.power_source === 'amd-adl' ? 'AMD' : hardware.power_source || '', 'muted');
    core.drawSpark('power', history.power_w, Math.max(50, core.seriesMax(history.power_w) * 1.15));

    var tempParts = [];
    if (isNum(hardware.gpu_hotspot_c)) {
      tempParts.push('ponto quente ' + core.int(hardware.gpu_hotspot_c) + ' °C');
    }
    if (isNum(hardware.gpu_clock_mhz)) {
      tempParts.push('núcleo ' + core.one(hardware.gpu_clock_mhz / 1000) + ' GHz');
    }
    var hot = isNum(hardware.gpu_hotspot_c) ? hardware.gpu_hotspot_c : null;
    var edgeTemp = isNum(hardware.gpu_temp_c) ? hardware.gpu_temp_c : null;
    var tempTone = hot !== null ? (hot >= 95 ? 'danger' : hot >= 88 ? 'warn' : null) : edgeTemp !== null ? (edgeTemp >= 85 ? 'danger' : edgeTemp >= 78 ? 'warn' : null) : null;
    setTile('temp', isNum(hardware.gpu_temp_c) ? core.int(hardware.gpu_temp_c) : DASH, tempParts.join(' · ') || 'temperatura da GPU',
      tempTone === 'danger' ? 'muito quente' : tempTone === 'warn' ? 'quente' : '', tempTone);
    setTone(document.querySelector('.tile[data-tile="temp"]'), tempTone);
    core.drawSpark('temp', history.gpu_temp_c, Math.max(90, core.seriesMax(history.gpu_temp_c) * 1.1));

    var machine = snap.machine || {};
    var topology = machine.cores && machine.threads ? machine.cores + ' núcleos · ' + machine.threads + ' threads' : machine.threads ? machine.threads + ' threads' : '';
    setTile('cpu', isNum(hardware.cpu_util) ? core.int(hardware.cpu_util) : DASH, [core.shortCPU(machine.cpu_name), topology].filter(Boolean).join(' · ') || DASH);
    core.drawSpark('cpu', history.cpu_util, 100);

    var diskTotal = isNum(hardware.disk_read_bytes_per_second) || isNum(hardware.disk_write_bytes_per_second) ?
      (hardware.disk_read_bytes_per_second || 0) + (hardware.disk_write_bytes_per_second || 0) : null;
    var total = core.throughput(diskTotal);
    var read = core.throughput(hardware.disk_read_bytes_per_second);
    var write = core.throughput(hardware.disk_write_bytes_per_second);
    setText('tile-disk-unit', total.unit);
    setTile('disk', total.value, 'leitura ' + read.value + ' ' + read.unit + ' · escrita ' + write.value + ' ' + write.unit);
    core.drawSpark('disk', history.disk_bytes_per_second, Math.max(1e6, core.seriesMax(history.disk_bytes_per_second) * 1.15));

    var status = edgeDown(snap) ? null : statusOf(snap);
    var verdict = status && status.gpu_memory ? status.gpu_memory.state : null;
    var verdicts = {
      ok: { tag: 'normal', tone: 'accent', sub: 'uso dentro da margem observada' },
      elevated: { tag: 'elevada', tone: 'warn', sub: 'a VRAM está quase cheia' },
      pressured: { tag: 'pressão alta', tone: 'danger', sub: 'risco de paginação da VRAM' }
    };
    var judged = verdicts[verdict];
    var shared = judged ? judged.sub : 'memória do sistema usada pela GPU';
    var proc = hardware.model_process;
    var hint = shared + '.';
    if (proc && proc.count === 1 && isNum(proc.vram_shared_mib)) {
      shared = 'llama-server ' + core.int(proc.vram_shared_mib) + ' MiB';
      if (isNum(proc.shared_delta_mib)) {
        var delta = Math.round(proc.shared_delta_mib);
        shared += ' · ' + (delta > 0 ? '+' : '') + core.int(delta) + ' MiB';
        hint += ' Variação desde a última amostra em repouso do mesmo processo.';
      }
      hint += ' O contador do processo e o total da placa podem incluir alocações compartilhadas. Confira a velocidade de leitura do pedido.';
    }
    setTile('shared', core.gibFromMiB(hardware.vram_shared_mib), shared, judged ? judged.tag : '', judged ? judged.tone : null);
    $('tile-shared-sub').title = hint;
    setTone(document.querySelector('.tile[data-tile="shared"]'), judged && judged.tone !== 'accent' ? judged.tone : null);
    core.drawSpark('shared', history.vram_shared_mib, Math.max(2048, core.seriesMax(history.vram_shared_mib) * 1.15));
  }

  // ------------------------------------------------------------------ requests

  function requestKey(record) {
    return [record.source_id || record.label || 'edge', record.started_at, record.model, record.route || ''].join('|');
  }

  // requestRow is one table row, created once per request and updated in
  // place: a request's numbers fill in as the edge learns them.
  function createRequestRow() {
    var cells = [];
    for (var index = 0; index < 8; index++) {
      cells.push(node('td'));
    }
    cells[0].className = 'dim';
    cells[1].className = 'model-cell';
    cells[1].appendChild(node('span', { className: 'model-name' }));
    cells[1].appendChild(node('span', { className: 'via' }));
    cells[2].className = 'status-cell';
    cells[3].className = 'n';
    cells[4].className = 'n dim';
    cells[5].className = 'n';
    cells[6].className = 'n';
    cells[7].className = 'n dim';
    return node('tr', {}, cells);
  }

  function updateRequestRow(row, view) {
    var cells = row.children;
    setAttr(row, 'data-live', view.live ? 'true' : null);
    setText(cells[0], view.time);
    setText(cells[1].firstChild, view.model);
    setText(cells[1].lastChild, view.via);
    cells[1].title = view.title || '';
    var badgeKey = JSON.stringify(view.badges);
    if (cells[2].getAttribute('data-render-key') !== badgeKey) {
      cells[2].setAttribute('data-render-key', badgeKey);
      cells[2].replaceChildren.apply(cells[2], view.badges.map(function (badge) {
        return node('span', { className: 'badge', text: badge.text, tone: badge.tone, title: badge.title });
      }));
    }
    setText(cells[3], view.prompt);
    cells[3].title = view.promptTitle || '';
    setText(cells[4], view.cached);
    setText(cells[5], view.output);
    cells[5].title = view.outputTitle || '';
    setText(cells[6], view.rate);
    cells[6].title = view.rateTitle || '';
    setText(cells[7], view.duration);
    cells[7].title = view.durationTitle || '';
  }

  function requestTitle(record) {
    return [record.model, record.tier, record.variant, record.runtime_id].filter(Boolean).join(' · ');
  }

  function requestTimingTitle(record) {
    var times = [];
    if (isNum(record.ttft_ms)) {
      times.push('1º token em ' + core.duration(record.ttft_ms));
    }
    if (isNum(record.first_text_ms)) {
      times.push('1º texto em ' + core.duration(record.first_text_ms));
    }
    return times.join(' · ');
  }

  function requestView(status, record) {
    var external = record.via === 'server-log' || record.measured === 'server-log';
    var estimate = !!record.measured && record.measured !== 'server-log';
    var finish = estimate ? { text: record.truncated ? 'limite' : 'externa', tone: record.truncated ? 'warn' : 'info' } : domain.finishOf(record);
    var badges = [{ text: finish.text, tone: finish.tone }];
    if (record.cold_start) {
      badges.push({ text: 'frio', tone: 'info', title: 'Esta requisição esperou o modelo carregar' });
    }
    var evidence = record.measurements || {};
    var name = external || estimate ? (record.model || record.label || record.source_label) : domain.shortName(status, record.model);
    var via = external ? (record.source_label || record.label) + ' · log do servidor' : estimate ? (record.label || '') + ' · estimado pelo uso da GPU' :
      'cia-edge' + (record.route ? ' · ' + domain.routeLabel(record.route) : '');
    var decode = isNum(record.decode_tokens_per_second) ? record.decode_tokens_per_second : record.tokens_per_second;
    var rates = [domain.metricEvidence(evidence.decode_rate, decode)];
    if (isNum(record.prompt_tokens_per_second)) {
      rates.push('Leitura de ' + core.rate(record.prompt_tokens_per_second) + ' tok/s');
    }
    if (Number.isSafeInteger(record.draft_n_accepted) && Number.isSafeInteger(record.draft_n) &&
        record.draft_n > 0 && record.draft_n_accepted >= 0 && record.draft_n_accepted <= record.draft_n) {
      rates.push(core.int(record.draft_n_accepted) + ' de ' + core.int(record.draft_n) + ' tokens de rascunho aceitos (' + core.percent(record.draft_n_accepted / record.draft_n) + ')');
      // A stricter draft threshold may raise acceptance while contributing fewer tokens.
      // Stream events are not output token counts.
      if (!estimate && !record.output_estimated && Number.isSafeInteger(record.output_tokens) &&
          record.output_tokens > 0 && record.draft_n_accepted <= record.output_tokens) {
        rates.push('Aceitos equivalem a ' + core.percent(record.draft_n_accepted / record.output_tokens) + ' da saída');
      }
    }
    return {
      time: core.clock(record.started_at), model: name, via: via, title: requestTitle(record), badges: badges,
      prompt: core.int(record.prompt_tokens), promptTitle: domain.metricEvidence(evidence.prompt, record.prompt_tokens),
      cached: isNum(record.cached_tokens) ? core.int(record.cached_tokens) : DASH,
      output: (record.output_estimated ? '≈' : '') + core.int(record.output_tokens), outputTitle: domain.metricEvidence(evidence.output, record.output_tokens),
      rate: (evidence.decode_rate === 'wall-clock-estimate' ? '≈' : '') + core.rate(decode), rateTitle: rates.filter(Boolean).join(' · '), durationTitle: requestTimingTitle(record),
      duration: core.duration(record.duration_ms), failed: !!finish.failed, external: external || estimate
    };
  }

  function liveView(status, live) {
    var ceiling = isNum(live.max_output_tokens) ? live.max_output_tokens : null;
    return {
      time: 'agora', model: domain.shortName(status, live.model), via: 'cia-edge · ' + (domain.routeLabel(live.route) || '') + ' · ao vivo', title: requestTitle(live), durationTitle: requestTimingTitle(live),
      badges: [{ text: live.phase === 'generating' ? 'gerando' : 'lendo', tone: 'accent' }].concat(live.cold_start ? [{ text: 'frio', tone: 'info' }] : []),
      prompt: DASH, cached: DASH, output: core.int(live.output_tokens) + (ceiling ? ' / ' + core.tokens(ceiling) : ''),
      rate: live.phase === 'generating' ? core.rate(live.tokens_per_second) : DASH, duration: core.duration(live.elapsed_ms), live: true
    };
  }

  function combinedTotals(totals, logged) {
    if (!totals && logged.length === 0) {
      return null;
    }
    var sum = totals ? {
      requests: totals.requests, failed: totals.failed, prompt_tokens: totals.prompt_tokens, cached_tokens: totals.cached_tokens,
      output_tokens: totals.output_tokens, timed_prompt_tokens: totals.timed_prompt_tokens, prompt_ms: totals.prompt_ms,
      timed_output_tokens: totals.timed_output_tokens, decode_ms: totals.decode_ms, since: totals.since
    } : { requests: 0, failed: 0, prompt_tokens: 0, cached_tokens: 0, output_tokens: 0, timed_prompt_tokens: 0, prompt_ms: 0, timed_output_tokens: 0, decode_ms: 0, since: null };
    logged.forEach(function (record) {
      var prompt = isNum(record.prompt_tokens) ? record.prompt_tokens : 0;
      var cached = isNum(record.cached_tokens) ? record.cached_tokens : 0;
      var output = isNum(record.output_tokens) ? record.output_tokens : 0;
      sum.requests += 1;
      sum.prompt_tokens += prompt;
      sum.cached_tokens += cached;
      sum.output_tokens += output;
      if (isNum(record.prompt_ms) && record.prompt_ms > 0) {
        sum.timed_prompt_tokens += Math.max(prompt - cached, 0);
        sum.prompt_ms += record.prompt_ms;
      }
      if (isNum(record.decode_ms) && record.decode_ms > 0) {
        sum.timed_output_tokens += output;
        sum.decode_ms += record.decode_ms;
      }
    });
    return sum;
  }

  function renderRequests(snap, inference, stale) {
    var status = statusOf(snap);
    var records = Array.isArray(snap.requests) ? snap.requests.slice() : [];
    (Array.isArray(snap.external_activity) ? snap.external_activity : []).forEach(function (record) {
      if (record.measured !== 'server-log') {
        records.push(record);
      }
    });
    records.sort(function (a, b) {
      var x = core.parseTime(a.started_at);
      var y = core.parseTime(b.started_at);
      return (y ? y.getTime() : 0) - (x ? x.getTime() : 0);
    });
    var rows = records.slice(0, 10).map(function (record) { return { key: requestKey(record), view: requestView(status, record) }; });
    var live = snap.activity && snap.activity.live;
    if (live) {
      rows.unshift({ key: 'live|' + live.started_at, view: liveView(status, live) });
    }
    var body = $('requests-body');
    core.keyedList(body, rows, function (row) { return row.key; }, createRequestRow, function (element, row) {
      updateRequestRow(element, row.view);
    });
    setAttr(body.parentNode, 'data-stale', stale ? 'true' : 'false');
    show('requests-empty', rows.length === 0);
    setText('requests-empty', snap.edge.telemetry === 'unavailable' ? 'Este edge ainda não publica telemetria por requisição.' :
      'Nenhuma requisição ainda. As de outras ferramentas aparecem aqui quando o log do servidor delas é lido.');

    var logged = (Array.isArray(snap.external_activity) ? snap.external_activity : []).filter(function (record) { return record.measured === 'server-log'; });
    var totals = combinedTotals(inference ? inference.totals : null, logged);
    if (totals) {
      setText('requests-hint', inference && inference.totals ? 'desde ' + core.dateTime(inference.totals.since) : '');
      setText('total-requests', core.int(totals.requests));
      setText('total-failed', core.int(totals.failed));
      setTone('total-failed', totals.failed > 0 ? 'danger' : null);
      setText('total-prompt', core.tokens(totals.prompt_tokens));
      setText('total-cached', core.tokens(totals.cached_tokens) + (totals.prompt_tokens > 0 ? ' · ' + core.percent(totals.cached_tokens / totals.prompt_tokens) : ''));
      setText('total-output', core.tokens(totals.output_tokens));
      setText('total-prompt-rate', totals.prompt_ms > 0 ? core.rate(totals.timed_prompt_tokens / (totals.prompt_ms / 1000)) + ' tok/s' : DASH);
      setText('total-decode-rate', totals.decode_ms > 0 ? core.rate(totals.timed_output_tokens / (totals.decode_ms / 1000)) + ' tok/s' : DASH);
    } else {
      setText('requests-hint', '');
      ['total-requests', 'total-failed', 'total-prompt', 'total-cached', 'total-output', 'total-prompt-rate', 'total-decode-rate'].forEach(function (id) {
        setText(id, DASH);
      });
    }
  }

  // ------------------------------------------------------------------ timeline

  function eventKey(event) {
    return [event.at, event.code, event.model || '', event.source || '', event.detail || ''].join('|');
  }

  function renderEventList(container, events, status) {
    core.keyedList(container, events, eventKey, function () {
      return node('li', { className: 'timeline-item' }, [
        node('span', { className: 'timeline-time' }),
        node('span', { className: 'timeline-dot' }),
        node('span', { className: 'timeline-body' }, [node('span', { className: 'timeline-text' }), node('span', { className: 'timeline-detail' })])
      ]);
    }, function (element, event) {
      var text = domain.eventText(event, status);
      setText(element.querySelector('.timeline-time'), core.shortClock(event.at));
      element.querySelector('.timeline-time').title = core.clock(event.at);
      setTone(element.querySelector('.timeline-dot'), domain.eventTone(event));
      setText(element.querySelector('.timeline-text'), text.text);
      setText(element.querySelector('.timeline-detail'), text.detail || '');
      show(element.querySelector('.timeline-detail'), !!text.detail);
    });
  }

  function renderTimeline(snap) {
    var events = (Array.isArray(snap.timeline) ? snap.timeline : []).filter(function (event) { return event.code !== 'op_requested'; }).slice(0, 8);
    renderEventList($('timeline-list'), events, statusOf(snap));
    show('timeline-empty', events.length === 0);
  }

  // ------------------------------------------------------------------ sources

  function modelDetail(model) {
    var parts = [];
    if (model.arch) {
      parts.push(model.arch);
    }
    if (model.params) {
      parts.push(model.params);
    }
    if (isNum(model.context_loaded)) {
      parts.push('janela ' + core.tokens(model.context_loaded) + (isNum(model.context_max) && model.context_max > model.context_loaded ? ' de ' + core.tokens(model.context_max) : ''));
    } else if (isNum(model.context_max)) {
      parts.push('até ' + core.tokens(model.context_max) + ' de contexto');
    }
    if (isNum(model.vram_mib)) {
      parts.push(core.size(model.vram_mib) + ' na VRAM');
    }
    return parts.join(' · ');
  }

  function modelLine(model) {
    return node('li', {}, [
      node('span', { className: 'model-id', text: model.id }),
      model.quantization ? node('span', { className: 'chip', text: model.quantization }) : null,
      node('span', { className: 'detail', text: modelDetail(model) })
    ]);
  }

  function stopOptions(snap) {
    var control = snap.control || {};
    return { available: !!control.stop_available, busy: app.actionInFlight || app.actionRefreshAfter > 0 || operationPending(currentOperation(snap)) };
  }

  function sourceCard(source, options) {
    var generating = source.activity === 'generating';
    var head = [node('span', { className: 'source-name', text: source.label || source.kind })];
    if (source.status === 'protected') {
      head.push(node('span', { className: 'badge', text: 'API protegida', tone: 'warn' }));
    } else if (source.status === 'no-api') {
      head.push(node('span', { className: 'badge', text: 'sem API', tone: 'muted' }));
    }
    head.push(node('span', { className: 'badge', text: generating ? 'gerando' : 'ocioso', tone: generating ? 'accent' : 'muted',
      title: source.activity_basis === 'slots' ? 'Informado pelo servidor' : 'Inferido pelo uso da GPU pelo processo' }));
    head.push(node('span', { className: 'source-meta', text: [source.process, source.pid ? 'PID ' + source.pid : '', source.endpoint].filter(Boolean).join(' · ') }));
    var children = [node('div', { className: 'source-head' }, head)];
    var models = Array.isArray(source.models) ? source.models : [];
    if (models.length > 0) {
      children.push(node('ul', { className: 'source-models' }, models.map(modelLine)));
    } else if (source.status === 'ok') {
      children.push(node('p', { className: 'source-note', text: 'Nenhum modelo carregado.' }));
    }
    var library = Array.isArray(source.library) ? source.library : [];
    if (options.library && library.length > 0) {
      var details = node('details', { className: 'source-library' }, [
        node('summary', { text: 'Instalados, disponíveis para carregar (' + library.length + ')' }),
        node('ul', { className: 'source-models' }, library.map(modelLine))
      ]);
      details.open = !!app.openLibraries && !!app.openLibraries[source.id];
      details.addEventListener('toggle', function () {
        app.openLibraries = app.openLibraries || {};
        app.openLibraries[source.id] = details.open;
      });
      children.push(details);
    }
    if (source.note) {
      children.push(node('p', { className: 'source-note', text: source.note }));
    }
    if (source.metering === 'server-log') {
      children.push(node('p', { className: 'source-note', text: 'Requisições medidas no log do servidor: aparecem na tabela com tokens, cache e velocidade.' }));
    } else if (source.metering_note) {
      children.push(node('p', { className: 'source-note', text: source.metering_note }));
    }
    var usage = [];
    if (isNum(source.vram_dedicated_mib)) {
      usage.push('VRAM ' + core.size(source.vram_dedicated_mib));
    }
    if (isNum(source.ram_bytes)) {
      usage.push('RAM ' + core.gib(source.ram_bytes) + ' GiB');
    }
    if (isNum(source.tokens_per_second)) {
      usage.push(core.rate(source.tokens_per_second) + ' tok/s');
    }
    if (usage.length > 0) {
      children.push(node('p', { className: 'source-usage', text: usage.join(' · ') }));
    }
    if (options.stop && options.stop.available && source.stoppable) {
      var stopButton = node('button', { className: 'button', attrs: { type: 'button', 'data-variant': 'danger-outline' },
        title: options.stop.busy ? 'Já há uma operação em andamento.' : 'Encerra ' + source.stop_target + ' e libera a memória do modelo. O Windows pede a sua confirmação.' },
      [core.svgIcon('i-stop'), 'Encerrar processo do modelo']);
      stopButton.disabled = !!options.stop.busy;
      stopButton.addEventListener('click', function () {
        requestAction('stop_source', '', source.id);
      });
      children.push(node('div', { className: 'source-actions' }, [stopButton]));
    }
    return node('div', { className: 'source', attrs: { 'data-active': generating ? 'true' : 'false' } }, children);
  }

  function sourceKey(source) {
    return [source.id, source.status, source.activity, source.activity_basis, isNum(source.tokens_per_second) ? Math.round(source.tokens_per_second) : null,
      isNum(source.vram_dedicated_mib) ? Math.round(source.vram_dedicated_mib / 64) : null, isNum(source.ram_bytes) ? Math.round(source.ram_bytes / 67108864) : null,
      source.stoppable, source.note, source.metering, source.metering_note,
      (source.models || []).map(function (model) { return [model.id, model.context_loaded, model.quantization]; }),
      (source.library || []).length];
  }

  function renderSourceList(container, sources, options, snap) {
    var stop = stopOptions(snap);
    core.keyedList(container, sources, function (source) { return source.id; }, function () {
      return node('div');
    }, function (element, source) {
      var key = JSON.stringify([sourceKey(source), stop]);
      if (element.getAttribute('data-source-key') !== key) {
        element.setAttribute('data-source-key', key);
        element.replaceChildren(sourceCard(source, { library: options.library, stop: stop }));
      }
    });
  }

  function renderSources(snap) {
    var sources = Array.isArray(snap.sources) ? snap.sources.filter(function (source) {
      return source.status !== 'ok' || (source.models || []).length > 0 || source.activity === 'generating';
    }) : [];
    show('sources-card', sources.length > 0);
    renderSourceList($('source-list'), sources, { library: false }, snap);
    setText('sources-hint', sources.length > 0 ? sources.length + ' ' + core.plural(sources.length, 'ferramenta', 'ferramentas') + ' além do edge' : '');
  }

  // ------------------------------------------------------------------ modelos

  function renderModels(snap) {
    var status = statusOf(snap);
    var notice = $('models-notice');
    if (!status) {
      setText(notice, edgeDown(snap) ? 'O edge está offline e ainda não enviou nenhum status.' : 'Aguardando o status do edge…');
      setTone(notice, 'warn');
      show(notice, true);
      return;
    }
    var stale = edgeDown(snap) || (isNum(snap.edge.status_age_ms) && snap.edge.status_age_ms > 10000);
    setText(notice, stale ? 'Mostrando o último status conhecido (' + core.duration(snap.edge.status_age_ms) + ' atrás).' : '');
    setTone(notice, 'warn');
    show(notice, stale);

    var selected = chosenModel(status);
    var publicID = domain.publicModel(status);
    var progress = snap.activity && snap.activity.progress;
    var anyReclaim = domain.modelStatuses(status).some(function (entry) { return entry.capacity && isNum(entry.capacity.reclaimable_physical_gib); });
    setText('models-hint', status.active_model ? 'RAM livre depois da troca, por modelo' : 'RAM física livre agora: ' + core.one(status.capacity ? status.capacity.physical_headroom_gib : null) + ' GiB');

    var rows = domain.models(status).map(function (model) { return model.id; });
    core.keyedList($('model-rows'), rows, function (id) { return id; }, function (id) {
      var button = node('button', { className: 'model-row', attrs: { type: 'button' } }, [
        node('span', { className: 'model-row-head' }, [
          node('span', { className: 'model-row-title' }, [
            node('span', { className: 'model-row-name' }, [node('span', { className: 'series-dot' }), node('span', { className: 'name-text' })]),
            node('span', { className: 'model-row-sub' })
          ]),
          node('span', { className: 'badge' })
        ]),
        node('span', { className: 'model-row-meter' }, [
          node('span', { className: 'model-row-meter-label' }, [node('span', { text: 'RAM física' }), node('span', { className: 'meter-text' })]),
          node('span', { className: 'meter' }, [node('span', { className: 'meter-seg' })])
        ]),
        node('span', { className: 'model-row-verdict' })
      ]);
      button.addEventListener('click', function () {
        chooseModel(id);
      });
      return button;
    }, function (element, id) {
      var verdict = domain.fit(status, id);
      var entry = domain.modelStatus(status, id) || {};
      var capacity = entry.capacity || {};
      var display = domain.displayName(status, id);
      var parts = display.split('|').map(function (part) { return part.trim(); });
      setAttr(element, 'aria-pressed', id === selected ? 'true' : 'false');
      setAttr(element.querySelector('.series-dot'), 'data-series', domain.seriesOf(status, id));
      setText(element.querySelector('.name-text'), parts[0] || id);
      setText(element.querySelector('.model-row-sub'), parts.slice(1).join(' · ') + (id === publicID ? ' · público' : ''));
      var tag = element.querySelector('.badge');
      var loadingThis = progress && progress.model === id;
      setText(tag, loadingThis ? 'Carregando' : verdict.tag);
      setTone(tag, loadingThis ? 'info' : verdict.tone === 'ok' ? 'accent' : verdict.tone);
      var required = capacity.required_physical_gib;
      var headroom = capacity.physical_headroom_gib;
      var meter = element.querySelector('.meter-seg');
      core.setWidth(meter, isNum(required) && isNum(headroom) && headroom > 0 ? required / headroom : 0);
      setAttr(meter, 'data-fill', verdict.active ? 'model' : verdict.fits ? 'model' : verdict.resource === 'ram' ? 'danger' : 'base');
      setText(element.querySelector('.meter-text'), verdict.active ? 'em uso' : isNum(required) && isNum(headroom) ? 'pede ' + core.one(required) + ' de ' + core.one(headroom) + ' livres' : DASH);
      var verdictLine = element.querySelector('.model-row-verdict');
      setText(verdictLine, loadingThis && isNum(progress.ratio) ? 'Carregando · ' + core.percent(progress.ratio) : verdict.text);
      setTone(verdictLine, loadingThis ? 'info' : verdict.tone === 'ok' ? 'accent' : verdict.tone);
    });
    if (anyReclaim) {
      setText('models-hint', 'folga calculada contando o que o modelo carregado devolve');
    }

    renderModelDetail(snap, status, selected);
    renderMachine(snap, status);
    var others = (Array.isArray(snap.sources) ? snap.sources : []).filter(function (source) {
      return source.status !== 'ok' || (source.models || []).length > 0 || (source.library || []).length > 0;
    });
    renderSourceList($('other-models'), others, { library: true }, snap);
    show('other-models-empty', others.length === 0);
    setText('other-tools-summary', 'Em outras ferramentas (' + others.length + ')');
  }

  var CAPABILITIES = [
    ['responses', 'Responses', 'API Responses (usada pelo Codex). Riscado: o edge recusa com 400 as requisições em /v1/responses.'],
    ['chat_completions', 'Chat', 'Chat Completions; /v1/messages também depende dela. Riscado: o edge recusa as duas rotas com 400.'],
    ['streaming', 'Streaming', 'Respostas em streaming. Riscado: o edge recusa "stream": true com 400.'],
    ['function_calling', 'Ferramentas', 'Chamada de ferramentas qualificada para este arquivo. Riscado: o edge recusa requisições com ferramentas; em /v1/messages, ferramentas opcionais são omitidas.'],
    ['structured_output', 'JSON estruturado', 'Saída JSON estruturada qualificada. Riscado: o edge recusa response_format diferente de "text".'],
    ['reasoning', 'Raciocínio', 'O modelo raciocina antes da resposta. Riscado: o edge recusa reasoning_effort diferente de "none".']
  ];

  function actionButton(label, variant, icon, disabled, title, onClick) {
    var button = node('button', { className: 'button', attrs: { type: 'button', 'data-variant': variant }, title: title || '' }, [icon ? core.svgIcon(icon) : null, label]);
    button.disabled = !!disabled;
    button.addEventListener('click', onClick);
    return button;
  }

  function renderModelDetail(snap, status, id) {
    var entry = domain.modelStatus(status, id) || {};
    var info = domain.modelInfo(status, id) || {};
    var profile = entry.profile || {};
    var capacity = entry.capacity || {};
    var runtime = entry.runtime || {};
    var verdict = domain.fit(status, id);
    var operation = currentOperation(snap);
    var progress = snap.activity && snap.activity.progress;
    var blocked = blocker(snap, operation);
    var active = status.active_model || '';
    var display = domain.displayName(status, id);
    var parts = display.split('|').map(function (part) { return part.trim(); });
    setText('detail-name', parts[0] || id);
    setText('detail-sub', parts.slice(1).join(' · ') + ' · ' + id);

    var badges = [];
    if (id === domain.publicModel(status)) {
      badges.push({ text: 'Público', tone: 'info' });
    }
    badges.push({ text: progress && progress.model === id ? 'Carregando' : verdict.tag, tone: progress && progress.model === id ? 'info' : verdict.tone === 'ok' ? 'accent' : verdict.tone });
    core.replaceIfChanged($('detail-badges'), JSON.stringify(badges), function () {
      return badges.map(function (badge) { return node('span', { className: 'badge', text: badge.text, tone: badge.tone }); });
    });

    // The action panel: one of loading, loaded, waiting, can load, cannot.
    var panel = { kind: '', tone: '', title: '', detail: '', extra: [], buttons: [] };
    var outlook = domain.vramOutlook(snap, id);
    if (progress && progress.model === id) {
      panel.kind = 'loading';
      panel.tone = 'info';
      panel.title = (progress.stage === 'unloading' ? 'Descarregando o modelo anterior' : 'Carregando') + (isNum(progress.ratio) ? ' · ' + core.percent(progress.ratio) : '');
      panel.detail = core.duration(progress.elapsed_ms) + ' decorridos' + (isNum(progress.typical_ms) ? ' · costuma levar ' + core.duration(progress.typical_ms) : '') +
        (progress.stage === 'loading' ? ' · ' + loadLegend(progress) : '');
    } else if (verdict.active) {
      var stat = snap.load_stats ? snap.load_stats[id] : null;
      var live = snap.activity && snap.activity.live;
      panel.kind = 'loaded';
      panel.tone = 'accent';
      panel.title = live ? 'Gerando · ' + core.rate(live.tokens_per_second) + ' tok/s' : 'Carregado · aguardando requisições';
      panel.detail = [stat ? 'carregou em ' + core.duration(stat.last_ms) : '', snap.hardware.model_process && isNum(snap.hardware.model_process.vram_dedicated_mib) ?
        core.gibFromMiB(snap.hardware.model_process.vram_dedicated_mib) + ' GiB na VRAM' : ''].filter(Boolean).join(' · ');
      panel.buttons.push({ label: 'Descarregar', variant: 'danger-outline', icon: 'i-stop', disabled: blocked !== '', title: blocked, action: function () { requestAction('unload', id); } });
    } else if (operationPending(operation) || progress) {
      panel.kind = 'wait';
      panel.tone = 'muted';
      panel.title = 'Há uma operação em andamento';
      panel.detail = 'Este modelo pode ser escolhido quando ela terminar.';
    } else if (verdict.fits) {
      panel.kind = 'can';
      panel.tone = 'info';
      panel.title = active ? 'Trocar para ' + domain.shortName(status, id) : 'Carregar ' + domain.shortName(status, id);
      panel.detail = (active ? 'Descarrega ' + domain.shortName(status, active) + ' primeiro. ' : '') + verdict.text + '.' +
        (isNum(entry.capacity && entry.capacity.required_vram_gib) ? ' Ocupa ' + core.one(capacity.required_vram_gib - (capacity.reserve_vram_gib || 0)) + ' GiB de VRAM.' : '');
      if (outlook && outlook.ratio >= 0.97) {
        panel.extra.push('Na VRAM: ' + core.gibFromMiB(outlook.others) + ' GiB já ocupados + ' + core.gibFromMiB(outlook.model) + ' do modelo = ' + core.gibFromMiB(outlook.total) +
          ' de ' + core.gibFromMiB(outlook.device) + ' GiB' + (outlook.over > 0 ? ' — paginaria ~' + core.gibFromMiB(outlook.over) + ' GiB.' : '.'));
      }
      panel.buttons.push({ label: active ? 'Trocar' : 'Carregar', variant: 'primary', icon: 'i-play', disabled: blocked !== '', title: blocked, action: function () { requestAction('switch', id); } });
    } else {
      panel.kind = 'cannot';
      panel.tone = 'danger';
      panel.title = verdict.text;
      panel.detail = verdict.detail ? 'O modelo ' + verdict.detail + '.' : '';
      if (outlook && outlook.over > 0) {
        panel.extra.push('Na VRAM também não cabe limpo: ' + core.gibFromMiB(outlook.others) + ' GiB já ocupados + ' + core.gibFromMiB(outlook.model) +
          ' do modelo = ' + core.gibFromMiB(outlook.total) + ' de ' + core.gibFromMiB(outlook.device) + ' GiB.');
      }
      panel.buttons.push({ label: active ? 'Trocar' : 'Carregar', variant: 'primary', icon: 'i-play', disabled: true, title: verdict.text });
    }
    var consumers = panel.kind === 'cannot' && verdict.resource === 'ram' && Array.isArray(snap.hardware.memory_consumers) ? snap.hardware.memory_consumers.slice(0, 5) : [];
    var key = JSON.stringify([id, panel.kind, panel.title, panel.detail, panel.extra, panel.buttons.map(function (b) { return [b.label, b.disabled]; }),
      consumers.map(function (c) { return [c.name, Math.round(c.working_set_bytes / 1e8)]; })]);
    var container = $('detail-action');
    core.replaceIfChanged(container, key, function () {
      var children = [node('p', { className: 'action-title', text: panel.title })];
      if (panel.detail) {
        children.push(node('p', { className: 'action-detail', text: panel.detail }));
      }
      if (consumers.length) {
        var max = consumers[0].working_set_bytes || 1;
        children.push(node('p', { className: 'action-detail', text: 'Quem ocupa a RAM agora:' }));
        children.push(node('div', { className: 'kv-list' }, consumers.map(function (consumer) {
          var bar = node('span');
          core.setWidth(bar, consumer.working_set_bytes / max);
          return node('div', { className: 'kv-row', tone: 'danger' }, [
            node('span', { className: 'kv-name', text: consumer.name + (consumer.count > 1 ? ' (' + consumer.count + ')' : '') }),
            node('span', { className: 'kv-bar' }, [bar]),
            node('span', { className: 'kv-value', text: core.gib(consumer.working_set_bytes) + ' GiB' })
          ]);
        })));
      }
      panel.extra.forEach(function (line) {
        children.push(node('p', { className: 'action-subtle', text: line }));
      });
      if (panel.buttons.length) {
        children.push(node('div', { className: 'action-buttons' }, panel.buttons.map(function (b) {
          return actionButton(b.label, b.variant, b.icon, b.disabled, b.title, b.action || function () {});
        })));
      }
      return [node('div', { className: 'action-panel', tone: panel.tone }, children)];
    });

    var caps = CAPABILITIES.map(function (pair) {
      var on = !!(info.capabilities && info.capabilities[pair[0]]);
      return { label: pair[1], on: on, title: pair[2] };
    });
    core.replaceIfChanged($('detail-caps'), JSON.stringify([id, caps.map(function (c) { return c.on; })]), function () {
      return caps.map(function (cap) {
        return node('span', { className: 'chip', text: cap.label, tone: cap.on ? 'info' : null, attrs: { 'data-on': cap.on ? 'true' : 'false' }, title: cap.title });
      });
    });

    var ceiling = isNum(profile.n_predict) ? profile.n_predict : profile.max_output_tokens;
    var facts = [
      [capacity.tier ? 'Limite de contexto' : 'Contexto', core.tokens(entry.context_tokens) + ' tokens'],
      ['Saída máx.', core.tokens(ceiling)],
      ['Cache K/V', profile.cache_type_k ? profile.cache_type_k + ' / ' + profile.cache_type_v : DASH]
    ];
    if (profile.weights) {
      facts.push(['Pesos', profile.weights]);
    }
    if (isNum(profile.max_output_tokens) && profile.max_output_tokens !== ceiling) {
      facts.push(['Reserva de saída padrão', core.tokens(profile.max_output_tokens) + ' tokens']);
    }
    if (capacity.tier) {
      var windowLabel = entry.active ? 'Janela carregada' : entry.available ? 'Janela de pré-carga' : 'Janela avaliada';
      facts.push([windowLabel, capacity.tier + (capacity.variant ? ' · ' + capacity.variant : '')]);
    }
    if (isNum(profile.ubatch_size)) {
      facts.push(['Microlote', core.int(profile.ubatch_size) + ' tokens']);
    }
    if (isNum(profile.threads)) {
      facts.push(['Threads da CPU', core.int(profile.threads)]);
    }
    if (isNum(profile.cache_ram_mib)) {
      facts.push(['Cache de prompts', core.int(profile.cache_ram_mib) + ' MiB']);
    }
    if (isNum(profile.draft_n_ubatch)) {
      facts.push(['Microlote do rascunho', core.int(profile.draft_n_ubatch) + ' tokens']);
    }
    if (isNum(profile.draft_n_max)) {
      facts.push(['MTP', 'até ' + core.int(profile.draft_n_max) + (profile.draft_n_max === 1 ? ' token' : ' tokens') + ' por passo']);
    }
    if (typeof profile.mmproj_offload === 'boolean') {
      facts.push(['Projetor de visão', profile.mmproj_offload ? 'GPU' : 'CPU']);
    }
    if (profile.moe_offload) {
      facts.push(['MoE na CPU', profile.moe_offload.cpu_all ? 'todos os especialistas' : isNum(profile.moe_offload.cpu_layers) ? profile.moe_offload.cpu_layers + ' camadas' : DASH]);
    }
    if (isNum(profile.reasoning_budget)) {
      facts.push(['Limite de raciocínio', profile.reasoning_budget < 0 ? 'sem limite' : core.tokens(profile.reasoning_budget) + ' tokens']);
    }
    if (isNum(profile.compact_threshold_tokens)) {
      facts.push(['Compactação', 'em ' + core.tokens(profile.compact_threshold_tokens)]);
    }
    facts.push(['Runtime', [runtime.id, [runtime.engine, runtime.variant].filter(Boolean).join(' '), runtime.backend].filter(Boolean).join(' · ') || DASH]);
    var requirements = [];
    if (isNum(capacity.required_physical_gib)) {
      requirements.push('RAM ' + core.one(capacity.required_physical_gib));
    }
    if (isNum(capacity.required_vram_gib)) {
      requirements.push('VRAM ' + core.one(capacity.required_vram_gib));
    }
    if (isNum(capacity.required_commit_gib)) {
      requirements.push('commit ' + core.one(capacity.required_commit_gib));
    }
    facts.push(['Requer (com reservas)', requirements.length ? requirements.join(' · ') + ' GiB' : DASH]);
    if (entry.artifact && isNum(entry.artifact.bytes)) {
      facts.push(['Arquivo', core.gib(entry.artifact.bytes) + ' GiB' + (entry.artifact.present === false ? ' · ausente' : entry.artifact.size_matches === false ? ' · tamanho diferente' : '')]);
    }
    var stats = snap.load_stats ? snap.load_stats[id] : null;
    if (stats) {
      facts.push(['Tempo de carga', core.duration(stats.median_ms) + ' (mediana de ' + stats.count + ')']);
    }
    core.replaceIfChanged($('detail-facts'), JSON.stringify(facts), function () {
      return facts.map(function (fact) {
        return node('div', {}, [node('dt', { text: fact[0] }), node('dd', { text: fact[1] })]);
      });
    });
  }

  function stackView(name, totalLabel, total, parts) {
    return { name: name, total: totalLabel, parts: parts.filter(function (part) { return part && part.value > 0; }).map(function (part) {
      return { label: part.label, ratio: total > 0 ? part.value / total : 0, tone: part.tone, series: part.series };
    }) };
  }

  function renderMachine(snap, status) {
    var hardware = snap.hardware || {};
    var stacks = [];
    var processes = Array.isArray(hardware.gpu_processes) ? hardware.gpu_processes : [];
    var model = hardware.model_process;
    var active = status ? status.active_model : '';
    var series = active ? domain.seriesOf(status, active) : 0;
    if (isNum(hardware.vram_dedicated_mib) && isNum(hardware.vram_total_mib)) {
      var parts = [];
      var accounted = 0;
      if (model && isNum(model.vram_dedicated_mib)) {
        parts.push({ label: (active ? domain.shortName(status, active) : 'modelo') + ' ' + core.gibFromMiB(model.vram_dedicated_mib), value: model.vram_dedicated_mib, series: series || 1 });
        accounted += model.vram_dedicated_mib;
      }
      processes.filter(function (p) { return p.name.toLowerCase() !== 'llama-server.exe'; }).slice(0, 3).forEach(function (p) {
        parts.push({ label: p.name.replace(/\.exe$/i, '') + ' ' + core.gibFromMiB(p.vram_dedicated_mib), value: p.vram_dedicated_mib,
          tone: isNum(p.video_util) && p.video_util >= 10 ? 'warn' : 'muted' });
        accounted += p.vram_dedicated_mib;
      });
      parts.push({ label: 'resto ' + core.gibFromMiB(Math.max(hardware.vram_dedicated_mib - accounted, 0)), value: Math.max(hardware.vram_dedicated_mib - accounted, 0), tone: 'muted' });
      stacks.push(stackView('VRAM', core.gibFromMiB(hardware.vram_dedicated_mib) + ' / ' + core.gibFromMiB(hardware.vram_total_mib) + ' GiB', hardware.vram_total_mib, parts));
    }
    if (isNum(hardware.ram_used_bytes) && isNum(hardware.ram_total_bytes)) {
      var ramParts = [];
      var ramAccounted = 0;
      if (model && isNum(model.working_set_bytes)) {
        ramParts.push({ label: (active ? domain.shortName(status, active) : 'modelo') + ' ' + core.gib(model.working_set_bytes), value: model.working_set_bytes, series: series || 1 });
        ramAccounted += model.working_set_bytes;
      }
      (Array.isArray(hardware.memory_consumers) ? hardware.memory_consumers : []).filter(function (c) { return c.name.toLowerCase() !== 'llama-server.exe'; }).slice(0, 3).forEach(function (consumer) {
        ramParts.push({ label: consumer.name.replace(/\.exe$/i, '') + ' ' + core.gib(consumer.working_set_bytes), value: consumer.working_set_bytes, tone: 'muted' });
        ramAccounted += consumer.working_set_bytes;
      });
      ramParts.push({ label: 'resto ' + core.gib(Math.max(hardware.ram_used_bytes - ramAccounted, 0)), value: Math.max(hardware.ram_used_bytes - ramAccounted, 0), tone: 'muted' });
      stacks.push(stackView('RAM física', core.gib(hardware.ram_used_bytes) + ' / ' + core.gib(hardware.ram_total_bytes) + ' GiB', hardware.ram_total_bytes, ramParts));
    }
    if (isNum(hardware.commit_used_bytes) && isNum(hardware.commit_limit_bytes)) {
      stacks.push(stackView('Commit', core.gib(hardware.commit_used_bytes) + ' / ' + core.gib(hardware.commit_limit_bytes) + ' GiB', hardware.commit_limit_bytes,
        [{ label: 'comprometido ' + core.gib(hardware.commit_used_bytes), value: hardware.commit_used_bytes, tone: 'muted' }]));
    }
    core.keyedList($('machine-stacks'), stacks, function (stack) { return stack.name; }, function () {
      return node('div', { className: 'stack' }, [
        node('div', { className: 'stack-head' }, [node('strong'), node('span')]),
        node('div', { className: 'stack-bar' }),
        node('div', { className: 'stack-legend' })
      ]);
    }, function (element, stack) {
      setText(element.querySelector('strong'), stack.name);
      setText(element.querySelector('.stack-head span'), stack.total);
      var bar = element.querySelector('.stack-bar');
      core.keyedList(bar, stack.parts, function (part, index) { return index; }, function () { return node('span', { className: 'stack-seg' }); }, function (seg, part) {
        core.setWidth(seg, part.ratio);
        setTone(seg, part.series ? null : part.tone);
        setAttr(seg, 'data-series', part.series || null);
        seg.title = part.label;
      });
      var legend = element.querySelector('.stack-legend');
      core.keyedList(legend, stack.parts, function (part, index) { return index; }, function () {
        return node('span', { className: 'stack-key' }, [node('span', { className: 'stack-swatch' }), node('span')]);
      }, function (key, part) {
        var swatch = key.firstChild;
        setTone(swatch, part.series ? null : part.tone);
        setAttr(swatch, 'data-series', part.series || null);
        setText(key.lastChild, part.label);
      });
    });

    var vramTotal = isNum(hardware.vram_total_mib) ? hardware.vram_total_mib : 16384;
    core.keyedList($('gpu-proc-list'), processes, function (p) { return p.pid; }, function () {
      return node('div', { className: 'kv-row' }, [node('span', { className: 'kv-name' }), node('span', { className: 'kv-bar' }, [node('span')]), node('span', { className: 'kv-value' })]);
    }, function (element, p) {
      var name = element.querySelector('.kv-name');
      var label = p.name + (p.tool ? ' · ' + domain.toolName(p.tool) : '') + (isNum(p.video_util) && p.video_util >= 1 ? ' · vídeo ' + core.int(p.video_util) + '%' : '') +
        (isNum(p.gpu_util) && p.gpu_util >= 1 ? ' · GPU ' + core.int(p.gpu_util) + '%' : '');
      setText(name, label);
      name.title = p.name + ' · PID ' + p.pid;
      setTone(element, p.name.toLowerCase() === 'llama-server.exe' ? 'accent' : isNum(p.video_util) && p.video_util >= 10 ? 'warn' : 'muted');
      core.setWidth(element.querySelector('.kv-bar > span'), p.vram_dedicated_mib / vramTotal);
      setText(element.querySelector('.kv-value'), core.size(p.vram_dedicated_mib));
    });
    show('gpu-proc-empty', processes.length === 0);
    setText('gpu-proc-hint', hardware.gpu_name || '');

    var consumers = Array.isArray(hardware.memory_consumers) ? hardware.memory_consumers : [];
    var max = consumers.length ? consumers[0].working_set_bytes || 1 : 1;
    core.keyedList($('ram-consumers'), consumers, function (c) { return c.name; }, function () {
      return node('div', { className: 'kv-row' }, [node('span', { className: 'kv-name' }), node('span', { className: 'kv-bar' }, [node('span')]), node('span', { className: 'kv-value' })]);
    }, function (element, consumer) {
      setText(element.querySelector('.kv-name'), consumer.name + (consumer.count > 1 ? ' (' + consumer.count + ')' : ''));
      element.querySelector('.kv-name').title = 'memória privada ' + core.gib(consumer.private_bytes) + ' GiB';
      setTone(element, consumer.name.toLowerCase() === 'llama-server.exe' ? 'accent' : 'muted');
      core.setWidth(element.querySelector('.kv-bar > span'), consumer.working_set_bytes / max);
      setText(element.querySelector('.kv-value'), core.gib(consumer.working_set_bytes) + ' GiB');
    });
    show('ram-consumers-empty', consumers.length === 0);
  }

  // ------------------------------------------------------------------ rodada

  function runMark(snap) {
    var stored;
    try {
      stored = JSON.parse(core.storageGet(RUN_KEY) || 'null');
    } catch (error) {
      stored = null;
    }
    var at = stored && core.parseTime(stored.at);
    if (at) {
      return { at: at, explicit: true, sessionWh: stored.monitor === snap.monitor.started_at && isNum(stored.session_wh) ? stored.session_wh : null };
    }
    // With no mark, the run is everything the monitor holds: the requests it
    // picked up from the edge's ring when it started can be older than the
    // monitor itself.
    var earliest = core.parseTime(snap.monitor.started_at) || new Date(serverNow());
    var held = (app.run.requests || []).concat(app.run.timeline || []);
    held.forEach(function (item) {
      var at = core.parseTime(item.started_at || item.at);
      if (at && at.getTime() < earliest.getTime()) {
        earliest = at;
      }
    });
    return { at: earliest, explicit: false, sessionWh: 0 };
  }

  function fetchRun() {
    if (app.run.inFlight) {
      return;
    }
    app.run.inFlight = true;
    var get = function (path) {
      return fetch(path, { cache: 'no-store', credentials: 'omit', headers: { Accept: 'application/json' } }).then(function (response) {
        if (!response.ok) {
          throw new Error('HTTP ' + response.status);
        }
        return response.json();
      });
    };
    Promise.all([get('/api/requests'), get('/api/history')]).then(function (results) {
      app.run.requests = Array.isArray(results[0].requests) ? results[0].requests : [];
      app.run.timeline = Array.isArray(results[0].timeline) ? results[0].timeline : [];
      app.run.history = results[1];
      app.run.fetchedAt = Date.now();
      if (app.snapshot && app.currentTab === 'rodada') {
        renderRun(app.snapshot);
      }
    }).catch(function () {
      // The snapshot keeps the page alive; the run view waits for the next try.
    }).then(function () {
      app.run.inFlight = false;
    });
  }

  function scheduleRun() {
    window.clearInterval(app.run.timer);
    app.run.timer = null;
    if (app.currentTab === 'rodada' && !document.hidden) {
      fetchRun();
      app.run.timer = window.setInterval(fetchRun, RUN_POLL_MS);
    }
  }

  function runRequests(mark) {
    var records = app.run.requests || (app.snapshot && Array.isArray(app.snapshot.requests) ? app.snapshot.requests : []);
    return records.filter(function (record) {
      var at = core.parseTime(record.started_at);
      return at && at.getTime() >= mark.at.getTime();
    });
  }

  function preflight(snap) {
    var status = statusOf(snap);
    var items = [];
    var hardware = snap.hardware || {};
    if (edgeDown(snap)) {
      items.push({ tone: 'danger', title: 'Edge sem resposta', detail: snap.monitor.control_url });
    } else {
      items.push({ tone: 'accent', title: 'Edge respondendo', detail: [status ? status.version : '', snap.edge.telemetry === 'ok' ? 'telemetria por requisição' : 'sem telemetria por requisição'].filter(Boolean).join(' · ') });
    }
    var control = snap.control || {};
    items.push(control.available ? { tone: 'accent', title: 'Controles prontos', detail: 'carregar e trocar pelo pipe administrativo' } :
      { tone: 'warn', title: 'Controles indisponíveis', detail: domain.CONTROL_REASONS[control.reason] || control.reason || '' });
    var hot = isNum(hardware.gpu_hotspot_c) ? hardware.gpu_hotspot_c : hardware.gpu_temp_c;
    if (isNum(hot)) {
      items.push(hot >= 90 ? { tone: 'warn', title: 'GPU quente', detail: core.int(hot) + ' °C' } : { tone: 'accent', title: 'Temperatura', detail: core.int(hardware.gpu_temp_c) + ' °C · ponto quente ' + core.int(hardware.gpu_hotspot_c) + ' °C' });
    }
    (Array.isArray(snap.advisories) ? snap.advisories : []).forEach(function (advisory) {
      var text = domain.advisoryText(advisory);
      items.push({ tone: advisory.severity === 'danger' ? 'danger' : 'warn', title: text.title, detail: text.detail });
    });
    if (status) {
      var fits = [];
      var short = [];
      domain.models(status).forEach(function (model) {
        var verdict = domain.fit(status, model.id);
        var name = domain.shortName(status, model.id);
        if (verdict.fits || verdict.active) {
          fits.push(name);
        } else {
          short.push(name + (isNum(verdict.short) ? ' (faltam ' + core.one(verdict.short) + ' GiB)' : ' (' + core.lowerFirst(verdict.text) + ')'));
        }
      });
      if (fits.length) {
        items.push({ tone: 'accent', title: 'Cabem agora', detail: fits.join(', ') });
      }
      if (short.length) {
        items.push({ tone: 'warn', title: 'Não cabem agora', detail: short.join(', ') });
      }
    }
    var holders = (Array.isArray(snap.sources) ? snap.sources : []).filter(function (source) { return (source.models || []).length > 0; });
    if (holders.length) {
      items.push({ tone: 'warn', title: 'Outra ferramenta com modelo carregado', detail: holders.map(function (s) { return s.label; }).join(' · ') });
    }
    return items;
  }

  function renderRun(snap) {
    var status = statusOf(snap);
    var mark = runMark(snap);
    var now = serverNow();
    setText('run-title', mark.explicit ? 'Rodada desde ' + core.shortClock(mark.at.toISOString()) : 'Tudo o que o monitor guarda');
    setText('run-since', 'desde ' + core.dateTime(mark.at.toISOString()) + ' · ' + core.duration(now - mark.at.getTime()) + (mark.explicit ? '' : ' · use "Marcar nova rodada" para começar do zero'));

    var checks = preflight(snap);
    var counts = { accent: 0, warn: 0, danger: 0 };
    checks.forEach(function (check) {
      counts[check.tone] = (counts[check.tone] || 0) + 1;
    });
    setText('preflight-score', counts.accent + ' ok · ' + counts.warn + ' atenção · ' + counts.danger + ' bloqueio');
    core.keyedList($('preflight-list'), checks, function (check) { return check.title; }, function () {
      return node('li', { className: 'check' }, [node('span', { className: 'check-mark' }), node('span', {}, [node('span', { className: 'check-title' }), ' ', node('span', { className: 'check-detail' })])]);
    }, function (element, check) {
      var mark = element.querySelector('.check-mark');
      setTone(mark, check.tone);
      var symbol = check.tone === 'accent' ? 'i-check' : check.tone === 'danger' ? 'i-x' : 'i-alert';
      if (mark.getAttribute('data-symbol') !== symbol) {
        mark.setAttribute('data-symbol', symbol);
        mark.replaceChildren(core.svgIcon(symbol));
      }
      setText(element.querySelector('.check-title'), check.title);
      setText(element.querySelector('.check-detail'), check.detail || '');
    });

    var records = runRequests(mark);
    var failed = 0;
    var prompt = 0;
    var cached = 0;
    var output = 0;
    var perModel = {};
    records.forEach(function (record) {
      if (isNum(record.status) && record.status >= 400) {
        failed++;
      }
      prompt += isNum(record.prompt_tokens) ? record.prompt_tokens : 0;
      cached += isNum(record.cached_tokens) ? record.cached_tokens : 0;
      output += isNum(record.output_tokens) ? record.output_tokens : 0;
      if (isNum(record.decode_tokens_per_second) && isNum(record.output_tokens) && record.output_tokens > 0) {
        var bucket = perModel[record.model] || (perModel[record.model] = { tokens: 0, seconds: 0 });
        bucket.tokens += record.output_tokens;
        bucket.seconds += record.output_tokens / record.decode_tokens_per_second;
      }
    });
    var energy = snap.energy || {};
    var spent = isNum(energy.session_wh) ? energy.session_wh - (isNum(mark.sessionWh) ? mark.sessionWh : 0) : null;
    var stats = [
      { k: 'Requisições', v: core.int(records.length), sub: failed ? failed + ' ' + core.plural(failed, 'falha', 'falhas') : 'nenhuma falha' },
      { k: 'Prompt', v: core.tokens(prompt), sub: 'tokens' },
      { k: 'Cache', v: prompt > 0 ? core.percent(cached / prompt) : DASH, sub: core.tokens(cached) + ' reaproveitados', tone: 'accent' },
      { k: 'Saída', v: core.tokens(output), sub: 'tokens' }
    ];
    Object.keys(perModel).sort(function (a, b) { return perModel[b].tokens - perModel[a].tokens; }).slice(0, 3).forEach(function (model) {
      stats.push({ k: domain.shortName(status, model), v: core.rate(perModel[model].tokens / perModel[model].seconds), sub: 'tok/s médio', series: domain.seriesOf(status, model) });
    });
    stats.push({ k: 'Energia', v: isNum(spent) && spent >= 0 ? core.energyText(spent) : DASH, sub: mark.explicit && !isNum(mark.sessionWh) ? 'o monitor reiniciou depois do marcador' : 'da placa no período' });
    core.keyedList($('run-totals'), stats, function (stat) { return stat.k; }, function () {
      return node('div', {}, [node('dt'), node('dd'), node('dd', { className: 'stat-sub' })]);
    }, function (element, stat) {
      setText(element.querySelector('dt'), stat.k);
      var value = element.querySelector('dd');
      setText(value, stat.v);
      setTone(value, stat.tone || null);
      setText(element.querySelector('.stat-sub'), stat.sub);
      setAttr(element, 'data-series', stat.series || null);
    });
    setText('run-totals-hint', app.run.fetchedAt ? 'atualizado ' + core.ago(new Date(app.run.fetchedAt).toISOString(), Date.now()) : 'carregando o histórico…');

    renderLanes(snap, mark, records);

    var filter = app.runFilter;
    var filtered = records.filter(function (record) {
      var external = record.via === 'server-log';
      var bad = isNum(record.status) && record.status >= 400;
      return filter === 'all' || (filter === 'edge' && !external) || (filter === 'external' && external) || (filter === 'failed' && bad);
    }).slice(0, 150);
    core.keyedList($('run-requests-body'), filtered, requestKey, createRequestRow, function (element, record) {
      updateRequestRow(element, requestView(status, record));
    });
    show('run-requests-empty', filtered.length === 0);
    Array.prototype.forEach.call(document.querySelectorAll('#run-filter .filter-chip'), function (chip) {
      setAttr(chip, 'aria-pressed', chip.getAttribute('data-filter') === filter ? 'true' : 'false');
    });

    var events = (app.run.timeline || snap.timeline || []).filter(function (event) {
      var at = core.parseTime(event.at);
      return at && at.getTime() >= mark.at.getTime() && event.code !== 'op_requested';
    }).slice(0, 120);
    renderEventList($('run-events'), events, status);
    show('run-events-empty', events.length === 0);
    setText('run-events-hint', events.length ? events.length + ' ' + core.plural(events.length, 'evento', 'eventos') : '');
  }

  // renderLanes draws the run on one time axis: which model was loaded, the
  // requests, the board's power and the VRAM, and the events.
  function renderLanes(snap, mark, records) {
    var status = statusOf(snap);
    var end = serverNow();
    var start = Math.max(mark.at.getTime(), end - 60 * 60 * 1000);
    if (end - start < 5 * 60 * 1000) {
      start = end - 5 * 60 * 1000;
    }
    var span = end - start;
    var position = function (time) { return (time - start) / span; };
    setText('lanes-hint', core.shortClock(new Date(start).toISOString()) + ' – agora' + (mark.at.getTime() < start ? ' · a última hora' : ''));

    // Model spans, rebuilt from the timeline.
    var events = (app.run.timeline || snap.timeline || []).slice().reverse();
    var open = {};
    var spans = [];
    var close = function (model, kind, until) {
      var from = open[model + '|' + kind];
      if (from === undefined) {
        return;
      }
      delete open[model + '|' + kind];
      spans.push({ model: model, kind: kind, from: from, to: until });
    };
    events.forEach(function (event) {
      var at = core.parseTime(event.at);
      if (!at || !event.model) {
        return;
      }
      var time = at.getTime();
      if (event.code === 'model_loading') {
        open[event.model + '|loading'] = time;
      } else if (event.code === 'model_loaded') {
        close(event.model, 'loading', time);
        if (open[event.model + '|loaded'] === undefined) {
          open[event.model + '|loaded'] = time;
        }
      } else if (event.code === 'model_unloaded') {
        if (open[event.model + '|loaded'] === undefined && open[event.model + '|loading'] === undefined) {
          spans.push({ model: event.model, kind: 'loaded', from: start, to: time });
        }
        close(event.model, 'loading', time);
        close(event.model, 'loaded', time);
      }
    });
    Object.keys(open).forEach(function (key) {
      var parts = key.split('|');
      spans.push({ model: parts[0], kind: parts[1], from: open[key], to: end });
    });
    if (status && status.active_model && !spans.some(function (s) { return s.model === status.active_model && s.to >= end - 1000; })) {
      spans.push({ model: status.active_model, kind: 'loaded', from: start, to: end });
    }
    var visible = spans.filter(function (s) { return s.to > start; }).map(function (s) {
      return { key: s.model + '|' + s.kind + '|' + s.from, model: s.model, kind: s.kind, from: Math.max(s.from, start), to: Math.min(s.to, end) };
    });
    core.keyedList($('lane-model'), visible, function (s) { return s.key; }, function () {
      return node('span', { className: 'lane-span' });
    }, function (element, s) {
      core.setLeft(element, position(s.from));
      core.setWidth(element, (s.to - s.from) / span);
      setAttr(element, 'data-series', domain.seriesOf(status, s.model) || null);
      setAttr(element, 'data-kind', s.kind);
      setText(element, s.kind === 'loading' ? '' : domain.shortName(status, s.model));
      element.title = (s.kind === 'loading' ? 'Carregando ' : '') + domain.displayName(status, s.model) + ' · ' + core.clock(new Date(s.from).toISOString()) + ' – ' + core.clock(new Date(s.to).toISOString());
    });

    var ticks = records.filter(function (record) {
      var at = core.parseTime(record.started_at);
      return at && at.getTime() + (record.duration_ms || 0) >= start;
    }).slice(0, 400);
    core.keyedList($('lane-requests'), ticks, requestKey, function () {
      return node('span', { className: 'lane-tick' });
    }, function (element, record) {
      var at = core.parseTime(record.started_at).getTime();
      core.setLeft(element, position(Math.max(at, start)));
      core.setWidth(element, Math.max(record.duration_ms || 0, 0) / span);
      var bad = isNum(record.status) && record.status >= 400;
      setTone(element, bad ? 'danger' : null);
      setAttr(element, 'data-series', bad ? null : domain.seriesOf(status, record.model) || null);
      element.title = core.clock(record.started_at) + ' · ' + domain.shortName(status, record.model) + ' · ' + core.duration(record.duration_ms);
    });

    var history = app.run.history;
    var power = history && history.series ? history.series.power_w : null;
    var vram = history && history.series ? history.series.vram_dedicated_mib : null;
    var lastAt = history && core.parseTime(history.last_at);
    var interval = history ? history.interval_ms : 10000;
    function chartPath(values, top, area) {
      if (!values || !lastAt) {
        return '';
      }
      var path = '';
      var started = false;
      var firstX = null;
      var lastX = null;
      for (var index = 0; index < values.length; index++) {
        var value = values[index];
        var time = lastAt.getTime() - (values.length - 1 - index) * interval;
        if (!isNum(value) || time < start) {
          continue;
        }
        var x = (position(time) * 1000).toFixed(1);
        var y = (54 - Math.min(value / top, 1) * 48).toFixed(1);
        if (!started) {
          path += (area ? 'M' + x + ' 56L' : 'M') + x + ' ' + y;
          firstX = x;
          started = true;
        } else {
          path += 'L' + x + ' ' + y;
        }
        lastX = x;
      }
      if (area && started) {
        path += 'L' + lastX + ' 56Z';
      }
      return firstX === null ? '' : path;
    }
    var powerTop = Math.max(50, core.seriesMax(power ? power.avg : []) * 1.1);
    setAttr($('lane-power-path'), 'd', chartPath(power ? power.avg : null, powerTop, true) || 'M0 56');
    var peak = core.seriesMax(power ? power.max : []);
    setText('lane-power-note', peak > 0 ? 'pico ' + core.int(peak) + ' W' : 'sem leitura de energia');
    var device = snap.hardware && isNum(snap.hardware.vram_total_mib) ? snap.hardware.vram_total_mib : 16384;
    setAttr($('lane-vram-path'), 'd', chartPath(vram ? vram.avg : null, device, false) || 'M0 56');
    setAttr($('lane-vram-limit'), 'd', 'M0 6H1000');
    setText('lane-vram-note', core.gibFromMiB(device) + ' GiB');

    var marks = (app.run.timeline || snap.timeline || []).filter(function (event) {
      var at = core.parseTime(event.at);
      return at && at.getTime() >= start && ['op_requested', 'monitor_started'].indexOf(event.code) < 0;
    }).slice(0, 200);
    core.keyedList($('lane-events'), marks, eventKey, function () {
      return node('span', { className: 'lane-mark' });
    }, function (element, event) {
      core.setLeft(element, position(core.parseTime(event.at).getTime()));
      setTone(element, domain.eventTone(event));
      var text = domain.eventText(event, status);
      element.title = core.clock(event.at) + ' · ' + text.text + (text.detail ? ' · ' + text.detail : '');
    });

    var stepMinutes = span > 45 * 60000 ? 15 : span > 20 * 60000 ? 10 : 5;
    var axis = [];
    var first = Math.ceil(start / (stepMinutes * 60000)) * stepMinutes * 60000;
    for (var tick = first; tick <= end; tick += stepMinutes * 60000) {
      axis.push(tick);
    }
    core.keyedList($('lane-axis'), axis, function (tick) { return tick; }, function () {
      return node('span');
    }, function (element, tick) {
      core.setLeft(element, position(tick));
      setText(element, core.shortClock(new Date(tick).toISOString()));
    });

    var models = {};
    visible.forEach(function (s) {
      models[s.model] = true;
    });
    var legend = Object.keys(models).map(function (model) {
      return { key: model, label: domain.shortName(status, model), series: domain.seriesOf(status, model) };
    }).concat([{ key: 'loading', label: 'carregando', kind: 'loading' }, { key: 'failed', label: 'falha', tone: 'danger' }]);
    core.keyedList($('lanes-legend'), legend, function (item) { return item.key; }, function () {
      return node('span', { className: 'legend-key' }, [node('span', { className: 'stack-swatch' }), node('span')]);
    }, function (element, item) {
      var swatch = element.firstChild;
      setAttr(swatch, 'data-series', item.series || null);
      setTone(swatch, item.tone || (item.series ? null : 'muted'));
      setText(element.lastChild, item.label);
    });
  }

  function exportRun(format) {
    var snap = app.snapshot;
    if (!snap) {
      return;
    }
    var mark = runMark(snap);
    var records = runRequests(mark);
    var stamp = new Date(serverNow());
    var name = 'ia-local-rodada-' + stamp.getFullYear() + String(stamp.getMonth() + 1).padStart(2, '0') + String(stamp.getDate()).padStart(2, '0') + '-' +
      String(stamp.getHours()).padStart(2, '0') + String(stamp.getMinutes()).padStart(2, '0');
    var body;
    var type;
    if (format === 'csv') {
      var columns = ['started_at', 'source_label', 'model', 'route', 'status', 'finish', 'prompt_tokens', 'cached_tokens', 'output_tokens',
        'prompt_tokens_per_second', 'decode_tokens_per_second', 'ttft_ms', 'duration_ms', 'context_tokens', 'output_estimated',
        'tier', 'variant', 'first_text_ms', 'draft_n', 'draft_n_accepted', 'runtime_id'];
      var escape = function (value) {
        if (value === null || value === undefined) {
          return '';
        }
        var text = String(value);
        // A cell that a spreadsheet would read as a formula is quoted as text.
        if (/^[=+\-@]/.test(text)) {
          text = "'" + text;
        }
        return /[",\n]/.test(text) ? '"' + text.replace(/"/g, '""') + '"' : text;
      };
      body = [columns.join(',')].concat(records.slice().reverse().map(function (record) {
        return columns.map(function (column) { return escape(record[column]); }).join(',');
      })).join('\n') + '\n';
      type = 'text/csv;charset=utf-8';
      name += '.csv';
    } else {
      var events = (app.run.timeline || snap.timeline || []).filter(function (event) {
        var at = core.parseTime(event.at);
        return at && at.getTime() >= mark.at.getTime();
      });
      body = JSON.stringify({ exported_at: stamp.toISOString(), since: mark.at.toISOString(), monitor: snap.monitor.version,
        requests: records, timeline: events, load_stats: snap.load_stats || {}, history: app.run.history || null }, null, 2);
      type = 'application/json';
      name += '.json';
    }
    var url = URL.createObjectURL(new Blob([body], { type: type }));
    var link = node('a', { attrs: { href: url, download: name } });
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
    window.setTimeout(function () { URL.revokeObjectURL(url); }, 2000);
    setText('run-status', 'Exportado: ' + name + ' (' + records.length + ' ' + core.plural(records.length, 'requisição', 'requisições') + ').');
    setTone('run-status', 'accent');
    show('run-status', true);
  }

  $('run-mark').addEventListener('click', function () {
    var snap = app.snapshot;
    if (!snap) {
      return;
    }
    var energy = snap.energy || {};
    core.storageSet(RUN_KEY, JSON.stringify({ at: new Date(serverNow()).toISOString(), monitor: snap.monitor.started_at, session_wh: isNum(energy.session_wh) ? energy.session_wh : 0 }));
    setText('run-status', 'Nova rodada marcada às ' + core.clock(new Date(serverNow()).toISOString()) + '.');
    setTone('run-status', 'info');
    show('run-status', true);
    renderRun(snap);
  });
  $('run-export-csv').addEventListener('click', function () { exportRun('csv'); });
  $('run-export-json').addEventListener('click', function () { exportRun('json'); });
  Array.prototype.forEach.call(document.querySelectorAll('#run-filter .filter-chip'), function (chip) {
    chip.addEventListener('click', function () {
      app.runFilter = chip.getAttribute('data-filter');
      if (app.snapshot) {
        renderRun(app.snapshot);
      }
    });
  });

  // ------------------------------------------------------------------ conexão

  function fact(term, value) {
    return node('div', {}, [node('dt', { text: term }), node('dd', { text: value })]);
  }

  function renderConnection(snap) {
    var monitor = snap.monitor || {};
    var status = statusOf(snap);
    var dataURL = monitor.data_url || '';
    setText('endpoint-openai', dataURL ? dataURL + '/v1' : DASH);
    setText('endpoint-anthropic', dataURL || DASH);
    setText('endpoint-control', monitor.control_url || DASH);
    setText('monitor-listen', window.location.host);
    setText('public-model', status ? domain.displayName(status, domain.publicModel(status)) : DASH);
    var key = JSON.stringify([status ? [status.version, status.deployment, status.runtimes, status.gate, status.upstream] : null,
      monitor.version, monitor.environment, status ? Math.floor(status.uptime_seconds / 60) : null]);
    var deployment = status && status.deployment ? status.deployment : null;
    var gate = status ? status.gate : null;
    core.replaceIfChanged($('deployment-facts'), key, function () {
      var facts = [
        fact('Ambiente', deployment ? deployment.environment : monitor.environment || DASH),
        fact('Release', deployment ? deployment.release : 'fora do processo de release'),
        fact('Versão do edge', status ? status.version || DASH : DASH)
      ];
      if (deployment) {
        facts.push(fact('Commit', core.shortCommit(deployment.commit) + (deployment.source_dirty ? ' · árvore com alterações' : '')));
        facts.push(fact('Instalado em', core.dateTime(deployment.created_utc)));
      }
      facts.push(fact('Edge no ar há', status ? core.uptime(status.uptime_seconds) : DASH));
      facts.push(fact('Roteador', status ? (status.upstream && status.upstream.reachable ? 'acessível' : 'inacessível') : DASH));
      if (gate) {
        facts.push(fact('Admissão', gate.max_active + ' em execução · ' + gate.max_queue + ' na fila · espera ' + gate.wait_timeout_seconds + ' s'));
        facts.push(fact('Recusas', core.int(gate.rejected_total) + ' fila cheia · ' + core.int(gate.timed_out_total) + ' por tempo'));
      }
      facts.push(fact('Monitor', (monitor.version || DASH) + ' · desde ' + core.clock(monitor.started_at)));
      return facts;
    });
    var runtimes = status && Array.isArray(status.runtimes) ? status.runtimes : [];
    core.replaceIfChanged($('runtime-list'), JSON.stringify(runtimes), function () {
      var items = runtimes.map(function (runtime) {
        var detail = [[runtime.engine, runtime.variant].filter(Boolean).join(' '), runtime.backend, core.shortCommit(runtime.commit)]
          .filter(function (part) { return part && part !== DASH; }).join(' · ');
        return node('li', {}, [node('strong', { text: runtime.id }), node('span', { text: detail || DASH }),
          node('span', { text: runtime.checkpoint_capable ? 'restaura checkpoints de contexto' : 'sem restauração de checkpoints' })]);
      });
      return items.length ? items : [node('li', {}, [node('span', { text: status ? 'O edge não informou runtimes.' : 'Aguardando o status do edge…' })])];
    });
  }

  // ------------------------------------------------------------------ frame

  function renderAll() {
    var snap = app.snapshot;
    renderPill(snap);
    if (!snap) {
      return;
    }
    var inference = snap.edge.inference;
    var stale = false;
    if (inference) {
      app.lastInference = inference;
    } else if (edgeDown(snap) && app.lastInference) {
      inference = app.lastInference;
      stale = true;
    }
    var env = $('env-chip');
    setText(env, snap.monitor.environment || '');
    show(env, !!snap.monitor.environment);
    if (app.currentTab === 'monitor') {
      renderAdvisories(snap);
      renderHero(snap);
      renderControls(snap);
      renderFits(snap);
      renderSensors(snap);
      renderSources(snap);
      renderRequests(snap, inference, stale);
      renderTimeline(snap);
    } else {
      renderControlStatus(snap, currentOperation(snap));
    }
    if (app.currentTab === 'modelos') {
      renderModels(snap);
    }
    if (app.currentTab === 'rodada') {
      renderRun(snap);
    }
    if (app.currentTab === 'conexao') {
      renderConnection(snap);
    }
    setText('footer-version', 'Local AI · monitor ' + (snap.monitor.version || '') + ' · amostra a cada ' + core.int((snap.monitor.interval_ms || POLL_MS) / 1000) + ' s');
    setText('footer-updated', 'atualizado às ' + core.clock(snap.generated_at));
  }

  function accept(snap) {
    var instance = snap.monitor.started_at || '';
    if (instance && app.monitorStartedAt && instance !== app.monitorStartedAt) {
      // Operation IDs belong to one monitor process; a restarted monitor
      // counts op-N from one again.
      app.localOperation = null;
      app.localError = null;
      app.actionRefreshAfter = 0;
      app.lastInference = null;
    }
    if (instance) {
      app.monitorStartedAt = instance;
    }
    var generated = core.parseTime(snap.generated_at);
    if (generated) {
      app.clockOffset = Date.now() - generated.getTime();
      if (app.actionRefreshAfter > 0 && generated.getTime() > app.actionRefreshAfter) {
        app.actionRefreshAfter = 0;
      }
    }
    document.body.setAttribute('data-monitor', 'up');
    app.snapshot = snap;
    renderAll();
  }

  function renderMonitorDown() {
    renderPill(app.snapshot);
    document.body.setAttribute('data-monitor', 'down');
    document.title = 'Monitor sem resposta · Local AI';
    var since = app.lastOk ? ' (última resposta ' + core.ago(new Date(app.lastOk).toISOString(), Date.now()) + ')' : '';
    setText('footer-updated', 'monitor sem resposta' + since);
    if (!app.snapshot) {
      setText('hero-eyebrow', 'Monitor');
      setTone('hero-eyebrow', 'danger');
      setText('hero-title', 'Monitor sem resposta');
      setText('hero-sub', 'O processo cia-monitor não respondeu. Verifique se ele ainda está rodando.');
    }
  }

  // ------------------------------------------------------------------ polling

  function schedule(delay) {
    window.clearTimeout(app.timer);
    if (!document.hidden) {
      app.timer = window.setTimeout(poll, delay);
    }
  }

  function poll() {
    if (app.inFlight) {
      return;
    }
    app.inFlight = true;
    var controller = typeof AbortController === 'function' ? new AbortController() : null;
    var timeout = controller ? window.setTimeout(function () { controller.abort(); }, FETCH_TIMEOUT_MS) : null;
    var startedAt = Date.now();
    fetch('/api/snapshot', { cache: 'no-store', credentials: 'omit', headers: { Accept: 'application/json' }, signal: controller ? controller.signal : undefined })
      .then(function (response) {
        if (response.status === 503) {
          return null;
        }
        if (!response.ok) {
          throw new Error('HTTP ' + response.status);
        }
        return response.json();
      }).then(function (snap) {
        app.monitorDown = false;
        app.failures = 0;
        if (snap) {
          app.lastOk = Date.now();
          accept(snap);
        }
      }).catch(function () {
        app.monitorDown = true;
        app.failures += 1;
        renderMonitorDown();
      }).then(function () {
        if (timeout) {
          window.clearTimeout(timeout);
        }
        app.inFlight = false;
        if (app.monitorDown) {
          schedule(Math.min(MAX_BACKOFF_MS, POLL_MS * Math.pow(2, Math.min(app.failures - 1, 3))));
          return;
        }
        schedule(Math.max(200, POLL_MS - (Date.now() - startedAt)));
      });
  }

  document.addEventListener('visibilitychange', function () {
    if (document.hidden) {
      window.clearTimeout(app.timer);
    } else {
      poll();
    }
    scheduleRun();
  });

  // ------------------------------------------------------------------ tabs

  function selectTab(name, focus) {
    if (TABS.indexOf(name) < 0) {
      name = 'monitor';
    }
    app.currentTab = name;
    TABS.forEach(function (tab) {
      var button = $('tab-' + tab);
      var selected = tab === name;
      button.setAttribute('aria-selected', selected ? 'true' : 'false');
      button.tabIndex = selected ? 0 : -1;
      show('panel-' + tab, selected);
      if (selected && focus) {
        button.focus();
      }
    });
    core.storageSet(TAB_KEY, name);
    if (window.location.hash !== '#' + name) {
      window.history.replaceState(null, '', '#' + name);
    }
    scheduleRun();
    renderAll();
  }

  Array.prototype.forEach.call(document.querySelectorAll('.tab'), function (button) {
    button.addEventListener('click', function () {
      selectTab(button.getAttribute('data-tab'), false);
    });
    button.addEventListener('keydown', function (event) {
      var index = TABS.indexOf(app.currentTab);
      var next = null;
      if (event.key === 'ArrowRight') {
        next = TABS[(index + 1) % TABS.length];
      } else if (event.key === 'ArrowLeft') {
        next = TABS[(index - 1 + TABS.length) % TABS.length];
      } else if (event.key === 'Home') {
        next = TABS[0];
      } else if (event.key === 'End') {
        next = TABS[TABS.length - 1];
      }
      if (next) {
        event.preventDefault();
        selectTab(next, true);
      }
    });
  });

  window.addEventListener('hashchange', function () {
    selectTab(window.location.hash.slice(1), false);
  });

  $('timeline-more').addEventListener('click', function () {
    selectTab('rodada', false);
  });

  // ------------------------------------------------------------------ controls

  $('model-select').addEventListener('change', function (event) {
    chooseModel(event.target.value);
  });

  $('load-button').addEventListener('click', function () {
    var status = statusOf(app.snapshot);
    if (status) {
      requestAction('switch', chosenModel(status));
    }
  });

  $('unload-button').addEventListener('click', function () {
    var status = statusOf(app.snapshot);
    if (status && status.active_model) {
      requestAction('unload', status.active_model);
    }
  });

  // ------------------------------------------------------------------ theme

  function effectiveTheme() {
    var chosen = document.documentElement.getAttribute('data-theme');
    if (chosen === 'light' || chosen === 'dark') {
      return chosen;
    }
    return window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }

  $('theme-toggle').addEventListener('click', function () {
    var next = effectiveTheme() === 'dark' ? 'light' : 'dark';
    document.documentElement.setAttribute('data-theme', next);
    core.storageSet(THEME_KEY, next);
  });

  // ------------------------------------------------------------------ copy

  Array.prototype.forEach.call(document.querySelectorAll('.copy'), function (button) {
    button.addEventListener('click', function () {
      var source = $(button.getAttribute('data-copy'));
      var text = source ? source.textContent : '';
      if (!text || text === DASH || !navigator.clipboard || !navigator.clipboard.writeText) {
        return;
      }
      navigator.clipboard.writeText(text).then(function () {
        button.setAttribute('data-copied', 'true');
        window.setTimeout(function () { button.removeAttribute('data-copied'); }, 1500);
      }, function () {});
    });
  });

  // ------------------------------------------------------------------ start

  selectTab(window.location.hash.slice(1) || core.storageGet(TAB_KEY) || 'monitor', false);
  poll();
})();
