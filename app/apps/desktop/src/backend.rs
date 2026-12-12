//! Contrato entre a interface e o backend real.
//!
//! Os tipos abaixo são o JSON que a UI (`ui/api.js`) troca com os comandos.
//! Há duas implementações: `DemoBackend` (dados de mentira, sem rede; `IA_SH_DEMO=1`) e
//! `real::RealBackend`, que liga `app-core` (configurações e árbitro), `edge-client`
//! (modelos e chat), `memory` (concessões) e `engines` (agente).

use std::sync::Arc;

use app_core::arbiter::Mode;
use app_core::model_prefs::ModelPrefsData;
use app_core::profiles::{
    ContextChoice, EffortLevel, ModeInfo, ModePrefs, ModelProfileInfo, SamplingFields, Thinking,
    resolve,
};
use async_trait::async_trait;
use serde::{Deserialize, Deserializer, Serialize};

pub use crate::attachments::{Attachment, AttachmentView};
use serde_json::{Map, Value};

/// Quanto o agente pode fazer sem perguntar: `ask`, `edits`, `plan` ou `full` no JSON (decisão do
/// dono, 04/12). O padrão é perguntar. O tipo mora no crate dos motores, que sabe o que cada um
/// entende por cada modo; as concessões de memória são pedidas em qualquer modo.
pub use engines::PermissionMode;

/// Configurações do usuário (as mesmas da tela de configurações).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Apelido mostrado na barra lateral.
    pub nickname: String,
    /// Nome completo (opcional, pode ficar vazio).
    pub full_name: String,
    /// Tecla de envio das mensagens.
    pub send_shortcut: SendShortcut,
    /// Desativa animações.
    pub reduce_motion: bool,
    /// Id do modelo do chat (veja [`ModelInfo::id`]).
    pub model: String,
    /// Id do modelo do agente (vazio = nenhum escolhido).
    #[serde(default)]
    pub agent_model: String,
    /// Id do motor do agente: `opencode`, `claude` ou `codex`.
    pub engine: String,
    /// Esforço de raciocínio global (legado): a interface não o usa mais, o esforço agora é por
    /// modelo e por modo (`model_prefs_*`). Fica para a interface antiga não quebrar.
    #[serde(default = "default_effort")]
    pub effort: Effort,
    /// Libera os níveis de esforço que o servidor marca como experimentais (padrão: desligado).
    #[serde(default)]
    pub experimental_effort: bool,
    /// Pasta em que o agente trabalha (vazio = não definida; o modo agente exige uma).
    #[serde(default)]
    pub agent_workdir: String,
    /// O Claude importa as skills e os hooks do usuário para a pasta do app (padrão: ligado).
    #[serde(default = "default_true")]
    pub claude_load_user_config: bool,
    /// Modo de permissão do agente (padrão: perguntar). Cada mensagem pode pedir outro só para ela.
    #[serde(default)]
    pub agent_permission_mode: PermissionMode,
    /// Ao abrir, o app sobe o servidor se ele estiver parado (padrão: ligado).
    #[serde(default = "default_true")]
    pub start_server: bool,
    /// O chat recebe o "Sobre você" no começo de cada conversa (padrão: ligado). O agente não é
    /// afetado: ele só lê a memória com a permissão de cada leitura.
    #[serde(default = "default_true")]
    pub personalize_chat: bool,
}

/// Um item do diagnóstico (Configurações → Modelos e agentes).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticItem {
    pub id: String,
    pub label: String,
    pub ok: bool,
    /// O que foi encontrado ou o que falta, numa frase.
    pub detail: String,
    /// Só o modo agente precisa dele (sem ele, o chat funciona).
    pub agent_only: bool,
    /// O conserto que a interface oferece, quando há um.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<DiagnosticFix>,
    /// Só no item dos motores: os que não rodam ("OpenCode", "Claude", "Codex"), que o submenu
    /// Motor desativa. Um motor só em outra versão ainda roda e não entra.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
}

/// O conserto de um item do diagnóstico.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum DiagnosticFix {
    /// Escolher a pasta padrão do agente.
    PickWorkdir,
    /// Instalar os motores do agente nas versões presas: o app roda o `npm ci`.
    InstallEngines,
}

fn default_true() -> bool {
    true
}

fn default_effort() -> Effort {
    Effort::Medium
}

/// Tecla que envia a mensagem.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SendShortcut {
    /// Enter envia; Shift + Enter quebra a linha.
    Enter,
    /// Ctrl + Enter envia.
    CtrlEnter,
}

/// Esforço de raciocínio do modelo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Effort {
    /// Baixo.
    Low,
    /// Médio.
    Medium,
    /// Alto.
    High,
}

/// Um modelo disponível no servidor local.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    /// Identificador estável enviado ao servidor.
    pub id: String,
    /// Nome exibido.
    pub name: String,
    /// Frase curta exibida sob o nome.
    pub description: String,
    /// Se o modelo serve ao modo agente (atalho para `role` ser agente ou ambos).
    pub agent_capable: bool,
    /// Papel do modelo no catálogo `modelos.toml`: `chat`, `agent` ou `both`.
    pub role: String,
    /// O modelo lê imagens: o + do compositor só envia anexos para ele.
    pub vision: bool,
    /// O modelo usa ferramentas (`function_calling`): sem isso, a pesquisa na web e as
    /// ferramentas do Llama Chat ficam de fora do pedido.
    pub tools: bool,
    /// Degraus de contexto, raciocínio e padrões por modo (o bloco `cia`, já resolvido).
    pub profile: ProfileView,
}

/// Perfil do modelo para a interface: o que o servidor declara, sem as escolhas do usuário.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileView {
    /// O servidor não mandou `cia`: um degrau só, sem padrões nem raciocínio configurável.
    pub fixed: bool,
    /// Degraus de contexto, do menor para o maior.
    pub tiers: Vec<TierView>,
    /// Nome do degrau que o modo automático usa como teto.
    pub auto_ceiling: String,
    /// O raciocínio foi qualificado para este modelo.
    pub reasoning_qualified: bool,
    /// O raciocínio pode ser ligado e desligado.
    pub thinking_toggle: bool,
    /// Padrões por modo.
    pub modes: ModesView,
}

