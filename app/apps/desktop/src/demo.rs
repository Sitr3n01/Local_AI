//! Backend de demonstração: dados parecidos com os do protótipo, sem rede,
//! sem GPU e sem gravar nada em disco.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;

use app_core::model_prefs::ModelPrefsData;
use app_core::profiles::{
    EffortInfo, EffortLevel, ModeInfo, ModelProfileInfo, SamplingFields, Thinking, TierInfo,
};
use async_trait::async_trait;

use crate::backend::{
    AuditItem, Backend, ChatEvent, ChatRequest, ConversationDetail, ConversationMessage,
    ConversationSummary, DoneReason, Effort, EventSink, HistoryRole, Holder, MemoryDraft,
    MemoryGrantAnswer, MemoryGrantRequest, MemoryNote, MemoryScope, ModeState, ModelInfo,
    PermissionAnswer, PermissionMode, PermissionRequest, Prefs, PrefsSaved, PrefsView, ProfileFact,
    ProfileView, ProjectDraft, ProjectNote, RunMode, SendShortcut, Settings, apply_prefs,
    audit_limit, checked_title, conversation_limit, limits, title_from_text,
};

const CHAT_ANSWER: &str = "Esta é uma resposta de demonstração, enviada em pedaços como o servidor local faria. Na aplicação, o modelo escolhido responde aqui.";
const AGENT_ANSWER: &str = "Vou conferir a organização do projeto e validar os testes. Antes de executar um comando, peço a sua permissão.";

/// Snapshot de monitor de demonstração: a máquina do dono, com o Qwen 4 (IQ1_M) carregado e o
/// Qwen 4 IQ3_XXS sem RAM para entrar.
fn demo_monitor_snapshot() -> serde_json::Value {
    serde_json::json!({
        "edge": {
            "reachable": true,
            "status": {
                "ready": true, "active_model": "qwen-4-35b",
                "gate": { "active": 0, "queued": 0 },
                "capacity": { "model": "qwen-4-35b", "device_vram_gib": 15.9 },
                "models": [
                    { "id": "qwen-4-35b", "display_name": "Qwen 4 35B", "loaded_tier": "128k" },
                    { "id": "qwen-4-35b-iq3", "display_name": "Qwen 4 35B IQ3" }
                ],
                "model_statuses": [
                    { "id": "qwen-4-35b", "available": true, "active": true, "process_state": "running",
                      "reason": "model_already_running", "loaded_tier": "128k", "capacity": {} },
                    { "id": "qwen-4-35b-iq3", "available": false, "active": false, "process_state": "stopped",
                      "reason": "insufficient_physical_memory",
                      "capacity": { "required_vram_gib": 11.2, "device_vram_gib": 15.9, "reserve_vram_gib": 3.0,
                                    "required_physical_gib": 17.0, "physical_headroom_gib": 14.6,
                                    "reserve_physical_gib": 2.0, "reclaimable_physical_gib": 6.5,
                                    "required_commit_gib": 10.0, "commit_headroom_gib": 39.0,
                                    "reserve_commit_gib": 4.0 } }
                ]
            },
            "inference": { "live": [], "recent": [
                { "model": "qwen-4-35b", "prompt_tokens": 9120, "cached_tokens": 8800, "output_tokens": 412,
                  "decode_tokens_per_second": 31.4 }
            ] }
        },
        "activity": { "phase": "ready" },
        "machine": { "cpu_name": "AMD Ryzen 7 7700X", "cores": 8, "threads": 16 },
        "hardware": {
            "gpu_name": "AMD Radeon RX 9070 XT", "gpu_util": 4.0, "vram_total_mib": 16304.0,
            "vram_dedicated_mib": 8390.0, "vram_shared_mib": 610.0,
            "model_process": { "vram_dedicated_mib": 4900.0 }, "cpu_util": 6.0,
            "ram_total_bytes": 33_393_000_000.0_f64, "ram_used_bytes": 21_600_000_000.0_f64,
            "commit_limit_bytes": 67_750_000_000.0_f64, "commit_used_bytes": 47_200_000_000.0_f64,
            "disk_read_bytes_per_second": 120_000.0, "disk_write_bytes_per_second": 60_000.0,
            "gpu_temp_c": 52.0, "power_w": 34.0
        },
        "advisories": []
    })
}

