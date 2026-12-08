// IA Local monitor · domain. What the edge's status and the monitor's events
// mean: which model the page is talking about (the lens), whether a model fits
// and by how much it does not, and the sentence each event or advisory code
// stands for. No DOM here.
(function () {
  'use strict';

  var core = window.CIA.core;
  var isNum = core.isNum;
  var DASH = core.DASH;
  var one = core.one;

  // ------------------------------------------------------------------ lookup

  function modelStatuses(status) {
    return status && Array.isArray(status.model_statuses) ? status.model_statuses : [];
  }

  function models(status) {
    return status && Array.isArray(status.models) ? status.models : [];
  }

  function modelStatus(status, id) {
    var list = modelStatuses(status);
    for (var index = 0; index < list.length; index++) {
      if (list[index].id === id) {
        return list[index];
      }
    }
    return null;
  }

  function modelInfo(status, id) {
    var list = models(status);
    for (var index = 0; index < list.length; index++) {
      if (list[index].id === id) {
        return list[index];
      }
    }
    return null;
  }

  function displayName(status, id) {
    if (!id) {
      return DASH;
    }
    var info = modelInfo(status, id);
    return info && info.display_name ? info.display_name : id;
  }

  // prettyName is the display name as a title: "Qwen 3.8 27B · UD-Q3_K_XL ·
  // 128k" rather than the manifest's pipes.
  function prettyName(status, id) {
    var full = displayName(status, id);
    if (full === DASH || full === id) {
      return full;
    }
    return full.split('|').map(function (part) { return part.trim().replace(/\s*context$/i, ''); }).filter(Boolean).join(' · ');
  }

  // shortName is the display name's first part, "Qwen 3.8 27B" out of
  // "Qwen 3.8 27B | UD-Q3_K_XL | 128k context", with the window added back so
  // two profiles of one model stay apart.
  function shortName(status, id) {
    var full = displayName(status, id);
    if (full === DASH || full === id) {
      return full;
    }
    var parts = full.split('|').map(function (part) { return part.trim(); }).filter(Boolean);
    var context = parts.filter(function (part) { return /context$/i.test(part); })[0];
    return parts[0] + (context ? ' · ' + context.replace(/\s*context$/i, '') : '');
  }

  // seriesOf gives each roster model a fixed color slot, the same on every tab.
  function seriesOf(status, id) {
    var list = models(status);
    for (var index = 0; index < list.length; index++) {
      if (list[index].id === id) {
        return (index % 5) + 1;
      }
    }
    return 0;
  }

  function publicModel(status) {
    return status && status.capacity ? status.capacity.model : '';
  }

  function outputCeiling(status, id) {
    var entry = modelStatus(status, id);
    if (!entry || !entry.profile) {
      return null;
    }
    if (isNum(entry.profile.n_predict)) {
      return entry.profile.n_predict;
    }
    return isNum(entry.profile.max_output_tokens) ? entry.profile.max_output_tokens : null;
  }

  function startingModel(status) {
    var list = modelStatuses(status);
    for (var index = 0; index < list.length; index++) {
      if (list[index].process_state === 'starting') {
        return list[index].id;
      }
    }
    return '';
  }

  // ------------------------------------------------------------------ lens

  // lens names the model the page is describing. A model on its way in comes
  // first, then the loaded one, then the one the operator picked, and only
  // with nothing else to say the public model. Every capacity figure on the
  // page belongs to the lens, and says so.
  function lens(snap, selected, operation) {
    var status = snap && snap.edge ? snap.edge.status : null;
    if (!status) {
      return { id: '', why: 'none' };
    }
    var progress = snap.activity && snap.activity.progress;
    if (progress && progress.model && modelStatus(status, progress.model)) {
      return { id: progress.model, why: 'loading' };
    }
    if (operation && (operation.state === 'awaiting_confirmation' || operation.state === 'running') &&
        operation.model && modelStatus(status, operation.model)) {
      return { id: operation.model, why: 'operation' };
    }
    if (status.active_model) {
      return { id: status.active_model, why: 'loaded' };
    }
    if (selected && modelStatus(status, selected)) {
      return { id: selected, why: 'selected' };
    }
    return { id: publicModel(status), why: 'public' };
  }

  // ------------------------------------------------------------------ fit

  var REASONS = {
    model_already_running: 'em execução',
    commit_headroom_available: 'cabe',
    canary_resource_measurement_pending: 'candidato canary ainda sem medição',
    insufficient_commit_headroom: 'sem folga de commit',
    insufficient_physical_memory: 'sem RAM física suficiente',
    insufficient_vram_budget: 'excede o orçamento de VRAM declarado',
    resource_profile_incomplete: 'perfil de recursos incompleto',
    resource_measurement_required: 'sem medição de recursos',
    artifact_missing: 'o arquivo dos pesos não está no disco',
    artifact_size_mismatch: 'o arquivo dos pesos tem tamanho diferente do implantado'
  };

  function reasonText(reason) {
    return REASONS[reason] || reason || DASH;
  }

  // fit says whether a model can be loaded now and, when it cannot, by how
  // much and why - in numbers, never "sem capacidade" alone.
  function fit(status, id) {
    var entry = modelStatus(status, id);
    if (!entry) {
      return { known: false, fits: false, tone: 'muted', tag: DASH, text: DASH, detail: '' };
    }
    var capacity = entry.capacity || {};
    var reclaim = isNum(capacity.reclaimable_physical_gib) || isNum(capacity.reclaimable_commit_gib);
    var result = {
      known: true, id: id, fits: !!entry.available, active: !!entry.active,
      starting: entry.process_state === 'starting', reason: entry.reason, tone: 'ok', tag: 'Cabe',
      text: '', detail: '', short: null, resource: null, margin: null, reclaim: reclaim
    };
    if (result.starting) {
      result.tone = 'info';
      result.tag = 'Carregando';
      result.text = 'Carregando';
      return result;
    }
    if (result.active) {
      result.tag = 'Carregado';
      result.text = 'Carregado';
      return result;
    }
    var ramMargin = isNum(capacity.physical_headroom_gib) && isNum(capacity.required_physical_gib) ?
      capacity.physical_headroom_gib - capacity.required_physical_gib : null;
    var commitMargin = isNum(capacity.commit_headroom_gib) && isNum(capacity.required_commit_gib) ?
      capacity.commit_headroom_gib - capacity.required_commit_gib : null;
    // An admissible model fits whatever the reason code says; only the
    // refusals below explain themselves.
    var reason = entry.available && ['commit_headroom_available', 'canary_resource_measurement_pending'].indexOf(entry.reason) < 0 ?
      'commit_headroom_available' : entry.reason;
    switch (reason) {
      case 'commit_headroom_available':
      case 'canary_resource_measurement_pending':
        if (ramMargin !== null && (commitMargin === null || ramMargin <= commitMargin)) {
          result.margin = ramMargin;
          result.resource = 'ram';
          result.text = (reclaim ? 'Cabe na troca' : 'Cabe agora') + ' · margem ' + one(ramMargin) + ' GiB de RAM';
        } else if (commitMargin !== null) {
          result.margin = commitMargin;
          result.resource = 'commit';
          result.text = (reclaim ? 'Cabe na troca' : 'Cabe agora') + ' · margem ' + one(commitMargin) + ' GiB de commit';
        } else {
          result.text = entry.reason === 'canary_resource_measurement_pending' ? 'Admitido sem medição (canary)' : 'Cabe';
        }
        if (entry.reason === 'canary_resource_measurement_pending') {
          result.tone = 'warn';
        }
        return result;
      case 'insufficient_physical_memory':
        result.short = isNum(ramMargin) ? -ramMargin : null;
        result.resource = 'ram';
        result.text = 'Faltam ' + one(result.short) + ' GiB de RAM física';
        result.detail = 'pede ' + one(capacity.required_physical_gib) + ' GiB · há ' + one(capacity.physical_headroom_gib) + ' livres' +
          (reclaim ? ', já contando o que o modelo carregado devolve' : '');
        break;
      case 'insufficient_commit_headroom':
        result.short = isNum(commitMargin) ? -commitMargin : null;
        result.resource = 'commit';
        result.text = 'Faltam ' + one(result.short) + ' GiB de commit';
        result.detail = 'pede ' + one(capacity.required_commit_gib) + ' GiB · folga ' + one(capacity.commit_headroom_gib) + ' GiB';
        break;
      case 'insufficient_vram_budget':
        result.resource = 'vram';
        result.text = 'Não cabe na VRAM declarada';
        result.detail = 'pede ' + one(capacity.required_vram_gib) + ' de ' + one(capacity.device_vram_gib) + ' GiB — é o perfil, não o momento';
        break;
      case 'resource_profile_incomplete':
        result.text = 'Perfil de recursos incompleto';
        result.detail = Array.isArray(capacity.missing_profile_fields) && capacity.missing_profile_fields.length ?
          'falta medir ' + capacity.missing_profile_fields.join(', ') : 'falta uma medição no manifesto';
        break;
      case 'resource_measurement_required':
        result.text = 'Sem medição de recursos';
        result.detail = 'o manifesto não tem o pico de commit deste modelo';
        break;
      case 'artifact_missing':
        result.text = 'Arquivo dos pesos ausente';
        result.detail = 'o arquivo não está mais no disco';
        break;
      case 'artifact_size_mismatch':
        result.text = 'Arquivo com tamanho diferente';
        result.detail = 'o arquivo não tem o tamanho registrado na implantação';
        break;
      default:
        result.text = reasonText(entry.reason);
    }
    result.tone = 'danger';
    result.tag = entry.reason && entry.reason.indexOf('artifact') === 0 ? 'Indisponível' : 'Não cabe';
    return result;
  }

  // vramOutlook projects the card with this model on it, from what the rest of
  // the machine holds right now. The edge checks a static budget; this is the
  // live answer, and it is what decides whether the driver will page.
  function vramOutlook(snap, id) {
    var status = snap.edge.status;
    var hardware = snap.hardware || {};
    var entry = modelStatus(status, id);
    if (!entry || !entry.capacity || !isNum(entry.capacity.required_vram_gib) || !isNum(hardware.vram_dedicated_mib)) {
      return null;
    }
    var device = isNum(hardware.vram_total_mib) ? hardware.vram_total_mib :
      isNum(entry.capacity.device_vram_gib) ? entry.capacity.device_vram_gib * 1024 : null;
    if (!device) {
      return null;
    }
    var reserve = isNum(entry.capacity.reserve_vram_gib) ? entry.capacity.reserve_vram_gib : 0;
    var modelMiB = (entry.capacity.required_vram_gib - reserve) * 1024;
    var others = hardware.vram_dedicated_mib;
    var process = hardware.model_process;
    if (process && isNum(process.vram_dedicated_mib)) {
      others -= process.vram_dedicated_mib;
    }
    var total = others + modelMiB;
    return { others: others, model: modelMiB, total: total, device: device, over: total - device, ratio: total / device };
  }

  // ------------------------------------------------------------------ events

  function modelLabel(status, id) {
    return id ? shortName(status, id) : 'o modelo';
  }

  var OPERATION_VERBS = { 'switch': 'Troca para', unload: 'Descarregar', stop_source: 'Encerrar' };

  var ADVISORY_LABELS = {
    gpu_video_engine: 'gravação de vídeo na GPU',
    desktop_vram_over_reserve: 'VRAM dos outros programas acima da reserva',
    vram_paging: 'VRAM paginando',
    gpu_hot: 'GPU quente',
    edge_status_stale: 'status do edge atrasado'
  };

  // eventText turns a timeline event into a sentence and a detail line.
  function eventText(event, status) {
    var name = modelLabel(status, event.model);
    var value = event.value;
    var by = event.detail === 'operation' ? 'pedido pelo painel' : event.detail === 'request' ? 'pela primeira requisição' : '';
    switch (event.code) {
      case 'monitor_started':
        return { text: 'Monitor iniciado', detail: event.detail || '' };
      case 'edge_up':
        return { text: 'Edge respondendo', detail: event.detail || '' };
      case 'edge_down':
        return { text: 'Edge sem resposta', detail: 'o monitor continua tentando a cada segundo' };
      case 'model_loading':
        return { text: 'Carregando ' + name, detail: by };
      case 'model_loaded':
        return { text: name + ' pronto', detail: [isNum(value) ? 'carregou em ' + core.duration(value) : '', by].filter(Boolean).join(' · ') };
      case 'model_unloaded':
        return { text: name + ' descarregado', detail: '' };
      case 'op_requested':
        return { text: (OPERATION_VERBS[event.detail] || 'Operação') + ' ' + (event.detail === 'stop_source' ? event.source || '' : name), detail: 'aguardando a confirmação no Windows' };
      case 'op_confirmed':
        return { text: 'Confirmado no Windows', detail: (OPERATION_VERBS[event.detail] || 'operação') + ' ' + (event.detail === 'stop_source' ? event.source || '' : name) };
      case 'op_succeeded':
        return { text: event.detail === 'unload' ? name + ' descarregado pelo painel' : event.detail === 'stop_source' ? (event.source || 'Processo') + ' encerrado' : 'Troca para ' + name + ' concluída',
          detail: isNum(value) ? 'em ' + core.duration(value) : '' };
      case 'op_failed':
        var code = (event.detail || '').split(':')[1] || '';
        return { text: 'Operação falhou', detail: ACTION_ERRORS[code] || code };
      case 'op_declined':
        return { text: 'Operação cancelada na confirmação', detail: (OPERATION_VERBS[event.detail] || '') + ' ' + (event.detail === 'stop_source' ? event.source || '' : name) };
      case 'op_expired':
        return { text: 'A confirmação expirou', detail: 'nada foi feito' };
      case 'request_failed':
        return { text: 'Requisição recusada' + (isNum(value) ? ' (' + value + ')' : ''), detail: name + (event.detail ? ' · ' + event.detail : '') };
      case 'vram_pressure':
        return { text: event.detail === 'pressured' ? 'VRAM cheia: paginando pela PCIe' : event.detail === 'elevated' ? 'VRAM quase cheia' : 'VRAM normal de novo', detail: event.model ? name : '' };
      case 'capacity_changed':
        return { text: name + (value === 1 ? ' voltou a caber' : ' deixou de caber'), detail: value === 1 ? '' : reasonText(event.detail) };
      case 'external_started':
        return { text: (event.source || 'Outra ferramenta') + ' carregou um modelo', detail: event.model || '' };
      case 'external_stopped':
        return { text: (event.source || 'Outra ferramenta') + ' liberou o modelo', detail: '' };
      case 'advisory_raised':
        return { text: 'Aviso: ' + (ADVISORY_LABELS[event.detail] || event.detail), detail: event.source || '' };
      case 'advisory_cleared':
        return { text: 'Resolvido: ' + (ADVISORY_LABELS[event.detail] || event.detail), detail: event.source || '' };
      default:
        return { text: event.code, detail: event.detail || '' };
    }
  }

  var SEVERITY_TONES = { info: 'info', ok: 'accent', warn: 'warn', danger: 'danger', neutral: 'muted' };

  function eventTone(event) {
    return SEVERITY_TONES[event.severity] || 'muted';
  }

  // advisoryText writes an advisory as a headline and what to do about it.
  function advisoryText(advisory) {
    var value = advisory.value;
    switch (advisory.code) {
      case 'gpu_video_engine':
        return {
          title: advisory.process + ' está usando o motor de vídeo da GPU (' + core.int(value) + '%)',
          detail: 'Parece gravação de tela ou Instant Replay' + (isNum(advisory.vram_mib) ? ', e segura ' + core.size(advisory.vram_mib) + ' de VRAM' : '') +
            '. Desligue antes de medir: tira folga da VRAM e muda o consumo da placa.'
        };
      case 'desktop_vram_over_reserve':
        var holders = Array.isArray(advisory.holders) && advisory.holders.length ?
          ' Quem mais ocupa: ' + advisory.holders.map(function (holder) { return holder.name.replace(/\.exe$/i, '') + ' ' + core.size(holder.vram_mib); }).join(' · ') + '.' : '';
        return {
          title: 'Os outros programas já usam ' + core.size(value) + ' de VRAM',
          detail: 'O edge reserva ' + core.size(advisory.limit) + ' para eles. Acima disso, o modelo maior não cabe na placa e o driver pagina pela PCIe — a leitura do prompt fica até 3× mais lenta.' + holders
        };
      case 'vram_paging':
        return {
          title: 'A VRAM está paginando para a RAM',
          detail: (isNum(value) ? core.size(value) + ' na memória compartilhada. ' : '') + 'O prompt fica lento enquanto isso durar; feche programas que usam a GPU.'
        };
      case 'gpu_hot':
        return {
          title: 'GPU a ' + core.int(value) + ' °C',
          detail: 'Acima de ' + core.int(advisory.limit) + ' °C a placa reduz o clock e as medições deixam de ser comparáveis.'
        };
      case 'edge_status_stale':
        return {
          title: 'O status do edge está atrasado',
          detail: 'A última resposta foi há ' + core.duration(value) + '; o que a página mostra pode não ser o estado atual.'
        };
      default:
        return { title: advisory.code, detail: '' };
    }
  }

  // ------------------------------------------------------------------ actions

  var ACTION_ERRORS = {
    inference_busy: 'Há uma requisição em andamento ou na fila; tente quando ela terminar.',
    insufficient_capacity: 'Sem memória para esse modelo agora.',
    model_conflict: 'Outro modelo está carregado.',
    model_not_found: 'O edge não conhece esse modelo.',
    unknown_model: 'O edge não conhece esse modelo.',
    upstream_unavailable: 'O roteador não conseguiu concluir a operação.',
    admin_pipe_not_listening: 'O edge não está aceitando comandos administrativos.',
    admin_pipe_unsupported: 'Comandos administrativos só existem no Windows.',
    admin_timeout: 'A operação demorou demais e foi abandonada.',
    admin_transport_failed: 'Falha ao falar com o edge pelo pipe administrativo.',
    operation_in_progress: 'Já há uma operação em andamento.',
    model_already_loaded: 'Esse modelo já está carregado.',
    model_not_loaded: 'Esse modelo não está carregado.',
    status_unavailable: 'O monitor ainda não recebeu o status do edge.',
    controls_unavailable: 'Os controles de modelo estão indisponíveis.',
    cross_origin: 'Pedido recusado: só esta página pode controlar modelos.',
    peer_not_allowed: 'Pedido recusado: só o navegador do usuário que roda o servidor pode controlar modelos.',
    monitor_unreachable: 'O monitor não respondeu ao pedido.',
    action_timeout: 'O monitor não confirmou o pedido a tempo. Confira o estado antes de tentar novamente.',
    unknown_source: 'Essa ferramenta não está mais na lista; aguarde a próxima leitura.',
    invalid_source: 'Pedido inválido.',
    nothing_to_stop: 'Não há um processo de modelo para encerrar nessa ferramenta.',
    process_gone: 'O processo já tinha terminado.',
    process_changed: 'O processo mudou desde que a página o mostrou; nada foi encerrado.',
    not_permitted: 'O Windows não permite encerrar esse processo.',
    terminate_failed: 'O Windows recusou encerrar o processo.',
    terminate_timeout: 'O processo não terminou a tempo.'
  };

  var CONTROL_REASONS = {
    unsupported: 'Os controles de modelo só funcionam no Windows.',
    misconfigured: 'O pipe administrativo do monitor está mal configurado.'
  };

  function actionError(code) {
    return ACTION_ERRORS[code] || 'Falha: ' + code + '.';
  }

  // ------------------------------------------------------------------ requests

  var ROUTES = { '/v1/responses': 'Responses', '/v1/chat/completions': 'Chat', '/v1/messages': 'Messages' };

  function routeLabel(route) {
    return ROUTES[route] || route || '';
  }

  var FINISH = {
    stop: { text: 'ok', tone: 'accent' },
    length: { text: 'limite', tone: 'warn' },
    tool_calls: { text: 'ferramenta', tone: 'info' },
    filtered: { text: 'filtrada', tone: 'warn' },
    cancelled: { text: 'cancelada', tone: 'muted' },
    other: { text: 'concluída', tone: 'muted' },
    unknown: { text: 'concluída', tone: 'muted' }
  };

  function finishOf(record) {
    if (record.finish === 'error' || (isNum(record.status) && record.status >= 400)) {
      return { text: 'erro ' + (isNum(record.status) ? record.status : ''), tone: 'danger', failed: true };
    }
    return FINISH[record.finish] || FINISH.unknown;
  }

  function metricEvidence(source, value) {
    if (!source) {
      return isNum(value) ? 'Origem não informada por esta versão da telemetria' : 'Valor não informado pela engine';
    }
    return {
      'runtime-usage': 'Contagem informada pela engine na resposta',
      'runtime-timings': 'Contagem ou velocidade informada pelos tempos da engine',
      'server-log': 'Valor informado pelo log da engine',
      'server-log-derived': 'Calculado a partir dos contadores e do estado do slot no log da engine',
      'stream-events-estimate': 'Estimativa pelos eventos da resposta; um evento pode conter mais de um token',
      'wall-clock-estimate': 'Estimativa pela duração observada no edge'
    }[source] || 'Origem não reconhecida pela página';
  }

  var TOOL_NAMES = { 'lm-studio': 'LM Studio', ollama: 'Ollama', 'llama.cpp': 'llama.cpp', koboldcpp: 'KoboldCpp', jan: 'Jan', gpt4all: 'GPT4All' };

  function toolName(tool) {
    return TOOL_NAMES[tool] || tool;
  }

  window.CIA.domain = {
    modelStatuses: modelStatuses, models: models, modelStatus: modelStatus, modelInfo: modelInfo,
    displayName: displayName, prettyName: prettyName, shortName: shortName, seriesOf: seriesOf, publicModel: publicModel,
    outputCeiling: outputCeiling, startingModel: startingModel, lens: lens, fit: fit, vramOutlook: vramOutlook,
    reasonText: reasonText, eventText: eventText, eventTone: eventTone, advisoryText: advisoryText,
    actionError: actionError, CONTROL_REASONS: CONTROL_REASONS, routeLabel: routeLabel, finishOf: finishOf,
    metricEvidence: metricEvidence, toolName: toolName, ADVISORY_LABELS: ADVISORY_LABELS
  };
})();