/// Um degrau de contexto.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TierView {
    /// Nome no contrato (`32k`, `1024k`).
    pub name: String,
    /// Nome mostrado (`1024k` vira `1M`).
    pub label: String,
    /// Janela em tokens.
    pub tokens: u32,
    /// Só vale quando pedido pelo nome.
    pub experimental: bool,
    /// Cabe agora, pela admissão do servidor.
    pub admissible: bool,
}

/// Padrões dos dois modos; `None` quando o modelo não atende o modo (ou o papel o exclui).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ModesView {
    /// Modo chat.
    pub chat: Option<ModeView>,
    /// Modo agente.
    pub agent: Option<ModeView>,
}

/// Padrões do servidor para um modo.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeView {
    /// `on` ou `off`.
    pub thinking: String,
    /// Esforço: padrão, níveis livres e experimentais.
    pub effort: EffortView,
    /// Amostragem com o raciocínio ligado (campos ausentes ficam de fora).
    pub sampling: SamplingView,
    /// Amostragem com o raciocínio desligado.
    pub sampling_when_thinking_off: SamplingView,
    /// Saída máxima padrão.
    pub max_tokens: Option<u32>,
}

/// Níveis de esforço de um modo.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EffortView {
    /// Nível padrão.
    pub default: Option<String>,
    /// Níveis que qualquer um escolhe.
    pub selectable: Vec<String>,
    /// Níveis que só valem com o interruptor de esforço experimental.
    pub experimental: Vec<String>,
}

/// Campos de amostragem; os ausentes não saem no JSON.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SamplingView {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub temperature: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_p: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub top_k: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_p: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence_penalty: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_penalty: Option<f64>,
}

impl From<&SamplingFields> for SamplingView {
    fn from(s: &SamplingFields) -> Self {
        Self {
            temperature: s.temperature,
            top_p: s.top_p,
            top_k: s.top_k,
            min_p: s.min_p,
            presence_penalty: s.presence_penalty,
            repeat_penalty: s.repeat_penalty,
        }
    }
}

/// Rótulo de um degrau: `1024k` vira `1M`; os outros ficam como estão.
fn tier_label(name: &str) -> String {
    match name.strip_suffix('k').and_then(|n| n.parse::<u32>().ok()) {
        Some(n) if n >= 1024 && n % 1024 == 0 => format!("{}M", n / 1024),
        _ => name.to_owned(),
    }
}

impl ProfileView {
    /// Mostra o perfil do `app-core`. Um modo que o papel do modelo exclui (`allows_*` falso)
    /// também vira `None`.
    pub fn new(info: &ModelProfileInfo, allows_chat: bool, allows_agent: bool) -> Self {
        let ids = |levels: &[EffortLevel]| levels.iter().map(|l| l.id().to_owned()).collect();
        let mode = |m: Option<&ModeInfo>, allowed: bool| {
            m.filter(|_| allowed).map(|m| ModeView {
                thinking: m.thinking.id().to_owned(),
                effort: EffortView {
                    default: m.effort.default.map(|l| l.id().to_owned()),
                    selectable: ids(&m.effort.selectable),
                    experimental: ids(&m.effort.experimental),
                },
                sampling: SamplingView::from(&m.sampling),
                sampling_when_thinking_off: SamplingView::from(&m.sampling_when_thinking_off),
                max_tokens: m.max_tokens,
            })
        };
        Self {
            fixed: info.fixed,
            tiers: info
                .tiers
                .iter()
                .map(|t| TierView {
                    name: t.name.clone(),
                    label: tier_label(&t.name),
                    tokens: t.tokens,
                    experimental: t.experimental,
                    admissible: t.admissible,
                })
                .collect(),
            auto_ceiling: info.auto_ceiling.clone(),
            reasoning_qualified: info.reasoning_qualified,
            thinking_toggle: info.thinking_toggle,
            modes: ModesView {
                chat: mode(info.chat.as_ref(), allows_chat),
                agent: mode(info.agent.as_ref(), allows_agent),
            },
        }
    }
}

/// Escolhas do usuário para um modelo num modo (`null` = o padrão do servidor).
///
/// A leitura é tolerante: um campo de tipo errado não derruba o comando, só é descartado (o
/// motivo fica em `dropped`, que vira aviso na resposta de `model_prefs_save`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Prefs {
    /// `auto` ou o nome de um degrau (`128k`).
    pub context: Option<String>,
    /// `on` ou `off`.
    pub thinking: Option<String>,
    /// `low`, `medium`, `high`, `xhigh` ou `max`.
    pub effort: Option<String>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub top_k: Option<u32>,
    pub min_p: Option<f64>,
    pub presence_penalty: Option<f64>,
    pub repeat_penalty: Option<f64>,
    pub max_tokens: Option<u32>,
    /// Campos que a leitura já descartou (tipo errado); nunca vai no JSON.
    #[serde(skip_serializing)]
    pub dropped: Vec<String>,
}

impl<'de> Deserialize<'de> for Prefs {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(d)?;
        let empty = Map::new();
        let map = value.as_object().unwrap_or(&empty);
        let field = |key: &str| map.get(key).filter(|v| !v.is_null());
        let mut dropped = Vec::new();
        let mut text = |key: &str| match field(key) {
            None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(other) => {
                dropped.push(format!("{key} = {other} não é um texto e foi descartado."));
                None
            }
        };
        let (context, thinking, effort) = (text("context"), text("thinking"), text("effort"));
        let mut number = |key: &str| match field(key) {
            None => None,
            Some(v) => match v.as_f64() {
                Some(x) if x.is_finite() => Some(x),
                _ => {
                    dropped.push(format!("{key} = {v} não é um número e foi descartado."));
                    None
                }
            },
        };
        let temperature = number("temperature");
        let top_p = number("topP");
        let min_p = number("minP");
        let presence_penalty = number("presencePenalty");
        let repeat_penalty = number("repeatPenalty");
        let (top_k, max_tokens) = (number("topK"), number("maxTokens"));
        let mut whole = |key: &str, v: Option<f64>| {
            v.and_then(|x| {
                let ok = x.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&x);
                if !ok {
                    dropped.push(format!(
                        "{key} = {x} não é um inteiro válido e foi descartado."
                    ));
                }
                ok.then_some(x as u32)
            })
        };
        let (top_k, max_tokens) = (whole("topK", top_k), whole("maxTokens", max_tokens));
        Ok(Prefs {
            context,
            thinking,
            effort,
            temperature,
            top_p,
            top_k,
            min_p,
            presence_penalty,
            repeat_penalty,
            max_tokens,
            dropped,
        })
    }
}