/// Perfil de demonstração do Qwen 4: cinco degraus (o último experimental) e o cartão do modelo.
fn demo_qwen_profile() -> ModelProfileInfo {
    let tier = |name: &str, tokens: u32, experimental: bool| TierInfo {
        name: name.into(),
        tokens,
        max_output: Some(16384),
        compact: Some(tokens / 4 * 3),
        experimental,
        admissible: true,
    };
    let mode = |effort_default: EffortLevel| ModeInfo {
        thinking: Thinking::On,
        effort: EffortInfo {
            default: Some(effort_default),
            selectable: vec![EffortLevel::Low, EffortLevel::High],
            experimental: vec![EffortLevel::XHigh],
        },
        sampling: SamplingFields {
            temperature: Some(1.0),
            top_p: Some(0.95),
            top_k: Some(20),
            min_p: Some(0.0),
            presence_penalty: Some(0.0),
            repeat_penalty: Some(1.0),
            max_tokens: None,
        },
        sampling_when_thinking_off: SamplingFields {
            temperature: Some(0.7),
            top_p: Some(0.8),
            top_k: Some(20),
            presence_penalty: Some(1.5),
            ..SamplingFields::default()
        },
        max_tokens: Some(16384),
    };
    ModelProfileInfo {
        fixed: false,
        tiers: vec![
            tier("32k", 32768, false),
            tier("128k", 131072, false),
            tier("256k", 262144, false),
            tier("512k", 524_288, false),
            tier("1024k", 1_048_576, true),
        ],
        auto_ceiling: "256k".into(),
        reasoning_qualified: true,
        thinking_toggle: true,
        chat: Some(mode(EffortLevel::Low)),
        agent: Some(mode(EffortLevel::High)),
    }
}

/// O gpt-oss de demonstração não declara `cia`: um degrau fixo, o caso de um modelo sem perfil.
fn demo_fixed_profile() -> ModelProfileInfo {
    ModelProfileInfo::fixed(131072)
}

fn demo_profile(model: &str) -> Option<ModelProfileInfo> {
    match model {
        "qwen-4-35b" => Some(demo_qwen_profile()),
        "gpt-oss-20b" => Some(demo_fixed_profile()),
        _ => None,
    }
}

const DEMO_STAMP: &str = "2026-11-28T12:00:00.000Z";

/// A memória pessoal de mentira: perfil, projetos e memórias só em RAM, mais uma auditoria fixa.
struct DemoMemory {
    profile: Vec<ProfileFact>,
    projects: Vec<ProjectNote>,
    memories: Vec<MemoryNote>,
    next_id: i64,
}

impl DemoMemory {
    fn new() -> Self {
        let fact = |key: &str, value: &str| ProfileFact {
            key: key.into(),
            value: value.into(),
        };
        let project = |id, name: &str, summary: &str| ProjectNote {
            id,
            name: name.into(),
            summary: summary.into(),
            updated_at: DEMO_STAMP.into(),
        };
        let note = |id, project_id, title: &str, body: &str, tags: &str| MemoryNote {
            id,
            project_id,
            title: title.into(),
            body: body.into(),
            tags: tags.into(),
            created_at: DEMO_STAMP.into(),
            updated_at: DEMO_STAMP.into(),
        };
        Self {
            profile: vec![
                fact("cidade", "Recife"),
                fact("idioma", "Português do Brasil"),
                fact("trabalho", "Escreve software no tempo livre"),
            ],
            projects: vec![
                project(
                    2,
                    "Horta em casa",
                    "Canteiros na varanda, com ervas e temperos.",
                ),
                project(
                    1,
                    "Local_AI",
                    "App desktop para conversar com modelos locais e agentes.",
                ),
            ],
            memories: vec![
                note(
                    3,
                    Some(1),
                    "Decisão sobre a interface",
                    "A interface segue o visual Ahri: vidro e tons neutros.",
                    "interface decisão",
                ),
                note(
                    2,
                    Some(2),
                    "Mudas para comprar",
                    "Manjericão, hortelã e cebolinha.",
                    "horta lista",
                ),
                note(
                    1,
                    None,
                    "Receita de bolo",
                    "Bolo de limão com raspas e farinha integral.",
                    "cozinha",
                ),
            ],
            next_id: 4,
        }
    }

    fn take_id(&mut self) -> i64 {
        let id = self.next_id;
        self.next_id += 1;
        id
    }
}

fn demo_audit() -> Vec<AuditItem> {
    let row =
        |id, at: &str, scope: &str, action: &str, query: &str, ids: &[&str], decision: &str| {
            AuditItem {
                id,
                at: at.into(),
                subject: "opencode/qwen-4-35b".into(),
                scope: scope.into(),
                action: action.into(),
                query: query.into(),
                result_ids: ids.iter().map(|id| (*id).to_owned()).collect(),
                decision: decision.into(),
            }
        };
    vec![
        row(
            4,
            "2026-11-28T14:21:09.000Z",
            "profile",
            "perfil_ler",
            "",
            &["cidade", "idioma"],
            "allow_once",
        ),
        row(
            3,
            "2026-11-28T14:20:41.000Z",
            "projects",
            "projetos_listar",
            "",
            &[],
            "deny",
        ),
        row(
            2,
            "2026-11-28T14:02:17.000Z",
            "memories",
            "memoria_buscar",
            "bolo",
            &["1"],
            "allow_session",
        ),
        row(
            1,
            "2026-11-28T14:01:50.000Z",
            "memories",
            "memoria_buscar",
            "interface",
            &[],
            "deny_timeout",
        ),
    ]
}

