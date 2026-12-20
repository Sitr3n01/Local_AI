//! O painel do servidor: o estado do edge e da máquina no formato da interface (`ServerView`,
//! descrito em `ui/api.js`).
//!
//! A fonte principal é o snapshot do monitor do servidor (`cia-monitor`), que já traz o status e
//! a telemetria do edge junto com a máquina (VRAM, RAM, commit, GPU, CPU, sensores e avisos).
//! Sem o monitor, o painel mostra só o que o edge publica (modelos, veredictos, fila e a
//! requisição em andamento). As regras de "cabe / não cabe" ficam na interface, como no monitor;
//! aqui só se copiam os números.

use edge_client::{EdgeStatus, Inference};
use serde::Serialize;
use serde_json::Value;

/// Estado do servidor e da máquina para o painel da direita.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    /// O edge respondeu.
    pub online: bool,
    /// Os números da máquina vieram do monitor do servidor.
    pub monitor: bool,
    /// `idle`, `queued`, `loading`, `prompt`, `generating`, `busy` ou `maintenance`.
    pub phase: String,
    pub active_model: Option<String>,
    /// Degrau carregado do modelo ativo.
    pub loaded_tier: Option<String>,
    /// O modelo que o servidor carrega no primeiro pedido.
    pub public_model: Option<String>,
    /// Quanto da carga já foi (0 a 1), quando o monitor mede.
    pub load_progress: Option<f64>,
    pub queue: QueueView,
    /// A requisição que segura a vaga agora.
    pub live: Option<LiveView>,
    /// A última requisição terminada.
    pub last_request: Option<LastRequestView>,
    /// A máquina; `None` sem o monitor e sem nada do edge.
    pub hardware: Option<HardwareView>,
    pub models: Vec<ServerModelView>,
    pub advisories: Vec<AdvisoryView>,
    /// Se o edge aceita pedidos, e por quê não; `None` com o servidor desligado.
    pub health: Option<HealthView>,
}

/// Se o edge aceita pedidos: o que a bandeja do servidor usa para decidir o estado ("Pronto",
/// "Sem espaço", "Degradado").
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthView {
    /// `canary` ou `final`.
    pub environment: Option<String>,
    /// O edge aceita pedidos.
    pub ready: bool,
    /// O roteador de modelos responde.
    pub upstream_ready: bool,
    /// O modelo público cabe agora.
    pub capacity_ok: bool,
    /// O motivo de não caber (`insufficient_physical_memory`…).
    pub capacity_reason: Option<String>,
}

/// A vaga de inferência e a fila.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct QueueView {
    pub active: u32,
    pub queued: u32,
    /// Rótulo de quem segura a vaga (`X-CIA-Client`).
    pub client: Option<String>,
}

/// A requisição em andamento.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    pub model: String,
    pub tokens_per_second: Option<f64>,
    pub output_tokens: u32,
    pub max_output_tokens: Option<u32>,
}

/// A última requisição terminada, com os números do runtime.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LastRequestView {
    pub model: String,
    pub tokens_per_second: Option<f64>,
    pub prompt_tokens: Option<u32>,
    pub cached_tokens: Option<u32>,
    pub output_tokens: Option<u32>,
}

/// A máquina, nas unidades do monitor (MiB para a placa, bytes para a memória).
///
/// Os campos em MiB levam o nome que a interface lê (`vramUsedMiB`): o `camelCase` sozinho daria
/// `vramUsedMib`, e o painel e a bandeja não achariam o número.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareView {
    pub gpu_name: Option<String>,
    pub gpu_util: Option<f64>,
    #[serde(rename = "vramTotalMiB")]
    pub vram_total_mib: Option<f64>,
    #[serde(rename = "vramUsedMiB")]
    pub vram_used_mib: Option<f64>,
    #[serde(rename = "vramSharedMiB")]
    pub vram_shared_mib: Option<f64>,
    /// VRAM do processo do modelo carregado.
    #[serde(rename = "modelVramMiB")]
    pub model_vram_mib: Option<f64>,
    pub cpu_name: Option<String>,
    pub cpu_util: Option<f64>,
    pub ram_total_bytes: Option<f64>,
    pub ram_used_bytes: Option<f64>,
    pub commit_limit_bytes: Option<f64>,
    pub commit_used_bytes: Option<f64>,
    pub gpu_temp_c: Option<f64>,
    pub power_w: Option<f64>,
    pub disk_bytes_per_second: Option<f64>,
}

/// Um modelo do manifesto, com o veredicto do edge e os números da admissão.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerModelView {
    pub id: String,
    /// O nome do modelo em todas as telas: o nome curto do app, com o do manifesto só de reserva
    /// e um sufixo curto da quantização quando dois modelos ficariam com o mesmo nome.
    pub name: String,
    /// A quantização, como o manifesto a escreve ("UD-IQ3_XXS"), para o detalhe do modelo.
    pub quantization: Option<String>,
    /// O contexto máximo do manifesto ("512k"), para o detalhe do modelo.
    pub max_context: Option<String>,
    pub active: bool,
    pub starting: bool,
    /// O edge admite carregar o modelo agora.
    pub available: bool,
    /// Código do motivo (`insufficient_physical_memory`, ...); a interface escreve a frase.
    pub reason: String,
    pub loaded_tier: Option<String>,
    pub capacity: CapacityView,
}