impl Prefs {
    /// Mostra as escolhas do `app-core`.
    pub fn from_core(p: &ModePrefs) -> Self {
        Self {
            context: p.context.as_ref().map(|c| c.header_value().to_owned()),
            thinking: p.thinking.map(|t| t.id().to_owned()),
            effort: p.effort.map(|e| e.id().to_owned()),
            temperature: p.sampling.temperature,
            top_p: p.sampling.top_p,
            top_k: p.sampling.top_k,
            min_p: p.sampling.min_p,
            presence_penalty: p.sampling.presence_penalty,
            repeat_penalty: p.sampling.repeat_penalty,
            max_tokens: p.sampling.max_tokens,
            dropped: Vec::new(),
        }
    }

    /// Converte para o `app-core`, descartando (com aviso) o que não é válido. `scope` nomeia o
    /// modo nas mensagens.
    pub fn to_core(&self, scope: &str, warnings: &mut Vec<String>) -> ModePrefs {
        let mut bad = |key: &str, value: &str, why: &str| {
            warnings.push(format!(
                "{scope}.{key} = \"{value}\" {why} e foi descartado."
            ));
        };
        let context = self.context.as_deref().and_then(|t| {
            let parsed = ContextChoice::parse(t);
            if parsed.is_none() {
                bad("context", t, "não é \"auto\" nem um degrau como \"128k\"");
            }
            parsed
        });
        let thinking = self.thinking.as_deref().and_then(|t| {
            let parsed = Thinking::parse(t);
            if parsed.is_none() {
                bad("thinking", t, "não é \"on\" nem \"off\"");
            }
            parsed
        });
        let effort = self.effort.as_deref().and_then(|t| {
            let parsed = EffortLevel::parse(t);
            if parsed.is_none() {
                bad("effort", t, "não é um nível de esforço conhecido");
            }
            parsed
        });
        let mut sampling = SamplingFields {
            temperature: self.temperature,
            top_p: self.top_p,
            top_k: self.top_k,
            min_p: self.min_p,
            presence_penalty: self.presence_penalty,
            repeat_penalty: self.repeat_penalty,
            max_tokens: self.max_tokens,
        };
        sampling.sanitize(scope, warnings);
        ModePrefs {
            context,
            thinking,
            effort,
            sampling,
        }
    }
}

/// As escolhas de um modelo nos dois modos.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct PrefsView {
    pub chat: Prefs,
    pub agent: Prefs,
}

impl PrefsView {
    /// As escolhas guardadas para `model`.
    pub fn of(data: &ModelPrefsData, model: &str) -> Self {
        Self {
            chat: Prefs::from_core(&data.get(model, Mode::Chat)),
            agent: Prefs::from_core(&data.get(model, Mode::Agent)),
        }
    }
}

/// Resposta de `model_prefs_save` e `model_prefs_reset`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PrefsSaved {
    /// As escolhas guardadas, nos dois modos.
    pub prefs: PrefsView,
    /// O que foi descartado ou não vale agora, em português.
    pub warnings: Vec<String>,
}

/// Valida `prefs` contra o modelo (se ele é conhecido) e as guarda em `data`; `None` apaga as
/// escolhas do modo. Nunca falha por um campo ruim: o campo é descartado e vira aviso. Um nível
/// de esforço que hoje não vale (experimental com o interruptor desligado) é guardado, com
/// aviso. Devolve os avisos.
pub fn apply_prefs(
    data: &mut ModelPrefsData,
    model: &str,
    mode: RunMode,
    prefs: Option<&Prefs>,
    info: Option<&ModelProfileInfo>,
    experimental_effort: bool,
) -> Vec<String> {
    let core_mode = mode.core();
    let mut warnings = Vec::new();
    let Some(prefs) = prefs else {
        data.set(model, core_mode, ModePrefs::default());
        return warnings;
    };
    warnings.extend(prefs.dropped.iter().map(|w| format!("{}.{w}", mode.id())));
    let mut core = prefs.to_core(mode.id(), &mut warnings);
    if let Some(info) = info {
        if let Some(ContextChoice::Tier(name)) = &core.context
            && !info.tiers.is_empty()
            && info.tier(name).is_none()
        {
            warnings.push(format!(
                "{}.context = \"{name}\" não existe neste modelo e foi descartado.",
                mode.id()
            ));
            core.context = None;
        }
        warnings.extend(resolve(info, &core, core_mode, experimental_effort).warnings);
    }
    warnings.dedup();
    data.set(model, core_mode, core);
    warnings
}

/// Modo de uso do servidor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RunMode {
    /// Conversa simples.
    Chat,
    /// Agente via ACP.
    Agent,
}

impl RunMode {
    /// O mesmo modo no `app-core`.
    pub fn core(self) -> Mode {
        match self {
            Self::Chat => Mode::Chat,
            Self::Agent => Mode::Agent,
        }
    }

    /// `chat` ou `agent`, como no contrato.
    pub fn id(self) -> &'static str {
        self.core().id()
    }
}

/// Quem escreveu uma mensagem do histórico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HistoryRole {
    /// O usuário.
    User,
    /// O modelo.
    Assistant,
}

/// Uma mensagem anterior da conversa.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryMessage {
    /// Quem escreveu.
    pub role: HistoryRole,
    /// Texto.
    pub content: String,
    /// Fotos e vídeos da fala (modo chat).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<Attachment>,
}