/// Uma conversa de mentira, só em RAM.
struct DemoConversation {
    summary: ConversationSummary,
    messages: Vec<ConversationMessage>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// As conversas de exemplo, da mais recente para a mais antiga.
fn demo_conversations() -> Vec<DemoConversation> {
    let now = now_ms();
    let make = |n: i64, id: &str, title: &str, mode: RunMode, question: &str, answer: &str| {
        let at = now - n * 3_600_000;
        DemoConversation {
            summary: ConversationSummary {
                id: id.into(),
                title: title.into(),
                mode,
                engine: (mode == RunMode::Agent).then(|| "opencode".into()),
                model: Some("qwen-4-35b".into()),
                project_id: None,
                created_at: at,
                updated_at: at,
            },
            messages: vec![
                ConversationMessage {
                    role: HistoryRole::User,
                    content: question.into(),
                    created_at: at,
                    attachments: Vec::new(),
                },
                ConversationMessage {
                    role: HistoryRole::Assistant,
                    content: answer.into(),
                    created_at: at,
                    attachments: Vec::new(),
                },
            ],
        }
    };
    vec![
        make(
            1,
            "demo-interface",
            "Pensar a interface do projeto",
            RunMode::Chat,
            "Como podemos deixar a interface do projeto mais tranquila de usar?",
            "Podemos trazer a atmosfera do Ahri para este espaço e manter a conversa no centro da experiência.",
        ),
        make(
            2,
            "demo-referencias",
            "Organizar minhas referências",
            RunMode::Chat,
            "Me ajude a organizar minhas referências.",
            "Podemos reunir suas referências por assunto e registrar a ideia central de cada uma.",
        ),
        make(
            3,
            "demo-motores",
            "Comparar os motores de agente",
            RunMode::Agent,
            "Compare os motores de agente deste projeto.",
            "Vou conferir a organização do projeto e comparar a clareza das propostas e o controle sobre as ações.",
        ),
    ]
}

fn gone(what: &str) -> String {
    format!("{what} não existe mais.")
}

/// Agora em UTC, no formato do banco (`2026-11-28T14:21:09.000Z`).
fn now_stamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // dias desde 1970 -> data civil (algoritmo de Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// Backend de demonstração, com estado só em memória.
pub struct DemoBackend {
    settings: Mutex<Settings>,
    cancelled: Mutex<HashSet<String>>,
    memory: Mutex<DemoMemory>,
    conversations: Mutex<Vec<DemoConversation>>,
    prefs: Mutex<ModelPrefsData>,
    /// A pasta de trabalho de cada projeto (só em RAM).
    project_folders: Mutex<HashMap<i64, String>>,
    /// A abertura com o Windows, só em memória.
    startup: Mutex<crate::system::StartupState>,
    /// Os motores do agente já foram "instalados" (a demonstração só finge).
    engines_installed: std::sync::atomic::AtomicBool,
}

impl DemoBackend {
    fn write_prefs(
        &self,
        model: &str,
        mode: RunMode,
        prefs: Option<&Prefs>,
    ) -> Result<PrefsSaved, String> {
        let experimental = self
            .settings
            .lock()
            .map_err(|e| e.to_string())?
            .experimental_effort;
        let mut data = self.prefs.lock().map_err(|e| e.to_string())?;
        let info = demo_profile(model);
        let warnings = apply_prefs(&mut data, model, mode, prefs, info.as_ref(), experimental);
        Ok(PrefsSaved {
            prefs: PrefsView::of(&data, model),
            warnings,
        })
    }

    fn conversations(&self) -> Result<std::sync::MutexGuard<'_, Vec<DemoConversation>>, String> {
        self.conversations.lock().map_err(|e| e.to_string())
    }

    /// Guarda a fala do usuário (criando a conversa, se é nova) ou a resposta.
    fn record(&self, req: &ChatRequest, role: HistoryRole, content: &str) -> Result<(), String> {
        let attachments = if role == HistoryRole::User {
            req.attachments
                .iter()
                .map(crate::attachments::view)
                .collect()
        } else {
            Vec::new()
        };
        // só anexos, sem texto: o título vem do nome do primeiro
        let title = match attachments.first() {
            Some(first) if content.trim().is_empty() => title_from_text(&first.name),
            _ => title_from_text(content),
        };
        let mut all = self.conversations()?;
        let now = now_ms();
        let at = match all.iter().position(|c| c.summary.id == req.conversation_id) {
            Some(at) => at,
            None => {
                all.insert(
                    0,
                    DemoConversation {
                        summary: ConversationSummary {
                            id: req.conversation_id.clone(),
                            title,
                            mode: req.mode,
                            engine: req.engine.clone(),
                            model: Some(req.model.clone()),
                            project_id: req.project_id,
                            created_at: now,
                            updated_at: now,
                        },
                        messages: Vec::new(),
                    },
                );
                0
            }
        };
        let mut conversation = all.remove(at);
        conversation.summary.updated_at = now;
        conversation.messages.push(ConversationMessage {
            role,
            content: content.to_owned(),
            created_at: now,
            attachments,
        });
        all.insert(0, conversation);
        Ok(())
    }