/// Os números da admissão (GiB), como o edge os calcula.
///
/// Como em [`HardwareView`], cada número leva o nome que a interface lê (`requiredPhysicalGiB`),
/// e não o do `camelCase` (`requiredPhysicalGib`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapacityView {
    /// O degrau em uso ou escolhido para a próxima carga.
    pub tier: Option<String>,
    /// Resultado por janela pedida. Servidores antigos só informavam o degrau do veredicto.
    #[serde(skip)]
    pub(crate) tier_reasons: std::collections::BTreeMap<String, String>,
    #[serde(rename = "requiredVramGiB")]
    pub required_vram_gib: Option<f64>,
    #[serde(rename = "deviceVramGiB")]
    pub device_vram_gib: Option<f64>,
    #[serde(rename = "reserveVramGiB")]
    pub reserve_vram_gib: Option<f64>,
    #[serde(rename = "requiredPhysicalGiB")]
    pub required_physical_gib: Option<f64>,
    #[serde(rename = "physicalHeadroomGiB")]
    pub physical_headroom_gib: Option<f64>,
    #[serde(rename = "reservePhysicalGiB")]
    pub reserve_physical_gib: Option<f64>,
    #[serde(rename = "reclaimablePhysicalGiB")]
    pub reclaimable_physical_gib: Option<f64>,
    #[serde(rename = "requiredCommitGiB")]
    pub required_commit_gib: Option<f64>,
    #[serde(rename = "commitHeadroomGiB")]
    pub commit_headroom_gib: Option<f64>,
    #[serde(rename = "reserveCommitGiB")]
    pub reserve_commit_gib: Option<f64>,
    #[serde(rename = "reclaimableCommitGiB")]
    pub reclaimable_commit_gib: Option<f64>,
    /// A conta já desconta o que o modelo carregado devolve na troca.
    pub reclaimable: bool,
}

/// O painel completo do servidor: o resumo do painel lateral, os dados como vieram (para as abas
/// de modelos, requisições e conexão) e os endereços para conectar clientes.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ServerDetail {
    pub view: ServerView,
    /// O snapshot do monitor sem mudanças; `None` sem o monitor.
    pub snapshot: Option<Value>,
    /// O status do edge, quando veio direto dele (sem o monitor).
    pub status: Option<Value>,
    /// A telemetria do edge, quando veio direto dele (sem o monitor).
    pub inference: Option<Inference>,
    pub endpoints: Endpoints,
}

/// Endereços do servidor local, para conectar outros clientes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Endpoints {
    /// Rotas compatíveis com OpenAI (`…/v1`).
    pub openai: String,
    /// Rota Anthropic (a raiz da API, como em `ANTHROPIC_BASE_URL`).
    pub anthropic: String,
    /// Plano de controle (status e telemetria), sem credencial.
    pub control: String,
    /// Monitor do servidor.
    pub monitor: String,
}

/// Um aviso do monitor, já escrito.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct AdvisoryView {
    pub title: String,
    pub detail: String,
}