/// Uma conversa guardada, sem as mensagens (a barra lateral lista estas). Os tempos são em
/// milissegundos Unix.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationSummary {
    /// Identificador (gerado pela interface).
    pub id: String,
    /// Título (o começo da primeira mensagem, até o dono renomear).
    pub title: String,
    /// Chat ou agente: o modo em que a conversa começou e continua.
    pub mode: RunMode,
    /// Motor do agente (só no modo agente).
    pub engine: Option<String>,
    /// Id do modelo com que a conversa começou.
    pub model: Option<String>,
    /// Projeto (da memória) a que a conversa pertence.
    pub project_id: Option<i64>,
    /// Criação.
    pub created_at: i64,
    /// Última mensagem.
    pub updated_at: i64,
}

/// Uma mensagem guardada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConversationMessage {
    /// Quem escreveu.
    pub role: HistoryRole,
    /// Texto.
    pub content: String,
    /// Momento da gravação (milissegundos Unix).
    pub created_at: i64,
    /// Miniaturas das fotos e dos vídeos anexados.
    pub attachments: Vec<AttachmentView>,
}

/// Uma conversa guardada com as mensagens em ordem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ConversationDetail {
    /// A conversa.
    pub conversation: ConversationSummary,
    /// As mensagens, da mais antiga para a mais nova.
    pub messages: Vec<ConversationMessage>,
}

/// Pedido de uma mensagem (chat ou agente).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatRequest {
    /// Id único da rodada, gerado pela UI; serve para cancelar.
    pub run_id: String,
    /// Chat ou agente.
    pub mode: RunMode,
    /// Conversa à qual a mensagem pertence.
    pub conversation_id: String,
    /// Id do modelo.
    pub model: String,
    /// Id do motor do agente (só no modo agente). O esforço de raciocínio não vem aqui: vale o
    /// das preferências salvas do modelo.
    pub engine: Option<String>,
    /// Texto do usuário. Pode ficar vazio quando há anexos.
    pub text: String,
    /// Fotos e vídeos (só no modo chat, e só para um modelo que lê imagens).
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    /// Projeto em que a conversa nasce. Só vale na primeira mensagem; depois, a conversa muda de
    /// projeto por `conversation_move`. O projeto não entra no prompt: um agente só lê a memória
    /// com a concessão do dono.
    #[serde(default)]
    pub project_id: Option<i64>,
    /// Degrau só desta mensagem ("Tentar com 512k" depois de uma recusa por memória); `None` usa
    /// a escolha guardada do modelo.
    #[serde(default)]
    pub context: Option<String>,
    /// Modo de permissão só desta mensagem (modo agente); `None` usa o das configurações.
    #[serde(default)]
    pub permission_mode: Option<PermissionMode>,
    /// Repete a última mensagem do usuário, que ficou guardada sem resposta (depois de uma
    /// recusa): ela não é gravada de novo.
    #[serde(default)]
    pub retry: bool,
    // Não há campo de histórico: o backend monta o histórico pelo banco das conversas, e um
    // `history` que a interface mande cai aqui, na desserialização.
}

/// Evento de uma rodada, enviado à UI pelo `Channel`.
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum ChatEvent {
    /// A rodada espera na fila do modo (posição a partir de 1).
    Queued {
        /// Posição na fila.
        position: u32,
    },
    /// A rodada começou.
    Started,
    /// Pedaço de texto da resposta.
    Delta {
        /// Texto a acrescentar.
        text: String,
    },
    /// Pedaço do raciocínio do modelo (mostrado à parte, recolhido).
    Reasoning {
        /// Texto a acrescentar.
        text: String,
    },
    /// O que o servidor faz com o pedido enquanto não aparece texto novo (a mesma leitura do
    /// painel do servidor): a interface mostra isso no lugar dos três pontos.
    #[serde(rename_all = "camelCase")]
    Status {
        /// `loading` (carregando o modelo), `reading` (lendo o contexto), `thinking` (gerando
        /// sem texto visível), `waiting` (o servidor atende outro programa) ou `none` (some).
        phase: String,
        /// Fração da carga do modelo, de 0 a 1, quando o monitor mede.
        progress: Option<f64>,
        /// Segundos nesta fase.
        seconds: u64,
        /// Tokens gerados sem texto visível.
        tokens: Option<u32>,
        /// Quem o servidor atende, quando não é o app (`claude-local`, `eigent`).
        client: Option<String>,
    },
    /// O contexto que atendeu a rodada (só no chat, quando o servidor informa).
    Context {
        /// Degrau que atendeu (`64k`).
        tier: Option<String>,
        /// Tokens desse degrau.
        window: Option<u32>,
        /// `none`, `cold`, `switch`, `grow` ou `retry-grow`.
        event: Option<String>,
    },
    /// Velocidade e contexto lidos do edge durante uma rodada de agente (os motores ACP não os
    /// informam). Campos ausentes mantêm o valor anterior na interface.
    #[serde(rename_all = "camelCase")]
    Metrics {
        /// Velocidade da geração agora (ou da última chamada do motor).
        tokens_per_second: Option<f64>,
        /// Tokens no contexto: prompt mais saída da última chamada do motor.
        context_tokens: Option<u32>,
        /// Janela do degrau em uso.
        window: Option<u32>,
    },
    /// Contagem de tokens da resposta.
    #[serde(rename_all = "camelCase")]
    Usage {
        /// Tokens do prompt.
        prompt_tokens: u32,
        /// Tokens gerados.
        completion_tokens: u32,
    },
    /// Uma ferramenta do agente começou, avançou ou terminou (junte pelo `id`).
    Tool(ToolEvent),
    /// Aviso que não interrompe a rodada.
    Notice {
        /// Mensagem para o usuário.
        message: String,
    },
    /// O agente pede permissão para agir; responda com `permission_answer`.
    PermissionRequest(PermissionRequest),
    /// Pedem trechos da memória pessoal; responda com `memory_grant_answer`.
    MemoryGrantRequest(MemoryGrantRequest),
    /// A rodada terminou.
    Done {
        /// Como terminou.
        reason: DoneReason,
    },
    /// A rodada falhou.
    Error {
        /// Mensagem para o usuário.
        message: String,
        /// O texto que a resposta já mostrou era o próprio erro (o envelope do edge que o Codex
        /// devolve como resposta): a interface o troca pela mensagem.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        retract: bool,
        /// O modelo não cabe agora (a recusa por memória do edge): a interface mostra o texto do
        /// edge e oferece o degrau que cabe.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        refusal: Option<Refusal>,
    },
}