    fn memory(&self) -> Result<std::sync::MutexGuard<'_, DemoMemory>, String> {
        self.memory.lock().map_err(|e| e.to_string())
    }

    /// Cria o backend com as configurações padrão.
    pub fn new() -> Self {
        Self {
            memory: Mutex::new(DemoMemory::new()),
            conversations: Mutex::new(demo_conversations()),
            prefs: Mutex::new(ModelPrefsData::default()),
            project_folders: Mutex::new(HashMap::new()),
            engines_installed: std::sync::atomic::AtomicBool::new(false),
            startup: Mutex::new(crate::system::StartupState {
                with_windows: false,
                old_tray: true,
            }),
            settings: Mutex::new(Settings {
                nickname: "Usuário".into(),
                full_name: String::new(),
                send_shortcut: SendShortcut::Enter,
                reduce_motion: false,
                model: "qwen-4-35b".into(),
                agent_model: "qwen-4-35b".into(),
                engine: "opencode".into(),
                effort: Effort::Medium,
                experimental_effort: false,
                agent_workdir: String::new(),
                claude_load_user_config: true,
                agent_permission_mode: PermissionMode::Ask,
                start_server: true,
                personalize_chat: true,
            }),
            cancelled: Mutex::new(HashSet::new()),
        }
    }

    fn take_cancelled(&self, run_id: &str) -> bool {
        self.cancelled
            .lock()
            .is_ok_and(|mut set| set.remove(run_id))
    }
}