/// Monta o painel. Com `monitor`, o status e a telemetria saem dele e `status`/`inference` são
/// ignorados. `names` dá o nome que o app usa para um id, quando o status não traz um.
pub fn build(
    monitor: Option<&Value>,
    status: Option<&Value>,
    inference: Option<Inference>,
    names: &dyn Fn(&str) -> Option<String>,
) -> ServerView {
    let edge = monitor.map(|m| &m["edge"]);
    let (status, inference) = match edge {
        Some(edge) => (
            edge.get("status").filter(|s| s.is_object()),
            edge.get("inference").map(Inference::from_json),
        ),
        None => (status, inference),
    };
    let reachable = edge.is_none_or(|e| e["reachable"].as_bool().unwrap_or(true));
    let Some(status) = status.filter(|_| reachable) else {
        return ServerView {
            online: false,
            monitor: monitor.is_some(),
            phase: "offline".into(),
            hardware: monitor.and_then(|m| hardware(m, None)),
            ..ServerView::default()
        };
    };
    let inference = inference.unwrap_or_default();
    let typed = EdgeStatus::from_json(status.clone()).ok();
    let manifest = |id: &str| {
        status["models"]
            .as_array()
            .and_then(|list| list.iter().find(|m| m["id"].as_str() == Some(id)))
            .and_then(|m| text(&m["display_name"]))
            .map(|raw| ManifestName::parse(&raw))
    };
    let loaded_tier_of = |id: &str, entry: Option<&Value>| {
        entry.and_then(|e| text(&e["loaded_tier"])).or_else(|| {
            typed
                .as_ref()
                .and_then(|t| t.loaded_tier(id))
                .map(str::to_owned)
        })
    };
    let mut models: Vec<ServerModelView> = status["model_statuses"]
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(|m| {
                    let id = text(&m["id"])?;
                    let parts = manifest(&id);
                    Some(ServerModelView {
                        // o nome do app também é cortado: o servidor manda o nome inteiro
                        // ("Gemma 4 12B QAT | UD-Q4_K_XL | 256k context") e ele vencia o corte
                        name: names(&id)
                            .map(|n| short_name(&n))
                            .filter(|n| !n.is_empty())
                            .or_else(|| parts.as_ref().map(|p| p.title.clone()))
                            .unwrap_or_else(|| id.clone()),
                        quantization: parts.as_ref().and_then(|p| p.quantization.clone()),
                        max_context: parts.and_then(|p| p.context),
                        active: m["active"].as_bool().unwrap_or(false),
                        starting: m["process_state"].as_str() == Some("starting"),
                        available: m["available"].as_bool().unwrap_or(false),
                        reason: text(&m["reason"]).unwrap_or_default(),
                        loaded_tier: loaded_tier_of(&id, Some(m)),
                        capacity: capacity(&m["capacity"]),
                        id,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let mut naming: Vec<Naming> = models
        .iter()
        .map(|m| Naming {
            id: m.id.clone(),
            name: m.name.clone(),
            quantization: m.quantization.clone(),
        })
        .collect();
    disambiguate(&mut naming);
    for (model, named) in models.iter_mut().zip(naming) {
        model.name = named.name;
    }
    let active_model = text(&status["active_model"]);
    let gate = &status["gate"];
    let live = inference.live.first().map(|l| LiveView {
        model: l.model.clone(),
        tokens_per_second: l.tokens_per_second,
        output_tokens: l.output_tokens,
        max_output_tokens: l.max_output_tokens,
    });
    let last_request = inference.recent.first().map(|r| LastRequestView {
        model: r.model.clone(),
        tokens_per_second: r.decode_tokens_per_second,
        prompt_tokens: r.prompt_tokens,
        cached_tokens: r.cached_tokens,
        output_tokens: r.output_tokens,
    });
    let activity = monitor.map(|m| &m["activity"]);
    let phase = match activity.and_then(|a| a["phase"].as_str()) {
        Some(phase) => monitor_phase(phase),
        None => edge_phase(status, &inference, &models),
    };
    ServerView {
        online: true,
        monitor: monitor.is_some(),
        phase: phase.into(),
        loaded_tier: active_model.as_deref().and_then(|id| {
            models
                .iter()
                .find(|m| m.id == id)
                .and_then(|m| m.loaded_tier.clone())
                .or_else(|| loaded_tier_of(id, None))
        }),
        active_model,
        public_model: text(&status["capacity"]["model"]),
        load_progress: activity.and_then(|a| a["progress"]["ratio"].as_f64()),
        queue: QueueView {
            active: count(&gate["active"]),
            queued: count(&gate["queued"]),
            client: text(&gate["active_client"]),
        },
        live,
        last_request,
        hardware: match monitor {
            Some(m) => hardware(m, Some(status)),
            None => edge_hardware(status),
        },
        models,
        advisories: monitor
            .and_then(|m| m["advisories"].as_array())
            .map(|list| list.iter().map(advisory).collect())
            .unwrap_or_default(),
        health: Some(HealthView {
            environment: text(&status["deployment"]["environment"]),
            ready: status["ready"].as_bool().unwrap_or(true),
            upstream_ready: status["upstream"]["reachable"].as_bool().unwrap_or(true),
            capacity_ok: status["capacity"]["available"].as_bool().unwrap_or(true),
            capacity_reason: text(&status["capacity"]["reason"]),
        }),
    }
}

/// O `display_name` do manifesto ("Qwen 4 35B-A3B | UD-IQ3_XXS | 512k context") em partes.
struct ManifestName {
    title: String,
    quantization: Option<String>,
    context: Option<String>,
}

impl ManifestName {
    fn parse(raw: &str) -> Self {
        let mut parts = raw
            .split(['|', '·'])
            .map(str::trim)
            .filter(|p| !p.is_empty());
        let title = parts.next().unwrap_or_default().to_owned();
        let (mut quantization, mut context) = (None, None);
        for part in parts {
            let lower = part.to_ascii_lowercase();
            if let Some(size) = lower.strip_suffix("context") {
                context = Some(size.trim().to_owned());
            } else if quantization.is_none() {
                quantization = Some(part.to_owned());
            }
        }
        Self {
            title,
            quantization,
            context,
        }
    }
}

/// "UD-IQ3_XXS" vira "IQ3", "Q4_K_M" vira "Q4": o sufixo curto que separa variantes.
fn short_quantization(quantization: &str) -> String {
    let trimmed = quantization.trim();
    let base = match trimmed.get(..3) {
        Some(head) if head.eq_ignore_ascii_case("ud-") => &trimmed[3..],
        _ => trimmed,
    };
    base.split('_').next().unwrap_or(base).to_owned()
}

/// O nome curto de um modelo: o título do `display_name` do servidor ("Qwen 4 35B-A3B | UD-IQ3_XXS
/// | 512k context" vira "Qwen 4 35B-A3B"). Um nome sem partes fica como está.
pub fn short_name(display_name: &str) -> String {
    ManifestName::parse(display_name).title
}

/// Os nomes de uma lista de modelos (`id`, `display_name`), na ordem dela: o nome curto, e dois com
/// o mesmo nome ganham o sufixo da quantização, como nas telas do servidor. É o nome do menu de
/// modelos; as telas do servidor chegam ao mesmo nome a partir dele.
pub fn short_names(models: &[(&str, Option<&str>)]) -> Vec<String> {
    let mut naming: Vec<Naming> = models
        .iter()
        .map(|&(id, display_name)| {
            let parts = display_name
                .map(str::trim)
                .filter(|n| !n.is_empty())
                .map(ManifestName::parse);
            Naming {
                id: id.to_owned(),
                name: parts
                    .as_ref()
                    .map(|p| p.title.clone())
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| id.to_owned()),
                quantization: parts.and_then(|p| p.quantization),
            }
        })
        .collect();
    disambiguate(&mut naming);
    naming.into_iter().map(|n| n.name).collect()
}

/// O que o desempate dos nomes lê de cada modelo.
struct Naming {
    id: String,
    name: String,
    quantization: Option<String>,
}

/// Dois modelos com o mesmo nome ganham um sufixo curto ("Qwen 4 35B · IQ3"), o mesmo em todas
/// as telas. Sem quantização no manifesto, o sufixo é o id.
fn disambiguate(models: &mut [Naming]) {
    let collides = |models: &[Naming], i: usize| {
        models
            .iter()
            .enumerate()
            .any(|(j, other)| j != i && other.name == models[i].name)
    };
    let duplicated: Vec<usize> = (0..models.len()).filter(|&i| collides(models, i)).collect();
    for &i in &duplicated {
        let suffix = models[i]
            .quantization
            .as_deref()
            .map(short_quantization)
            .unwrap_or_else(|| models[i].id.clone());
        models[i].name = format!("{} · {suffix}", models[i].name);
    }
    // a mesma quantização curta em dois (IQ3_XXS e IQ3_M): o id desempata
    for i in duplicated {
        if collides(models, i) {
            models[i].name = format!("{} · {}", models[i].name, models[i].id);
        }
    }
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn count(v: &Value) -> u32 {
    v.as_u64()
        .map_or(0, |n| u32::try_from(n).unwrap_or(u32::MAX))
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|n| n.is_finite())
}

impl CapacityView {
    /// Tenta a menor janela estável que atende ao pedido. Se nenhuma tem esse
    /// tamanho, oferece a maior que cabe. O botão só altera a rodada repetida.
    pub(crate) fn retry_tier(
        &self,
        profile: Option<&app_core::profiles::ModelProfileInfo>,
        tried: Option<&str>,
    ) -> Option<String> {
        if let Some(profile) = profile
            && !self.tier_reasons.is_empty()
        {
            let requested = profile
                .tiers
                .iter()
                .find(|t| Some(t.name.as_str()) == tried);
            let fits = profile.tiers.iter().filter(|t| {
                !t.experimental
                    && t.admissible
                    && Some(t.name.as_str()) != tried
                    && self
                        .tier_reasons
                        .get(&t.name)
                        .is_some_and(|r| r == "available")
            });
            if let Some(t) = requested
                .and_then(|target| {
                    fits.clone()
                        .filter(|t| t.tokens >= target.tokens)
                        .min_by_key(|t| t.tokens)
                })
                .or_else(|| fits.max_by_key(|t| t.tokens))
            {
                return Some(t.name.clone());
            }
            return None;
        }
        self.tier
            .clone()
            .or_else(|| profile.map(|p| p.auto_ceiling.clone()))
            .filter(|name| !name.is_empty() && Some(name.as_str()) != tried)
    }
}

fn capacity(c: &Value) -> CapacityView {
    let reclaim_physical = num(&c["reclaimable_physical_gib"]);
    let reclaim_commit = num(&c["reclaimable_commit_gib"]);
    CapacityView {
        tier: text(&c["tier"]),
        tier_reasons: c["tier_reasons"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(name, reason)| Some((name.clone(), text(reason)?)))
            .collect(),
        required_vram_gib: num(&c["required_vram_gib"]),
        device_vram_gib: num(&c["device_vram_gib"]),
        reserve_vram_gib: num(&c["reserve_vram_gib"]),
        required_physical_gib: num(&c["required_physical_gib"]),
        physical_headroom_gib: num(&c["physical_headroom_gib"]),
        reserve_physical_gib: num(&c["reserve_physical_gib"]),
        reclaimable_physical_gib: reclaim_physical,
        required_commit_gib: num(&c["required_commit_gib"]),
        commit_headroom_gib: num(&c["commit_headroom_gib"]),
        reserve_commit_gib: num(&c["reserve_commit_gib"]),
        reclaimable_commit_gib: reclaim_commit,
        reclaimable: reclaim_physical.is_some() || reclaim_commit.is_some(),
    }
}

/// As fases do monitor no vocabulário do painel.
fn monitor_phase(phase: &str) -> &'static str {
    match phase {
        "draining" => "maintenance",
        "loading" => "loading",
        "prompt" | "working" => "prompt",
        "generating" => "generating",
        "queued" => "queued",
        "external" | "external_ready" => "busy",
        "offline" => "offline",
        _ => "idle",
    }
}

/// Sem o monitor, a fase sai do status e da telemetria do edge.
fn edge_phase(status: &Value, inference: &Inference, models: &[ServerModelView]) -> &'static str {
    let gate = &status["gate"];
    if status["maintenance"]["draining"].as_bool() == Some(true) {
        "maintenance"
    } else if models.iter().any(|m| m.starting) || gate["reloading"].is_object() {
        "loading"
    } else if let Some(live) = inference.live.first() {
        if live.phase == "generating" {
            "generating"
        } else {
            "prompt"
        }
    } else if count(&gate["queued"]) > 0 {
        "queued"
    } else if count(&gate["active"]) > 0 {
        "busy"
    } else {
        "idle"
    }
}

/// A máquina pelo monitor; a placa fica com o total do driver ou o declarado no manifesto.
fn hardware(monitor: &Value, status: Option<&Value>) -> Option<HardwareView> {
    let hw = monitor.get("hardware").filter(|h| h.is_object())?;
    let machine = &monitor["machine"];
    let cpu_name = text(&machine["cpu_name"]).map(|name| {
        match (machine["cores"].as_u64(), machine["threads"].as_u64()) {
            (Some(cores), Some(threads)) => {
                format!("{name} · {cores} núcleos, {threads} threads")
            }
            _ => name,
        }
    });
    let disk = match (
        num(&hw["disk_read_bytes_per_second"]),
        num(&hw["disk_write_bytes_per_second"]),
    ) {
        (None, None) => None,
        (read, write) => Some(read.unwrap_or(0.0) + write.unwrap_or(0.0)),
    };
    Some(HardwareView {
        gpu_name: text(&hw["gpu_name"]),
        gpu_util: num(&hw["gpu_util"]),
        vram_total_mib: num(&hw["vram_total_mib"]).or_else(|| status.and_then(device_vram_mib)),
        vram_used_mib: num(&hw["vram_dedicated_mib"]),
        vram_shared_mib: num(&hw["vram_shared_mib"]),
        model_vram_mib: num(&hw["model_process"]["vram_dedicated_mib"]),
        cpu_name,
        cpu_util: num(&hw["cpu_util"]),
        ram_total_bytes: num(&hw["ram_total_bytes"]),
        ram_used_bytes: num(&hw["ram_used_bytes"]),
        commit_limit_bytes: num(&hw["commit_limit_bytes"]),
        commit_used_bytes: num(&hw["commit_used_bytes"]),
        gpu_temp_c: num(&hw["gpu_temp_c"]),
        power_w: num(&hw["power_w"]),
        disk_bytes_per_second: disk,
    })
}

/// Sem o monitor, o edge ainda diz quanto da placa está ocupado (`gpu_memory`).
fn edge_hardware(status: &Value) -> Option<HardwareView> {
    let gpu = &status["gpu_memory"];
    let used = num(&gpu["dedicated_mib"])?;
    Some(HardwareView {
        gpu_name: text(&gpu["adapter"]),
        vram_used_mib: Some(used),
        vram_shared_mib: num(&gpu["shared_mib"]),
        vram_total_mib: device_vram_mib(status),
        ..HardwareView::default()
    })
}

fn device_vram_mib(status: &Value) -> Option<f64> {
    num(&status["capacity"]["device_vram_gib"]).map(|gib| gib * 1024.0)
}

/// Tamanho em MiB escrito como no monitor: "800 MiB" ou "1,2 GiB".
fn size(mib: f64) -> String {
    if mib >= 1024.0 {
        format!("{:.1} GiB", mib / 1024.0).replace('.', ",")
    } else {
        format!("{} MiB", mib.round())
    }
}

/// O aviso do monitor (um código com números) em título e detalhe, como a página do monitor.
fn advisory(a: &Value) -> AdvisoryView {
    let value = num(&a["value"]);
    let limit = num(&a["limit"]);
    let whole = |v: Option<f64>| v.map_or("–".to_owned(), |v| format!("{}", v.round()));
    let code = a["code"].as_str().unwrap_or_default();
    match code {
        "gpu_video_engine" => AdvisoryView {
            title: format!(
                "{} está usando o motor de vídeo da GPU ({}%)",
                text(&a["process"]).unwrap_or_else(|| "Um programa".into()),
                whole(value)
            ),
            detail: format!(
                "Parece gravação de tela ou Instant Replay{}. Ela tira folga da VRAM e divide a placa com o modelo.",
                num(&a["vram_mib"])
                    .map(|v| format!(", e segura {} de VRAM", size(v)))
                    .unwrap_or_default()
            ),
        },
        "desktop_vram_over_reserve" => {
            let holders: Vec<String> = a["holders"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(|h| {
                            let name = text(&h["name"])?;
                            let name = name
                                .strip_suffix(".exe")
                                .or_else(|| name.strip_suffix(".EXE"))
                                .unwrap_or(&name)
                                .to_owned();
                            Some(format!(
                                "{name} {}",
                                size(num(&h["vram_mib"]).unwrap_or(0.0))
                            ))
                        })
                        .collect()
                })
                .unwrap_or_default();
            AdvisoryView {
                title: format!(
                    "Os outros programas já usam {} de VRAM",
                    value.map_or("–".into(), size)
                ),
                detail: format!(
                    "O servidor reserva {} para eles. Acima disso, o modelo maior não cabe na placa e o driver pagina pela PCIe: a leitura do prompt fica até 3× mais lenta.{}",
                    limit.map_or("–".into(), size),
                    if holders.is_empty() {
                        String::new()
                    } else {
                        format!(" Quem mais ocupa: {}.", holders.join(" · "))
                    }
                ),
            }
        }
        "vram_paging" => AdvisoryView {
            title: "A VRAM está paginando para a RAM".into(),
            detail: format!(
                "{}O prompt fica lento enquanto isso durar; feche programas que usam a GPU.",
                value
                    .map(|v| format!("{} na memória compartilhada. ", size(v)))
                    .unwrap_or_default()
            ),
        },
        "gpu_hot" => AdvisoryView {
            title: format!("GPU a {} °C", whole(value)),
            detail: format!(
                "Acima de {} °C a placa reduz o clock e o modelo fica mais lento.",
                whole(limit)
            ),
        },
        "edge_status_stale" => AdvisoryView {
            title: "O status do servidor está atrasado".into(),
            detail: format!(
                "A última resposta foi há {} s; o painel pode não mostrar o estado atual.",
                whole(value.map(|ms| ms / 1000.0))
            ),
        },
        other => AdvisoryView {
            title: other.to_owned(),
            detail: String::new(),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn no_names(_: &str) -> Option<String> {
        None
    }

    #[test]
    fn retry_uses_the_requested_window_instead_of_the_preload() {
        let mut profile = app_core::profiles::ModelProfileInfo::fixed(32768);
        profile.tiers = [32, 64, 128, 256, 512, 1024]
            .into_iter()
            .map(|size| app_core::profiles::TierInfo {
                name: format!("{size}k"),
                tokens: size * 1024,
                compact: None,
                max_output: None,
                experimental: size == 1024,
                admissible: true,
            })
            .collect();
        profile.auto_ceiling = "512k".into();
        let c = capacity(&json!({"tier": "32k", "tier_reasons": {
            "32k": "available", "64k": "insufficient_vram_now",
            "128k": "available", "256k": "insufficient_physical_memory",
            "512k": "available", "1024k": "available"
        }}));
        assert_eq!(
            c.retry_tier(Some(&profile), Some("64k")).as_deref(),
            Some("128k")
        );
        assert_eq!(
            c.retry_tier(Some(&profile), Some("1024k")).as_deref(),
            Some("512k")
        );
        let old = capacity(&json!({"tier": "32k"}));
        assert_eq!(
            old.retry_tier(Some(&profile), Some("1024k")).as_deref(),
            Some("32k")
        );
        assert_eq!(old.retry_tier(Some(&profile), Some("32k")), None);
        let unnamed = capacity(&json!({}));
        assert_eq!(
            unnamed.retry_tier(Some(&profile), Some("1024k")).as_deref(),
            Some("512k")
        );
    }

    fn status() -> Value {
        json!({
            "ready": true,
            "active_model": "qwen",
            "gate": { "active": 1, "queued": 2, "active_client": "ia-sh" },
            "capacity": { "model": "gemma", "device_vram_gib": 15.9 },
            "gpu_memory": { "dedicated_mib": 12000.0, "shared_mib": 600.0, "adapter": "RX 9070 XT" },
            "models": [
                { "id": "qwen", "display_name": "Qwen 4 35B", "loaded_tier": "64k" },
                { "id": "gemma", "display_name": "Gemma 4 12B" }
            ],
            "model_statuses": [
                { "id": "qwen", "available": true, "active": true, "process_state": "running",
                  "reason": "model_already_running", "capacity": {} },
                { "id": "gemma", "available": false, "active": false, "process_state": "stopped",
                  "reason": "insufficient_physical_memory",
                  "capacity": { "required_physical_gib": 18.2, "physical_headroom_gib": 17.6,
                                "reclaimable_physical_gib": 6.0, "required_vram_gib": 9.7 } }
            ]
        })
    }

    /// O contrato com a interface: cada número de memória sai com o nome que o painel, a página
    /// do servidor e a bandeja leem. Com o `camelCase` sozinho eles saíam como `…Gib`/`…Mib`, e
    /// o painel mostrava "–" em todos.
    #[test]
    fn the_ui_reads_every_memory_figure_by_the_name_it_is_sent() {
        let ui = [
            include_str!("../ui/servidor-comum.js"),
            include_str!("../ui/servidor.js"),
            include_str!("../ui/servidor-pagina.js"),
            include_str!("../ui/bandeja.js"),
        ]
        .concat();
        let mut keys = Vec::new();
        for view in [
            serde_json::to_value(HardwareView::default()).unwrap(),
            serde_json::to_value(CapacityView::default()).unwrap(),
        ] {
            keys.extend(view.as_object().unwrap().keys().cloned());
        }
        let memory: Vec<&String> = keys
            .iter()
            .filter(|key| {
                let key = key.to_ascii_lowercase();
                key.ends_with("gib") || key.ends_with("mib")
            })
            .collect();
        assert_eq!(memory.len(), 15, "{memory:?}");
        for key in memory {
            assert!(
                key.ends_with("GiB") || key.ends_with("MiB"),
                "{key} sai sem a unidade que a interface usa"
            );
            assert!(ui.contains(key.as_str()), "a interface não lê {key}");
        }
    }

    #[test]
    fn edge_only_gives_models_verdicts_queue_and_the_card() {
        let inference = Inference::from_json(&json!({
            "live": [{ "model": "qwen", "phase": "generating", "output_tokens": 50,
                       "tokens_per_second": 40.0, "max_output_tokens": 8192 }],
            "recent": [{ "model": "qwen", "prompt_tokens": 9000, "output_tokens": 300,
                         "decode_tokens_per_second": 38.5 }]
        }));
        let view = build(None, Some(&status()), Some(inference), &no_names);
        assert!(view.online && !view.monitor);
        assert_eq!(view.phase, "generating");
        assert_eq!(view.active_model.as_deref(), Some("qwen"));
        assert_eq!(view.loaded_tier.as_deref(), Some("64k"));
        assert_eq!(view.public_model.as_deref(), Some("gemma"));
        assert_eq!(
            (view.queue.active, view.queue.queued),
            (1, 2),
            "a fila vem do gate"
        );
        assert_eq!(view.live.as_ref().unwrap().tokens_per_second, Some(40.0));
        assert_eq!(
            view.last_request.as_ref().unwrap().prompt_tokens,
            Some(9000)
        );
        let gemma = &view.models[1];
        assert_eq!(
            (gemma.name.as_str(), gemma.available),
            ("Gemma 4 12B", false)
        );
        assert_eq!(gemma.reason, "insufficient_physical_memory");
        assert!(gemma.capacity.reclaimable);
        assert_eq!(view.models[0].loaded_tier.as_deref(), Some("64k"));
        let hw = view.hardware.unwrap();
        assert_eq!(hw.vram_used_mib, Some(12000.0));
        assert_eq!(hw.vram_total_mib, Some(15.9 * 1024.0));
        assert!(
            hw.ram_total_bytes.is_none(),
            "sem o monitor não há RAM nem CPU"
        );
    }

    #[test]
    fn the_monitor_brings_the_machine_phase_progress_and_advisories() {
        let monitor = json!({
            "edge": { "reachable": true, "status": status(),
                      "inference": { "live": [], "recent": [] } },
            "activity": { "phase": "loading", "progress": { "model": "gemma", "ratio": 0.42 } },
            "machine": { "cpu_name": "AMD Ryzen 7 7700X", "cores": 8, "threads": 16 },
            "hardware": { "gpu_name": "AMD Radeon RX 9070 XT", "gpu_util": 97.0,
                          "vram_total_mib": 16304.0, "vram_dedicated_mib": 12100.0,
                          "vram_shared_mib": 610.0, "model_process": { "vram_dedicated_mib": 8900.0 },
                          "cpu_util": 12.0, "ram_total_bytes": 33393000000.0, "ram_used_bytes": 21000000000.0,
                          "commit_limit_bytes": 67700000000.0, "commit_used_bytes": 50000000000.0,
                          "disk_read_bytes_per_second": 1000.0, "disk_write_bytes_per_second": 500.0,
                          "gpu_temp_c": 71.0, "power_w": 233.0 },
            "advisories": [
                { "code": "gpu_video_engine", "process": "obs64.exe", "value": 18.0, "vram_mib": 700.0 },
                { "code": "desktop_vram_over_reserve", "value": 5200.0, "limit": 4096.0,
                  "holders": [{ "name": "chrome.exe", "vram_mib": 2048.0 }] },
                { "code": "novo_codigo" }
            ]
        });
        let view = build(Some(&monitor), None, None, &no_names);
        assert!(view.online && view.monitor);
        assert_eq!(view.phase, "loading");
        assert_eq!(view.load_progress, Some(0.42));
        let hw = view.hardware.unwrap();
        assert_eq!(
            hw.cpu_name.as_deref(),
            Some("AMD Ryzen 7 7700X · 8 núcleos, 16 threads")
        );
        assert_eq!(hw.model_vram_mib, Some(8900.0));
        assert_eq!(hw.disk_bytes_per_second, Some(1500.0));
        assert_eq!(
            view.advisories[0].title,
            "obs64.exe está usando o motor de vídeo da GPU (18%)"
        );
        assert!(view.advisories[0].detail.contains("700 MiB"));
        assert_eq!(
            view.advisories[1].title,
            "Os outros programas já usam 5,1 GiB de VRAM"
        );
        assert!(
            view.advisories[1]
                .detail
                .contains("Quem mais ocupa: chrome 2,0 GiB.")
        );
        assert_eq!(view.advisories[2].title, "novo_codigo");
    }

    #[test]
    fn an_unreachable_edge_is_offline_but_the_machine_still_shows() {
        let monitor = json!({
            "edge": { "reachable": false, "status": null },
            "activity": { "phase": "offline" },
            "hardware": { "cpu_util": 5.0 }
        });
        let view = build(Some(&monitor), None, None, &no_names);
        assert!(!view.online && view.monitor);
        assert_eq!(view.phase, "offline");
        assert_eq!(view.hardware.unwrap().cpu_util, Some(5.0));
        let nothing = build(None, None, None, &no_names);
        assert!(!nothing.online && nothing.hardware.is_none() && nothing.models.is_empty());
    }

    #[test]
    fn phases_without_the_monitor() {
        let names = |id: &str| (id == "x").then(|| "Modelo X".to_owned());
        let idle = json!({ "gate": { "active": 0 }, "model_statuses": [{ "id": "x" }] });
        let view = build(None, Some(&idle), None, &names);
        assert_eq!(view.phase, "idle");
        assert_eq!(
            view.models[0].name, "Modelo X",
            "o nome do app vale sem display_name"
        );
        let draining = json!({ "maintenance": { "draining": true } });
        assert_eq!(
            build(None, Some(&draining), None, &no_names).phase,
            "maintenance"
        );
        let queued = json!({ "gate": { "active": 0, "queued": 1 } });
        assert_eq!(build(None, Some(&queued), None, &no_names).phase, "queued");
        let starting = json!({ "model_statuses": [{ "id": "x", "process_state": "starting" }] });
        assert_eq!(
            build(None, Some(&starting), None, &no_names).phase,
            "loading"
        );
        let prompt =
            Inference::from_json(&json!({ "live": [{ "model": "x", "phase": "prompt" }] }));
        assert_eq!(
            build(None, Some(&idle), Some(prompt), &no_names).phase,
            "prompt"
        );
        let other = json!({ "gate": { "active": 1, "active_client": "Claude Local" } });
        let busy = build(None, Some(&other), None, &no_names);
        assert_eq!(
            (busy.phase.as_str(), busy.queue.client.as_deref()),
            ("busy", Some("Claude Local"))
        );
    }

    #[test]
    fn health_says_why_the_edge_is_not_ready() {
        let full = json!({
            "ready": false,
            "upstream": { "reachable": true },
            "capacity": { "model": "gemma", "available": false, "reason": "insufficient_physical_memory" },
            "deployment": { "environment": "canary" }
        });
        let health = build(None, Some(&full), None, &no_names).health.unwrap();
        assert_eq!(
            health,
            HealthView {
                environment: Some("canary".into()),
                ready: false,
                upstream_ready: true,
                capacity_ok: false,
                capacity_reason: Some("insufficient_physical_memory".into()),
            }
        );
        // um edge antigo sem esses campos conta como pronto, como antes
        let old = build(None, Some(&json!({ "gate": {} })), None, &no_names)
            .health
            .unwrap();
        assert!(old.ready && old.upstream_ready && old.capacity_ok);
        assert!(
            build(None, None, None, &no_names).health.is_none(),
            "desligado não tem saúde"
        );
    }

    #[test]
    fn the_app_name_wins_over_the_manifest_and_the_manifest_is_only_the_fallback() {
        let status = json!({
            "models": [
                { "id": "a", "display_name": "Qwen 4 35B-A3B | UD-IQ3_XXS | 512k context" },
                { "id": "b", "display_name": "Gemma 4 12B QAT | Q4_0 | 128k context" }
            ],
            "model_statuses": [{ "id": "a" }, { "id": "b" }]
        });
        let names = |id: &str| (id == "a").then(|| "Qwen 4 35B".to_owned());
        let view = build(None, Some(&status), None, &names);
        assert_eq!(view.models[0].name, "Qwen 4 35B", "o nome curto do app");
        assert_eq!(
            view.models[1].name, "Gemma 4 12B QAT",
            "sem nome do app, só o título do manifesto, sem quantização nem contexto"
        );
        assert_eq!(view.models[0].quantization.as_deref(), Some("UD-IQ3_XXS"));
        assert_eq!(view.models[0].max_context.as_deref(), Some("512k"));
    }

    #[test]
    fn variants_with_the_same_name_get_a_short_suffix() {
        let status = json!({
            "models": [
                { "id": "q-iq3", "display_name": "Qwen 4 35B-A3B | UD-IQ3_XXS | 512k context" },
                { "id": "q-iq1", "display_name": "Qwen 4 35B-A3B | UD-IQ1_M | 1024k context" },
                { "id": "g", "display_name": "Gemma 4 12B" }
            ],
            "model_statuses": [{ "id": "q-iq3" }, { "id": "q-iq1" }, { "id": "g" }]
        });
        let names = |id: &str| id.starts_with("q-").then(|| "Qwen 4 35B".to_owned());
        let view = build(None, Some(&status), None, &names);
        let shown: Vec<&str> = view.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(
            shown,
            ["Qwen 4 35B · IQ3", "Qwen 4 35B · IQ1", "Gemma 4 12B"]
        );
        assert_eq!(short_quantization("Q4_K_M"), "Q4");
    }

    /// O menu de modelos mostrava o nome inteiro do servidor (10/12): o nome curto é um só, no menu
    /// e nas telas do servidor, também quando o app passa o nome inteiro.
    #[test]
    fn the_menu_and_the_server_views_share_the_short_name() {
        let full = [
            ("q-iq3", Some("Qwen 4 35B-A3B | UD-IQ3_XXS | 512k context")),
            ("q-iq1", Some("Qwen 4 35B-A3B | UD-IQ1_M | 512k context")),
            ("g", Some("Gemma 4 12B QAT | UD-Q4_K_XL | 256k context")),
            ("u", Some("  ")),
            ("sem-nome", None),
        ];
        let menu = short_names(&full);
        assert_eq!(
            menu,
            [
                "Qwen 4 35B-A3B · IQ3",
                "Qwen 4 35B-A3B · IQ1",
                "Gemma 4 12B QAT",
                "u",
                "sem-nome"
            ]
        );
        assert_eq!(short_name("Gemma 4 12B QAT"), "Gemma 4 12B QAT");

        // a tela do servidor com o nome do menu chega ao mesmo nome
        let status = json!({
            "models": [
                { "id": "q-iq3", "display_name": full[0].1 },
                { "id": "q-iq1", "display_name": full[1].1 },
                { "id": "g", "display_name": full[2].1 }
            ],
            "model_statuses": [{ "id": "q-iq3" }, { "id": "q-iq1" }, { "id": "g" }]
        });
        let names = |id: &str| {
            full.iter()
                .position(|(known, _)| *known == id)
                .map(|i| menu[i].clone())
        };
        let view = build(None, Some(&status), None, &names);
        let shown: Vec<&str> = view.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(shown, menu[..3]);
        // e com o nome inteiro do servidor no lugar do nome do app, também
        let raw = |id: &str| {
            full.iter()
                .find(|(known, _)| *known == id)
                .and_then(|(_, n)| n.map(str::to_owned))
        };
        let view = build(None, Some(&status), None, &raw);
        let shown: Vec<&str> = view.models.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(shown, menu[..3]);
    }
}