/// Uma recusa por memória: o modelo e o maior degrau dele que cabe agora, quando é outro.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    pub model: String,
    pub fits: Option<String>,
}

/// Andamento de uma ferramenta do agente. Campos ausentes mantêm o valor anterior.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolEvent {
    /// Identificador da chamada.
    pub id: String,
    /// Título (por exemplo, o comando).
    pub title: Option<String>,
    /// Tipo (`read`, `edit`, `execute`, ...).
    pub kind: Option<String>,
    /// Situação atual.
    pub status: Option<ToolStatus>,
    /// Texto de detalhe (saída ou diferença), já limitado.
    pub detail: Option<String>,
}

/// Situação de uma ferramenta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolStatus {
    /// Ainda não começou (aguarda permissão, por exemplo).
    Pending,
    /// Em execução.
    Running,
    /// Terminou bem.
    Complete,
    /// Falhou.
    Failed,
}

/// Motivo do fim de uma rodada.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum DoneReason {
    /// Terminou normalmente.
    Completed,
    /// Interrompida pelo usuário.
    Cancelled,
}

/// Pedido de permissão do agente (texto já pronto para exibir).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionRequest {
    /// Id do pedido, devolvido em [`PermissionAnswer`].
    pub id: String,
    /// Pergunta exibida.
    pub title: String,
    /// Comando ou ação proposta.
    pub command: String,
    /// Explicação curta do efeito.
    pub description: String,
    /// Quem pede: motor, modelo e projeto.
    pub who: String,
    /// Segundos até o pedido ser negado sem resposta (o prazo que decide de fato).
    pub timeout_secs: u64,
}

/// Decisão do usuário sobre uma permissão.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PermissionDecision {
    /// Permitir só desta vez.
    Once,
    /// Permitir esta ação até fechar a sessão.
    Session,
    /// Negar.
    Deny,
}

/// Resposta a um [`PermissionRequest`].
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionAnswer {
    /// Id do pedido.
    pub request_id: String,
    /// Decisão do usuário.
    pub decision: PermissionDecision,
}

/// Trecho da memória pessoal que pode ser liberado.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemoryScope {
    /// Perfil e preferências.
    Profile,
    /// Projetos.
    Projects,
    /// Ideias e aprendizados.
    Memories,
}

/// Pedido de acesso à memória pessoal.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGrantRequest {
    /// Id do pedido, devolvido em [`MemoryGrantAnswer`].
    pub id: String,
    /// Trechos pedidos (a UI os deixa pré-selecionados).
    pub scopes: Vec<MemoryScope>,
    /// Por que o acesso foi pedido.
    pub reason: String,
    /// Segundos até o pedido ser negado sem resposta (o prazo do corretor).
    pub timeout_secs: u64,
}

/// Resposta a um pedido de memória.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryGrantAnswer {
    /// Id do pedido respondido.
    pub request_id: String,
    /// Trechos liberados; vazio significa negado.
    pub scopes: Vec<MemoryScope>,
}

/// Uma memória como a tela a mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryNote {
    /// Identificador.
    pub id: i64,
    /// Projeto a que pertence, se houver.
    pub project_id: Option<i64>,
    /// Título.
    pub title: String,
    /// Texto.
    pub body: String,
    /// Etiquetas, separadas por espaço.
    pub tags: String,
    /// Criação (UTC, ISO 8601).
    pub created_at: String,
    /// Última alteração (UTC, ISO 8601).
    pub updated_at: String,
}

/// Memória a criar (sem `id`) ou a substituir (com `id`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryDraft {
    /// Memória a editar; `None` cria uma nova.
    #[serde(default)]
    pub id: Option<i64>,
    /// Projeto a que pertence, se houver.
    #[serde(default)]
    pub project_id: Option<i64>,
    /// Título (obrigatório).
    pub title: String,
    /// Texto.
    #[serde(default)]
    pub body: String,
    /// Etiquetas, separadas por espaço.
    #[serde(default)]
    pub tags: String,
}

/// Um projeto como a tela o mostra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectNote {
    /// Identificador.
    pub id: i64,
    /// Nome.
    pub name: String,
    /// Resumo.
    pub summary: String,
    /// Última alteração (UTC, ISO 8601).
    pub updated_at: String,
}

/// Projeto a criar (sem `id`) ou a substituir (com `id`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectDraft {
    /// Projeto a editar; `None` cria um novo.
    #[serde(default)]
    pub id: Option<i64>,
    /// Nome (obrigatório).
    pub name: String,
    /// Resumo.
    #[serde(default)]
    pub summary: String,
}

/// Um fato do perfil (chave e valor).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFact {
    /// Chave (por exemplo `nome`).
    pub key: String,
    /// Valor.
    pub value: String,
}

/// Uma linha da auditoria das leituras da memória. A tela só lê; nada aqui se grava de volta.
///
/// Não leva o id da sessão do motor nem o token da ponte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditItem {
    /// Identificador da linha.
    pub id: i64,
    /// Momento (UTC, ISO 8601).
    pub at: String,
    /// Quem pediu (motor e modelo).
    pub subject: String,
    /// Trecho pedido: `profile`, `projects` ou `memories` (pedidos inválidos também aparecem).
    pub scope: String,
    /// Ferramenta pedida.
    pub action: String,
    /// Consulta feita pelo agente.
    pub query: String,
    /// O que foi entregue: ids de memórias e projetos ou chaves do perfil.
    pub result_ids: Vec<String>,
    /// Decisão (`allow_once`, `allow_session`, `deny`, `deny_timeout`...).
    pub decision: String,
}