impl Default for DemoBackend {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Backend for DemoBackend {
    /// Só no build de desenvolvimento: liga a janela Tauri a uma prévia isolada do mock.
    #[cfg(debug_assertions)]
    async fn chat_ui(&self) -> Result<crate::backend::ChatUiInfo, String> {
        let port = std::env::var("IA_SH_DEMO_CHAT_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .filter(|port| ![0, 18090, 18091, 18095].contains(port));
        Ok(crate::backend::ChatUiInfo {
            url: port.map(|port| format!("http://127.0.0.1:{port}")),
            reason: port
                .is_none()
                .then(|| "O Llama Chat não roda na demonstração.".into()),
        })
    }

    async fn settings_get(&self) -> Result<Settings, String> {
        Ok(self.settings.lock().map_err(|e| e.to_string())?.clone())
    }

    async fn settings_save(&self, settings: Settings) -> Result<Settings, String> {
        *self.settings.lock().map_err(|e| e.to_string())? = settings.clone();
        Ok(settings)
    }

    async fn models_list(&self) -> Result<Vec<ModelInfo>, String> {
        Ok(vec![
            ModelInfo {
                id: "qwen-4-35b".into(),
                name: "Qwen 4 35B".into(),
                description: "Modelo local".into(),
                agent_capable: true,
                role: "both".into(),
                vision: true,
                tools: true,
                profile: ProfileView::new(&demo_qwen_profile(), true, true),
            },
            ModelInfo {
                id: "gpt-oss-20b".into(),
                name: "gpt-oss 20B".into(),
                description: "Modelo local".into(),
                agent_capable: false,
                role: "chat".into(),
                vision: false,
                tools: false,
                profile: ProfileView::new(&demo_fixed_profile(), true, false),
            },
        ])
    }

    async fn chat_send(&self, req: ChatRequest, sink: EventSink) -> Result<(), String> {
        let agent = req.mode == RunMode::Agent;
        // as mesmas regras do backend real: anexos só no chat e só para um modelo com visão
        if !req.attachments.is_empty() {
            let problem = if agent {
                Some("Fotos e vídeos só vão no modo chat.".to_owned())
            } else if req.model != "qwen-4-35b" {
                Some(
                    "O gpt-oss 20B não lê imagens. Escolha um modelo com visão ou tire os anexos."
                        .to_owned(),
                )
            } else {
                crate::attachments::check(&req.attachments).err()
            };
            if let Some(message) = problem {
                return sink(ChatEvent::Error {
                    message,
                    retract: false,
                    refusal: None,
                });
            }
        }
        self.record(&req, HistoryRole::User, &req.text)?;
        sink(ChatEvent::Started)?;
        if !agent {
            sink(ChatEvent::Context {
                tier: Some("128k".into()),
                window: Some(131072),
                event: Some("none".into()),
            })?;
        }
        let mut reply = String::new();
        for word in (if agent { AGENT_ANSWER } else { CHAT_ANSWER }).split(' ') {
            if self.take_cancelled(&req.run_id) {
                if !reply.trim().is_empty() {
                    self.record(&req, HistoryRole::Assistant, reply.trim_end())?;
                }
                return sink(ChatEvent::Done {
                    reason: DoneReason::Cancelled,
                });
            }
            tokio::time::sleep(Duration::from_millis(35)).await;
            reply.push_str(word);
            reply.push(' ');
            sink(ChatEvent::Delta {
                text: format!("{word} "),
            })?;
        }
        self.record(&req, HistoryRole::Assistant, reply.trim_end())?;
        let mode = match req.permission_mode {
            Some(mode) => mode,
            None => {
                self.settings
                    .lock()
                    .map_err(|e| e.to_string())?
                    .agent_permission_mode
            }
        };
        if agent && mode == PermissionMode::Plan {
            sink(ChatEvent::Notice {
                message: "Modo Planejar: a edição foi negada.".into(),
            })?;
        }
        // no controle total o agente não pergunta; nos outros modos o comando ainda pede permissão
        if agent && mode != PermissionMode::Full {
            sink(ChatEvent::PermissionRequest(PermissionRequest {
                id: "demo-permission".into(),
                title: "Posso executar este comando?".into(),
                command: "cargo test --workspace".into(),
                description: "Executa os testes do projeto. O resultado aparece nesta conversa."
                    .into(),
                who: "Agente · no projeto Local_AI".into(),
                timeout_secs: 120,
            }))?;
        } else if req.text.to_lowercase().contains("memória") {
            sink(ChatEvent::MemoryGrantRequest(MemoryGrantRequest {
                id: "demo-memory".into(),
                scopes: vec![MemoryScope::Profile, MemoryScope::Projects],
                reason: "O modelo pediu contexto sobre você para responder melhor.".into(),
                timeout_secs: 120,
            }))?;
        }
        sink(ChatEvent::Done {
            reason: DoneReason::Completed,
        })
    }

    async fn chat_cancel(&self, run_id: String) -> Result<(), String> {
        self.cancelled
            .lock()
            .map_err(|e| e.to_string())?
            .insert(run_id);
        Ok(())
    }

    async fn mode_state(&self) -> Result<ModeState, String> {
        Ok(ModeState {
            holder: Holder::Free,
            chat_available: true,
            agent_available: true,
            reason: None,
            queue_position: None,
            server_online: true,
            reloading: None,
        })
    }

    async fn model_prefs_get(&self, model: String) -> Result<PrefsView, String> {
        let data = self.prefs.lock().map_err(|e| e.to_string())?;
        Ok(PrefsView::of(&data, model.trim()))
    }

    async fn model_prefs_save(
        &self,
        model: String,
        mode: RunMode,
        prefs: Prefs,
    ) -> Result<PrefsSaved, String> {
        self.write_prefs(model.trim(), mode, Some(&prefs))
    }

    async fn model_prefs_reset(&self, model: String, mode: RunMode) -> Result<PrefsSaved, String> {
        self.write_prefs(model.trim(), mode, None)
    }

    async fn server_snapshot(&self) -> Result<crate::server_view::ServerView, String> {
        Ok(crate::server_view::build(
            Some(&demo_monitor_snapshot()),
            None,
            None,
            &|_| None,
        ))
    }

    async fn server_detail(&self) -> Result<crate::server_view::ServerDetail, String> {
        let snapshot = demo_monitor_snapshot();
        Ok(crate::server_view::ServerDetail {
            view: crate::server_view::build(Some(&snapshot), None, None, &|_| None),
            snapshot: Some(snapshot),
            status: None,
            inference: None,
            endpoints: crate::server_view::Endpoints {
                openai: "http://127.0.0.1:18090/v1".into(),
                anthropic: "http://127.0.0.1:18090".into(),
                control: "http://127.0.0.1:18091".into(),
                monitor: "http://127.0.0.1:18095".into(),
            },
        })
    }

    async fn server_action(
        &self,
        _action: crate::server_control::ServerAction,
    ) -> Result<(), String> {
        Err("A demonstração não controla o servidor.".into())
    }

    async fn server_claude(&self) -> Result<crate::server_control::ClaudeView, String> {
        Ok(crate::server_control::ClaudeView::default())
    }

    async fn permission_answer(&self, _answer: PermissionAnswer) -> Result<(), String> {
        Ok(())
    }

    async fn memory_grant_answer(&self, _answer: MemoryGrantAnswer) -> Result<(), String> {
        Ok(())
    }

    async fn memory_list(&self) -> Result<Vec<MemoryNote>, String> {
        Ok(self.memory()?.memories.clone())
    }

    async fn memory_save(&self, draft: MemoryDraft) -> Result<MemoryNote, String> {
        let draft = draft.checked()?;
        let mut mem = self.memory()?;
        if let Some(project) = draft.project_id
            && !mem.projects.iter().any(|p| p.id == project)
        {
            return Err(gone("Este projeto"));
        }
        let now = now_stamp();
        let saved = match draft.id {
            Some(id) => {
                let slot = mem
                    .memories
                    .iter_mut()
                    .find(|m| m.id == id)
                    .ok_or_else(|| gone("Esta memória"))?;
                slot.project_id = draft.project_id;
                slot.title = draft.title;
                slot.body = draft.body;
                slot.tags = draft.tags;
                slot.updated_at = now;
                let saved = slot.clone();
                // a mais recente fica no topo, como no banco
                mem.memories.retain(|m| m.id != id);
                mem.memories.insert(0, saved.clone());
                saved
            }
            None => {
                if mem.memories.len() >= limits::MEMORIES {
                    return Err("Há memórias demais. Apague alguma antes de criar outra.".into());
                }
                let saved = MemoryNote {
                    id: mem.take_id(),
                    project_id: draft.project_id,
                    title: draft.title,
                    body: draft.body,
                    tags: draft.tags,
                    created_at: now.clone(),
                    updated_at: now,
                };
                mem.memories.insert(0, saved.clone());
                saved
            }
        };
        Ok(saved)
    }

    async fn memory_delete(&self, id: i64) -> Result<(), String> {
        self.memory()?.memories.retain(|m| m.id != id);
        Ok(())
    }

    async fn project_list(&self) -> Result<Vec<ProjectNote>, String> {
        Ok(self.memory()?.projects.clone())
    }

    async fn project_save(&self, draft: ProjectDraft) -> Result<ProjectNote, String> {
        let draft = draft.checked()?;
        let mut mem = self.memory()?;
        let now = now_stamp();
        let saved = match draft.id {
            Some(id) => {
                let slot = mem
                    .projects
                    .iter_mut()
                    .find(|p| p.id == id)
                    .ok_or_else(|| gone("Este projeto"))?;
                slot.name = draft.name;
                slot.summary = draft.summary;
                slot.updated_at = now;
                let saved = slot.clone();
                mem.projects.retain(|p| p.id != id);
                mem.projects.insert(0, saved.clone());
                saved
            }
            None => {
                if mem.projects.len() >= limits::PROJECTS {
                    return Err("Há projetos demais. Apague algum antes de criar outro.".into());
                }
                let saved = ProjectNote {
                    id: mem.take_id(),
                    name: draft.name,
                    summary: draft.summary,
                    updated_at: now,
                };
                mem.projects.insert(0, saved.clone());
                saved
            }
        };
        Ok(saved)
    }

    async fn project_delete(&self, id: i64) -> Result<(), String> {
        let mut mem = self.memory()?;
        mem.projects.retain(|p| p.id != id);
        for note in mem.memories.iter_mut().filter(|m| m.project_id == Some(id)) {
            note.project_id = None;
        }
        drop(mem);
        for c in self.conversations()?.iter_mut() {
            if c.summary.project_id == Some(id) {
                c.summary.project_id = None;
            }
        }
        Ok(())
    }

    async fn profile_get(&self) -> Result<Vec<ProfileFact>, String> {
        let mut all = self.memory()?.profile.clone();
        all.sort_by(|a, b| a.key.cmp(&b.key));
        Ok(all)
    }

    async fn profile_set(&self, fact: ProfileFact) -> Result<ProfileFact, String> {
        let fact = fact.checked()?;
        let mut mem = self.memory()?;
        if let Some(slot) = mem.profile.iter_mut().find(|f| f.key == fact.key) {
            slot.value.clone_from(&fact.value);
        } else if mem.profile.len() >= limits::PROFILE_ENTRIES {
            return Err("O perfil já tem fatos demais. Apague algum antes de criar outro.".into());
        } else {
            mem.profile.push(fact.clone());
        }
        Ok(fact)
    }

    async fn profile_delete(&self, key: String) -> Result<(), String> {
        self.memory()?.profile.retain(|f| f.key != key.trim());
        Ok(())
    }

    async fn audit_recent(&self, limit: Option<usize>) -> Result<Vec<AuditItem>, String> {
        Ok(demo_audit().into_iter().take(audit_limit(limit)).collect())
    }

    async fn conversation_list(
        &self,
        limit: Option<usize>,
        project_id: Option<i64>,
    ) -> Result<Vec<ConversationSummary>, String> {
        Ok(self
            .conversations()?
            .iter()
            .filter(|c| project_id.is_none() || c.summary.project_id == project_id)
            .take(conversation_limit(limit))
            .map(|c| c.summary.clone())
            .collect())
    }

    async fn conversation_move(
        &self,
        id: String,
        project_id: Option<i64>,
    ) -> Result<ConversationSummary, String> {
        if let Some(project) = project_id
            && !self.memory()?.projects.iter().any(|p| p.id == project)
        {
            return Err(gone("Este projeto"));
        }
        let mut all = self.conversations()?;
        let found = all
            .iter_mut()
            .find(|c| c.summary.id == id)
            .ok_or_else(|| gone("Esta conversa"))?;
        found.summary.project_id = project_id;
        Ok(found.summary.clone())
    }

    async fn project_workdir_get(&self, project_id: i64) -> Result<Option<String>, String> {
        if !self.memory()?.projects.iter().any(|p| p.id == project_id) {
            return Err(gone("Este projeto"));
        }
        let folders = self.project_folders.lock().map_err(|e| e.to_string())?;
        Ok(folders.get(&project_id).cloned())
    }

    async fn project_workdir_set(
        &self,
        project_id: i64,
        workdir: Option<String>,
    ) -> Result<Option<String>, String> {
        if !self.memory()?.projects.iter().any(|p| p.id == project_id) {
            return Err(gone("Este projeto"));
        }
        let folder = workdir
            .map(|w| w.trim().to_owned())
            .filter(|w| !w.is_empty());
        let mut folders = self.project_folders.lock().map_err(|e| e.to_string())?;
        match &folder {
            Some(path) => folders.insert(project_id, path.clone()),
            None => folders.remove(&project_id),
        };
        Ok(folder)
    }

    async fn diagnostics(&self) -> Result<Vec<crate::backend::DiagnosticItem>, String> {
        use crate::backend::{DiagnosticFix, DiagnosticItem};
        let item =
            |id: &str, label: &str, ok: bool, detail: &str, agent_only: bool| DiagnosticItem {
                id: id.into(),
                label: label.into(),
                ok,
                detail: detail.into(),
                agent_only,
                fix: None,
                missing: Vec::new(),
            };
        let workdir = self
            .settings
            .lock()
            .map_err(|e| e.to_string())?
            .agent_workdir
            .clone();
        let installed = self
            .engines_installed
            .load(std::sync::atomic::Ordering::Relaxed);
        let mut engines = if installed {
            item(
                "engines",
                "Motores do agente",
                true,
                "OpenCode 1.19.6, Claude 0.115.0, Codex 2.13.0, nas versões presas.",
                true,
            )
        } else {
            item(
                "engines",
                "Motores do agente",
                false,
                "Faltam ou estão em outra versão: Claude 0.115.0; Codex 2.13.0. Instalar baixa as versões presas do npm.",
                true,
            )
        };
        if !installed {
            engines.fix = Some(DiagnosticFix::InstallEngines);
            engines.missing = vec!["Claude".into(), "Codex".into()];
        }
        let folder = if workdir.trim().is_empty() {
            item(
                "workdir",
                "Pasta de trabalho do agente",
                true,
                "Nenhuma pasta padrão: na primeira rodada fora de um projeto, o app pergunta onde o agente trabalha.",
                true,
            )
        } else {
            item(
                "workdir",
                "Pasta de trabalho do agente",
                true,
                &format!("{workdir}."),
                true,
            )
        };
        Ok(vec![
            item(
                "server",
                "Servidor de IA",
                true,
                r"Instalado em C:\IA\local-ai-v2, ambiente canary, respondendo.",
                false,
            ),
            item(
                "tasks",
                "Tarefas do Windows",
                true,
                "Roteador e edge registrados.",
                false,
            ),
            item(
                "monitor",
                "Monitor do servidor",
                true,
                "Respondendo; o painel do servidor lê dele.",
                false,
            ),
            item(
                "keys",
                "Chaves do servidor",
                true,
                "Inferência e Claude no Gerenciador de Credenciais.",
                false,
            ),
            item("node", "Node.js", true, "Versão 22.14.0, no PATH.", true),
            engines,
            item(
                "bridge",
                "Ponte de memória",
                true,
                "central-mcp.exe ao lado do app.",
                true,
            ),
            folder,
        ])
    }

    async fn engines_install(&self) -> Result<(), String> {
        // a demonstração não baixa nada: só espera um pouco, como uma instalação curta
        tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        self.engines_installed
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    async fn startup_get(&self) -> Result<crate::system::StartupState, String> {
        Ok(*self.startup.lock().map_err(|e| e.to_string())?)
    }

    async fn startup_set(&self, on: bool) -> Result<crate::system::StartupState, String> {
        let mut state = self.startup.lock().map_err(|e| e.to_string())?;
        *state = crate::system::StartupState {
            with_windows: on,
            old_tray: !on,
        };
        Ok(*state)
    }

    async fn conversation_get(&self, id: String) -> Result<ConversationDetail, String> {
        self.conversations()?
            .iter()
            .find(|c| c.summary.id == id)
            .map(|c| ConversationDetail {
                conversation: c.summary.clone(),
                messages: c.messages.clone(),
            })
            .ok_or_else(|| gone("Esta conversa"))
    }

    async fn conversation_rename(&self, id: String, title: String) -> Result<String, String> {
        let title = checked_title(&title)?;
        let mut all = self.conversations()?;
        let found = all
            .iter_mut()
            .find(|c| c.summary.id == id)
            .ok_or_else(|| gone("Esta conversa"))?;
        found.summary.title.clone_from(&title);
        Ok(title)
    }

    async fn conversation_delete(&self, id: String) -> Result<(), String> {
        self.conversations()?.retain(|c| c.summary.id != id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    fn request(mode: RunMode, text: &str) -> ChatRequest {
        ChatRequest {
            run_id: "r1".into(),
            mode,
            conversation_id: "c1".into(),
            model: "qwen-4-35b".into(),
            engine: None,
            text: text.into(),
            project_id: None,
            context: None,
            permission_mode: None,
            retry: false,
            attachments: Vec::new(),
        }
    }

    fn collector() -> (EventSink, Arc<Mutex<Vec<ChatEvent>>>) {
        let events = Arc::new(Mutex::new(Vec::new()));
        let sink_events = events.clone();
        let sink: EventSink = Arc::new(move |event| {
            sink_events.lock().unwrap().push(event);
            Ok(())
        });
        (sink, events)
    }

    #[tokio::test]
    async fn demo_prefs_round_trip_with_a_dropped_field() {
        let backend = DemoBackend::new();
        let prefs = Prefs {
            effort: Some("low".into()),
            temperature: Some(9.0),
            context: Some("128k".into()),
            ..Prefs::default()
        };
        let saved = backend
            .model_prefs_save("qwen-4-35b".into(), RunMode::Chat, prefs)
            .await
            .unwrap();
        assert_eq!(saved.prefs.chat.effort.as_deref(), Some("low"));
        assert_eq!(saved.prefs.chat.context.as_deref(), Some("128k"));
        assert_eq!(saved.prefs.chat.temperature, None);
        assert!(saved.warnings.iter().any(|w| w.contains("temperature")));
        let got = backend.model_prefs_get("qwen-4-35b".into()).await.unwrap();
        assert_eq!(got, saved.prefs);
        let reset = backend
            .model_prefs_reset("qwen-4-35b".into(), RunMode::Chat)
            .await
            .unwrap();
        assert_eq!(reset.prefs, PrefsView::default());
    }

    #[tokio::test]
    async fn agent_run_asks_permission_then_finishes() {
        let backend = DemoBackend::new();
        let (sink, events) = collector();
        backend
            .chat_send(request(RunMode::Agent, "oi"), sink)
            .await
            .unwrap();
        let events = events.lock().unwrap();
        assert!(
            events
                .iter()
                .any(|e| matches!(e, ChatEvent::PermissionRequest(_)))
        );
        assert!(matches!(
            events.last(),
            Some(ChatEvent::Done {
                reason: DoneReason::Completed
            })
        ));
    }

    #[tokio::test]
    async fn the_demo_follows_the_permission_mode() {
        let backend = DemoBackend::new();
        let run = |mode: Option<PermissionMode>| {
            let backend = &backend;
            async move {
                let (sink, events) = collector();
                let req = ChatRequest {
                    permission_mode: mode,
                    ..request(RunMode::Agent, "oi")
                };
                backend.chat_send(req, sink).await.unwrap();
                let events = events.lock().unwrap();
                let asked = events
                    .iter()
                    .any(|e| matches!(e, ChatEvent::PermissionRequest(_)));
                let denied = events.iter().any(|e| matches!(e, ChatEvent::Notice { .. }));
                (asked, denied)
            }
        };
        assert_eq!(run(None).await, (true, false), "o padrão é perguntar");
        assert_eq!(run(Some(PermissionMode::Edits)).await, (true, false));
        assert_eq!(run(Some(PermissionMode::Plan)).await, (true, true));
        assert_eq!(run(Some(PermissionMode::Full)).await, (false, false));
        // sem pedido na mensagem, vale o das configurações
        let mut saved = backend.settings_get().await.unwrap();
        saved.agent_permission_mode = PermissionMode::Full;
        backend.settings_save(saved).await.unwrap();
        assert_eq!(run(None).await, (false, false));
        assert_eq!(run(Some(PermissionMode::Ask)).await, (true, false));
    }

    #[tokio::test]
    async fn cancel_stops_the_stream() {
        let backend = DemoBackend::new();
        let (sink, events) = collector();
        backend.chat_cancel("r1".into()).await.unwrap();
        backend
            .chat_send(request(RunMode::Chat, "oi"), sink)
            .await
            .unwrap();
        assert!(matches!(
            events.lock().unwrap().last(),
            Some(ChatEvent::Done {
                reason: DoneReason::Cancelled
            })
        ));
    }
}

#[cfg(test)]
mod memory_tests {
    use super::*;

    #[tokio::test]
    async fn the_demo_memory_can_be_edited_in_ram() {
        let b = DemoBackend::new();
        let before = b.memory_list().await.unwrap().len();
        let made = b
            .memory_save(MemoryDraft {
                title: "Nova".into(),
                ..MemoryDraft::default()
            })
            .await
            .unwrap();
        assert!(made.updated_at.ends_with('Z') && made.id > 3);
        let list = b.memory_list().await.unwrap();
        assert_eq!((list.len(), list[0].id), (before + 1, made.id));
        b.memory_delete(made.id).await.unwrap();
        assert_eq!(b.memory_list().await.unwrap().len(), before);
        assert!(
            b.memory_save(MemoryDraft {
                id: Some(made.id),
                title: "x".into(),
                ..MemoryDraft::default()
            })
            .await
            .is_err()
        );

        b.profile_set(ProfileFact {
            key: "a".into(),
            value: "1".into(),
        })
        .await
        .unwrap();
        assert_eq!(b.profile_get().await.unwrap()[0].key, "a");
        b.profile_delete("a".into()).await.unwrap();
        assert!(b.profile_get().await.unwrap().iter().all(|f| f.key != "a"));

        let project = b.project_list().await.unwrap()[0].id;
        b.project_delete(project).await.unwrap();
        assert!(
            b.memory_list()
                .await
                .unwrap()
                .iter()
                .all(|m| m.project_id != Some(project))
        );
        let audit = b.audit_recent(None).await.unwrap();
        assert!(
            audit.iter().any(|r| r.decision == "deny")
                && audit.iter().any(|r| !r.result_ids.is_empty())
        );
    }

    #[test]
    fn the_clock_formats_like_the_database() {
        let s = now_stamp();
        assert_eq!(s.len(), "2026-11-28T14:21:09.000Z".len(), "{s}");
        assert!(s.starts_with("20") && s.ends_with(".000Z"), "{s}");
    }
}