/// Limites da memória pessoal. Valem para o app inteiro: o que passa daqui o banco cortaria ao
/// ser lido pela ponte, e o que o app grava nunca deve ser lido pela metade.
pub mod limits {
    /// Caracteres do título de uma memória.
    pub const TITLE: usize = 200;
    /// Caracteres do texto de uma memória (o mesmo corte da leitura pela ponte).
    pub const BODY: usize = memory::MAX_BODY_CHARS;
    /// Caracteres das etiquetas.
    pub const TAGS: usize = 200;
    /// Caracteres do nome de um projeto.
    pub const PROJECT_NAME: usize = 120;
    /// Caracteres do resumo de um projeto (a leitura corta em 1000).
    pub const PROJECT_SUMMARY: usize = 1000;
    /// Caracteres da chave do perfil.
    pub const PROFILE_KEY: usize = 64;
    /// Caracteres do valor do perfil (a leitura corta em 2000).
    pub const PROFILE_VALUE: usize = 2000;
    /// Quantos fatos o perfil guarda (a leitura devolve até 200).
    pub const PROFILE_ENTRIES: usize = 200;
    /// Quantos projetos existem (a leitura devolve até 100).
    pub const PROJECTS: usize = 100;
    /// Quantas memórias existem.
    pub const MEMORIES: usize = 1000;
    /// Linhas da auditoria numa consulta, no máximo.
    pub const AUDIT_MAX: usize = 200;
    /// Linhas da auditoria quando a tela não diz quantas quer.
    pub const AUDIT_DEFAULT: usize = 50;
    /// Caracteres do título de uma conversa renomeada.
    pub const CONVERSATION_TITLE: usize = 100;
    /// Caracteres do título que nasce do começo da primeira mensagem.
    pub const TITLE_FROM_TEXT: usize = 60;
    /// Conversas numa listagem, no máximo.
    pub const CONVERSATIONS_MAX: usize = 200;
    /// Conversas na listagem quando a interface não diz quantas quer.
    pub const CONVERSATIONS_DEFAULT: usize = 50;
}

/// Tira os espaços das pontas e recusa texto longo demais ou com caractere de controle
/// (o texto de várias linhas pode ter quebras de linha e tabulação).
fn clean(label: &str, text: &str, max: usize, multiline: bool) -> Result<String, String> {
    let text = text.trim();
    if text
        .chars()
        .any(|c| c.is_control() && !(multiline && matches!(c, '\n' | '\r' | '\t')))
    {
        return Err(format!(
            "{label} tem caracteres que não podem ser gravados."
        ));
    }
    let n = text.chars().count();
    if n > max {
        return Err(format!(
            "{label} passa do limite de {max} caracteres ({n})."
        ));
    }
    Ok(text.to_owned())
}

fn required(label: &str, text: &str, max: usize) -> Result<String, String> {
    let text = clean(label, text, max, false)?;
    if text.is_empty() {
        return Err(format!("Preencha {}.", label.to_lowercase()));
    }
    Ok(text)
}

impl MemoryDraft {
    /// Confere e normaliza o que a tela mandou (a mesma regra no backend real e no de demonstração).
    pub fn checked(self) -> Result<Self, String> {
        Ok(Self {
            id: self.id,
            project_id: self.project_id,
            title: required("O título", &self.title, limits::TITLE)?,
            body: clean("O texto", &self.body, limits::BODY, true)?,
            // as etiquetas são separadas por espaço: quebras de linha viram espaço
            tags: clean("As etiquetas", &self.tags, limits::TAGS, true)?
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
        })
    }
}

impl ProjectDraft {
    /// Confere e normaliza o que a tela mandou.
    pub fn checked(self) -> Result<Self, String> {
        Ok(Self {
            id: self.id,
            name: required("O nome", &self.name, limits::PROJECT_NAME)?,
            summary: clean("O resumo", &self.summary, limits::PROJECT_SUMMARY, true)?,
        })
    }
}

impl ProfileFact {
    /// Confere e normaliza o que a tela mandou.
    pub fn checked(self) -> Result<Self, String> {
        Ok(Self {
            key: required("A chave", &self.key, limits::PROFILE_KEY)?,
            value: required("O valor", &self.value, limits::PROFILE_VALUE)?,
        })
    }
}

/// Quebra a coluna `result_ids` da auditoria (ids separados por vírgula) numa lista.
pub fn split_result_ids(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Quantas linhas da auditoria devolver.
pub fn audit_limit(asked: Option<usize>) -> usize {
    asked
        .unwrap_or(limits::AUDIT_DEFAULT)
        .clamp(1, limits::AUDIT_MAX)
}

/// Quantas conversas listar.
pub fn conversation_limit(asked: Option<usize>) -> usize {
    asked
        .unwrap_or(limits::CONVERSATIONS_DEFAULT)
        .clamp(1, limits::CONVERSATIONS_MAX)
}

/// Título de uma conversa nova: o começo do texto do usuário, em uma linha só e com até
/// [`limits::TITLE_FROM_TEXT`] caracteres (mais a reticência, se cortou).
pub fn title_from_text(text: &str) -> String {
    let flat = text
        .split_whitespace()
        .map(|word| word.chars().filter(|c| !c.is_control()).collect::<String>())
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if flat.is_empty() {
        return "Nova conversa".to_owned();
    }
    if flat.chars().count() <= limits::TITLE_FROM_TEXT {
        return flat;
    }
    let cut: String = flat.chars().take(limits::TITLE_FROM_TEXT).collect();
    format!("{}…", cut.trim_end())
}

/// Confere o título que o dono digitou ao renomear.
pub fn checked_title(raw: &str) -> Result<String, String> {
    required("O título", raw, limits::CONVERSATION_TITLE)
}

/// O Llama Chat, a interface do chat: o endereço dele ou por que não abriu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChatUiInfo {
    /// `http://127.0.0.1:<porta>`, quando está no ar.
    pub url: Option<String>,
    /// Por que não está, para a interface dizer e usar a personalizada.
    pub reason: Option<String>,
}

/// Quem segura o servidor agora.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Holder {
    /// Ninguém.
    Free,
    /// O modo chat.
    Chat,
    /// O modo agente.
    Agent,
}

/// Estado do árbitro de modos: um modo em uso deixa o outro indisponível.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeState {
    /// Quem segura o servidor.
    pub holder: Holder,
    /// O modo chat pode começar agora.
    pub chat_available: bool,
    /// O modo agente pode começar agora.
    pub agent_available: bool,
    /// Motivo da indisponibilidade, em português.
    pub reason: Option<String>,
    /// Posição do pedido do usuário na fila, se houver.
    pub queue_position: Option<u32>,
    /// O servidor local respondeu à última verificação.
    pub server_online: bool,
    /// O servidor está recarregando o modelo (por exemplo, ampliando o contexto).
    pub reloading: Option<Reloading>,
}

/// Recarga do modelo em andamento no servidor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reloading {
    /// Modelo que está carregando.
    pub model: String,
    /// Degrau que está sendo carregado.
    pub tier: Option<String>,
    /// `cold`, `switch`, `grow` ou `retry-grow`.
    pub reason: String,
}

/// Destino dos eventos de uma rodada. Devolve erro quando a UI já não escuta.
pub type EventSink = Arc<dyn Fn(ChatEvent) -> Result<(), String> + Send + Sync>;

/// Tudo o que a interface precisa do resto do programa.
///
/// Os erros viram texto exibido ao usuário, por isso são `String` em pt-BR.
#[async_trait]
pub trait Backend: Send + Sync + 'static {
    /// Lê as configurações.
    async fn settings_get(&self) -> Result<Settings, String>;
    /// Grava as configurações e devolve o valor gravado.
    async fn settings_save(&self, settings: Settings) -> Result<Settings, String>;
    /// Lista os modelos do servidor.
    async fn models_list(&self) -> Result<Vec<ModelInfo>, String>;
    /// Executa uma rodada, emitindo eventos em `sink`; retorna ao terminar.
    async fn chat_send(&self, req: ChatRequest, sink: EventSink) -> Result<(), String>;
    /// Interrompe a rodada `run_id` (sem erro se ela já terminou).
    async fn chat_cancel(&self, run_id: String) -> Result<(), String>;
    /// Estado atual do árbitro de modos.
    async fn mode_state(&self) -> Result<ModeState, String>;
    /// Registra a decisão do usuário sobre uma permissão do agente.
    async fn permission_answer(&self, answer: PermissionAnswer) -> Result<(), String>;
    /// Registra a decisão do usuário sobre o acesso à memória.
    async fn memory_grant_answer(&self, answer: MemoryGrantAnswer) -> Result<(), String>;
    /// As memórias, da mais recente para a mais antiga.
    async fn memory_list(&self) -> Result<Vec<MemoryNote>, String>;
    /// Cria (sem `id`) ou edita (com `id`) uma memória e devolve como ficou.
    async fn memory_save(&self, draft: MemoryDraft) -> Result<MemoryNote, String>;
    /// Apaga uma memória (sem erro se ela já não existe).
    async fn memory_delete(&self, id: i64) -> Result<(), String>;
    /// Os projetos, do mais recente para o mais antigo.
    async fn project_list(&self) -> Result<Vec<ProjectNote>, String>;
    /// Cria (sem `id`) ou edita (com `id`) um projeto e devolve como ficou.
    async fn project_save(&self, draft: ProjectDraft) -> Result<ProjectNote, String>;
    /// Apaga um projeto; as memórias e as conversas dele ficam sem projeto (sem erro se ele já
    /// não existe).
    async fn project_delete(&self, id: i64) -> Result<(), String>;
    /// O perfil, ordenado pela chave.
    async fn profile_get(&self) -> Result<Vec<ProfileFact>, String>;
    /// Cria ou substitui um fato do perfil e devolve como ficou.
    async fn profile_set(&self, fact: ProfileFact) -> Result<ProfileFact, String>;
    /// Apaga um fato do perfil (sem erro se ele já não existe).
    async fn profile_delete(&self, key: String) -> Result<(), String>;
    /// As leituras mais recentes da auditoria (só leitura), da mais nova para a mais antiga.
    /// `limit` vazio vale 50; o máximo é 200.
    async fn audit_recent(&self, limit: Option<usize>) -> Result<Vec<AuditItem>, String>;
    /// As conversas guardadas, da mais recente para a mais antiga; com `project_id`, só as
    /// daquele projeto. As cópias do Llama Chat (`llama-*`) não entram: `conversation_get` as lê.
    /// `limit` vazio vale 50; o máximo é 200.
    async fn conversation_list(
        &self,
        limit: Option<usize>,
        project_id: Option<i64>,
    ) -> Result<Vec<ConversationSummary>, String>;
    /// Põe a conversa num projeto, ou a tira dele (`None`), e devolve como ficou. Erro se a
    /// conversa ou o projeto não existem.
    async fn conversation_move(
        &self,
        id: String,
        project_id: Option<i64>,
    ) -> Result<ConversationSummary, String>;
    /// A pasta de trabalho do projeto, onde o agente das conversas dele trabalha (`None`: a das
    /// configurações). Erro se o projeto não existe.
    async fn project_workdir_get(&self, project_id: i64) -> Result<Option<String>, String>;
    /// Grava a pasta de trabalho do projeto, ou a apaga (`None`), e devolve como ficou. A pasta
    /// precisa existir. Erro se o projeto não existe.
    async fn project_workdir_set(
        &self,
        project_id: i64,
        workdir: Option<String>,
    ) -> Result<Option<String>, String>;
    /// Uma conversa com as mensagens. Erro se ela não existe.
    async fn conversation_get(&self, id: String) -> Result<ConversationDetail, String>;
    /// Troca o título e devolve como ficou. Erro se ela não existe.
    async fn conversation_rename(&self, id: String, title: String) -> Result<String, String>;
    /// Apaga a conversa e as mensagens e fecha a sessão de agente dela, se houver (sem erro se
    /// ela já não existe).
    async fn conversation_delete(&self, id: String) -> Result<(), String>;
    /// As escolhas guardadas do modelo, nos dois modos.
    async fn model_prefs_get(&self, model: String) -> Result<PrefsView, String>;
    /// Valida e guarda as escolhas do modelo num modo; devolve como ficaram e os avisos.
    async fn model_prefs_save(
        &self,
        model: String,
        mode: RunMode,
        prefs: Prefs,
    ) -> Result<PrefsSaved, String>;
    /// Apaga as escolhas do modelo num modo (volta aos padrões do servidor).
    async fn model_prefs_reset(&self, model: String, mode: RunMode) -> Result<PrefsSaved, String>;
    /// Estado do servidor e da máquina para o painel da direita. Nunca falha: servidor parado
    /// vira `online: false`.
    async fn server_snapshot(&self) -> Result<crate::server_view::ServerView, String>;
    /// A página completa do servidor: o painel, os dados como vieram e os endereços.
    async fn server_detail(&self) -> Result<crate::server_view::ServerDetail, String>;
    /// Faz uma ação no servidor local (as mesmas da bandeja) e só volta quando ela termina.
    /// Carregar, trocar, descarregar e encerrar esperam o app terminar a própria resposta.
    async fn server_action(
        &self,
        action: crate::server_control::ServerAction,
    ) -> Result<(), String>;
    /// O Claude Desktop como a bandeja do servidor o vê.
    async fn server_claude(&self) -> Result<crate::server_control::ClaudeView, String>;
    /// O diagnóstico: o que o app precisa no computador e o que falta, com o conserto.
    async fn diagnostics(&self) -> Result<Vec<DiagnosticItem>, String>;
    /// Instala os motores do agente (o OpenCode e os adaptadores do Claude e do Codex) nas
    /// versões presas, na pasta de ferramentas do app. Baixa do npm e pede o Node.js.
    async fn engines_install(&self) -> Result<(), String>;
    /// Como está a abertura com o Windows.
    async fn startup_get(&self) -> Result<crate::system::StartupState, String>;
    /// Liga ou desliga a abertura do app com o Windows (na bandeja). Ligada, a bandeja antiga
    /// do servidor deixa de abrir sozinha; desligada, volta como estava.
    async fn startup_set(&self, on: bool) -> Result<crate::system::StartupState, String>;
    /// Na abertura do app: sobe o servidor se a opção está ligada, ele está instalado e parado.
    /// Diz se mandou subir. Nenhum modelo carrega por isso.
    async fn startup_launch(&self) -> Result<bool, String> {
        Ok(false)
    }
    /// Avisos de inicialização (por exemplo, configuração inválida). Cada aviso sai uma vez só.
    async fn notices_take(&self) -> Result<Vec<String>, String> {
        Ok(Vec::new())
    }
    /// Onde está o Llama Chat (o chat padrão), ou por que ele não está disponível.
    async fn chat_ui(&self) -> Result<ChatUiInfo, String> {
        Ok(ChatUiInfo {
            url: None,
            reason: Some("O Llama Chat não roda na demonstração.".into()),
        })
    }
    /// Encerra o que ficou aberto (sessões de agente) ao fechar o app.
    async fn shutdown(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafts_are_trimmed_and_checked() {
        let m = MemoryDraft {
            title: "  Bolo ".into(),
            body: "  a\nb  ".into(),
            tags: " x \n y\tz ".into(),
            ..MemoryDraft::default()
        }
        .checked()
        .unwrap();
        assert_eq!(
            (m.title.as_str(), m.body.as_str(), m.tags.as_str()),
            ("Bolo", "a\nb", "x y z")
        );
        assert!(
            MemoryDraft::default().checked().is_err(),
            "título obrigatório"
        );
        let long = "é".repeat(limits::TITLE + 1);
        let err = MemoryDraft {
            title: long,
            ..MemoryDraft::default()
        }
        .checked()
        .unwrap_err();
        assert!(err.contains("200"), "{err}");
        assert!(ProjectDraft::default().checked().is_err());
        assert!(
            ProfileFact {
                key: "k".into(),
                value: String::new()
            }
            .checked()
            .is_err()
        );
        assert!(
            ProfileFact {
                key: "k\u{1b}".into(),
                value: "v".into()
            }
            .checked()
            .is_err()
        );
    }

    #[test]
    fn result_ids_become_a_list() {
        assert_eq!(split_result_ids("1, 2 ,,a_b"), ["1", "2", "a_b"]);
        assert!(split_result_ids("").is_empty());
        assert_eq!(split_result_ids("1,…"), ["1", "…"]);
    }

    #[test]
    fn titles_are_short_single_lines() {
        assert_eq!(title_from_text("  Olá,\n  mundo\t! "), "Olá, mundo !");
        assert_eq!(title_from_text(" \n "), "Nova conversa");
        let title = title_from_text(&"a".repeat(100));
        assert_eq!(title.chars().count(), limits::TITLE_FROM_TEXT + 1);
        assert!(title.ends_with('…'));
        assert_eq!(title_from_text(&"b".repeat(60)), "b".repeat(60));
        assert_eq!(checked_title("  x  ").unwrap(), "x");
        assert!(checked_title("  ").is_err());
        assert!(checked_title("a\u{1b}").is_err());
        assert!(checked_title(&"c".repeat(101)).is_err());
        assert_eq!(conversation_limit(None), 50);
        assert_eq!(conversation_limit(Some(0)), 1);
        assert_eq!(conversation_limit(Some(9999)), 200);
    }

    #[test]
    fn the_audit_limit_is_clamped() {
        assert_eq!(audit_limit(None), limits::AUDIT_DEFAULT);
        assert_eq!(audit_limit(Some(0)), 1);
        assert_eq!(audit_limit(Some(7)), 7);
        assert_eq!(audit_limit(Some(100_000)), limits::AUDIT_MAX);
    }
}
