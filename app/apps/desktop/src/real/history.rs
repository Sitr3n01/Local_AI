//! Conversas guardadas: grava o que o usuário e o assistente disseram e devolve o que veio antes.
//!
//! **Segurança:** o histórico fica só no `conversas.db`. A ponte MCP (`central-mcp`) só alcança o
//! `memoria.db` e nunca o histórico.
//!
//! O texto e os anexos do chat (fotos e quadros de vídeo) vão para o banco. Raciocínio, eventos de
//! ferramenta e permissões ficam de fora.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use app_core::conversations::{
    Conversation, ConversationMode, ConversationStore, MessageAttachment, MessageRole,
    NewConversation, StoredMessage,
};

use super::chat_ui::ID_PREFIX as MIRROR_PREFIX;
use super::{Inner, lock};
use crate::attachments;
use crate::backend::{
    ChatEvent, ChatRequest, ConversationDetail, ConversationMessage, ConversationSummary,
    EventSink, HistoryMessage, HistoryRole, RunMode, checked_title, conversation_limit,
    title_from_text,
};

const UNAVAILABLE: &str = "As conversas não estão disponíveis. Veja o aviso de inicialização.";
const GONE: &str = "Esta conversa não existe mais.";

fn db_error(e: impl std::fmt::Display) -> String {
    format!("Não foi possível usar as conversas guardadas: {e:#}")
}

fn mode_to_core(mode: RunMode) -> ConversationMode {
    match mode {
        RunMode::Chat => ConversationMode::Chat,
        RunMode::Agent => ConversationMode::Agent,
    }
}

fn mode_from_core(mode: ConversationMode) -> RunMode {
    match mode {
        ConversationMode::Chat => RunMode::Chat,
        ConversationMode::Agent => RunMode::Agent,
    }
}

fn mode_name(mode: RunMode) -> &'static str {
    match mode {
        RunMode::Chat => "chat",
        RunMode::Agent => "agente",
    }
}

fn summary(c: Conversation) -> ConversationSummary {
    ConversationSummary {
        id: c.id,
        title: c.title,
        mode: mode_from_core(c.mode),
        engine: c.engine,
        model: c.model,
        project_id: c.project_id,
        created_at: c.created_at,
        updated_at: c.updated_at,
    }
}

fn role(r: MessageRole) -> HistoryRole {
    match r {
        MessageRole::User => HistoryRole::User,
        MessageRole::Assistant => HistoryRole::Assistant,
    }
}

/// As falas que tiveram resposta, em pares (usuário, assistente). Uma fala do usuário sem
/// resposta (erro, servidor fora do ar, cancelada antes de qualquer texto) fica de fora: o que
/// o modelo vê não pode ter duas falas do usuário seguidas.
pub(super) fn answered_turns(messages: &[StoredMessage]) -> Vec<HistoryMessage> {
    let mut turns = Vec::new();
    let mut i = 0;
    while i < messages.len() {
        match (messages.get(i), messages.get(i + 1)) {
            (Some(q), Some(a))
                if q.role == MessageRole::User && a.role == MessageRole::Assistant =>
            {
                for m in [q, a] {
                    turns.push(HistoryMessage {
                        role: role(m.role),
                        content: m.content.clone(),
                        attachments: m.attachments.iter().map(attachments::from_stored).collect(),
                    });
                }
                i += 2;
            }
            _ => i += 1,
        }
    }
    turns
}

/// Embrulha o destino dos eventos para juntar o texto da resposta (os `Delta`). O texto
/// acumulado é o que o usuário viu; é ele que vai para o banco.
pub(super) fn tap(sink: &EventSink) -> (EventSink, Arc<Mutex<String>>) {
    let reply = Arc::new(Mutex::new(String::new()));
    let collected = Arc::clone(&reply);
    let sink = Arc::clone(sink);
    let tapped: EventSink = Arc::new(move |event| {
        if let ChatEvent::Delta { text } = &event {
            lock(&collected).push_str(text);
        }
        sink(event)
    });
    (tapped, reply)
}

impl Inner {
    fn conversation_store(&self) -> Result<Arc<ConversationStore>, String> {
        self.conversations
            .clone()
            .ok_or_else(|| UNAVAILABLE.to_owned())
    }

    /// Roda o acesso ao banco (síncrono) fora das tarefas assíncronas.
    async fn with_conversations<T: Send + 'static>(
        &self,
        work: impl FnOnce(&ConversationStore) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let store = self.conversation_store()?;
        tokio::task::spawn_blocking(move || work(&store))
            .await
            .map_err(|_| "A consulta às conversas foi interrompida.".to_owned())?
    }

    /// Começa uma rodada: cria a conversa se ela é nova, lê o que veio antes (só as falas que
    /// tiveram resposta) e grava a fala do usuário, com os anexos já conferidos. Sem o banco
    /// aberto, segue sem guardar nada.
    pub(super) async fn begin_turn(
        &self,
        req: &ChatRequest,
        attached: Vec<MessageAttachment>,
    ) -> Result<Vec<HistoryMessage>, String> {
        if self.conversations.is_none() {
            return Ok(Vec::new());
        }
        let engine = (req.mode == RunMode::Agent).then(|| {
            req.engine
                .clone()
                .unwrap_or_else(|| self.env.settings().engine)
        });
        let model = Some(req.model.trim().to_owned()).filter(|m| !m.is_empty());
        let project_id = req.project_id;
        if let Some(project) = project_id {
            self.project_check(project).await?;
        }
        let (id, mode, text, retry) = (
            req.conversation_id.clone(),
            req.mode,
            req.text.clone(),
            req.retry,
        );
        // só anexos, sem texto: o título vem do nome do primeiro
        let title = match attached.first() {
            Some(first) if text.trim().is_empty() => title_from_text(&first.name),
            _ => title_from_text(&text),
        };
        lock(&self.deleted).remove(&id);
        self.with_conversations(move |store| {
            let mut repeated = false;
            let prior = match store.get(&id).map_err(db_error)? {
                Some(found) => {
                    let had = mode_from_core(found.conversation.mode);
                    if had != mode {
                        return Err(format!(
                            "Esta conversa é do modo {}. Comece uma nova conversa para usar o outro modo.",
                            mode_name(had)
                        ));
                    }
                    // a mesma mensagem, de novo depois de uma recusa: já está guardada
                    repeated = retry
                        && found
                            .messages
                            .last()
                            .is_some_and(|m| m.role == MessageRole::User && m.content == text);
                    answered_turns(&found.messages)
                }
                None => {
                    store
                        .create(&NewConversation {
                            id: id.clone(),
                            title,
                            mode: mode_to_core(mode),
                            engine,
                            model,
                            project_id,
                        })
                        .map_err(db_error)?;
                    Vec::new()
                }
            };
            if !repeated {
                store
                    .append_message_with(&id, MessageRole::User, &text, &attached)
                    .map_err(db_error)?;
            }
            Ok(prior)
        })
        .await
    }

    /// Grava a resposta do assistente. Texto vazio não se grava, e uma conversa apagada no meio
    /// da rodada também não volta.
    pub(super) async fn save_reply(
        &self,
        conversation_id: &str,
        reply: &str,
    ) -> Result<(), String> {
        if self.conversations.is_none()
            || reply.trim().is_empty()
            || lock(&self.deleted).contains(conversation_id)
        {
            return Ok(());
        }
        let (id, reply) = (conversation_id.to_owned(), reply.to_owned());
        self.with_conversations(move |store| {
            store
                .append_message(&id, MessageRole::Assistant, &reply)
                .map(|_| ())
                .map_err(db_error)
        })
        .await
        .map_err(|e| format!("A resposta não foi guardada. {e}"))
    }

    pub(super) async fn conversation_summaries(
        &self,
        limit: Option<usize>,
        project_id: Option<i64>,
    ) -> Result<Vec<ConversationSummary>, String> {
        if self.conversations.is_none() {
            return Ok(Vec::new());
        }
        let limit = conversation_limit(limit);
        self.with_conversations(move |store| {
            let all = match project_id {
                Some(project) => store.list_by_project(project, limit, MIRROR_PREFIX),
                None => store.list_recent(limit, MIRROR_PREFIX),
            }
            .map_err(db_error)?;
            Ok(all.into_iter().map(summary).collect())
        })
        .await
    }

    /// Põe a conversa num projeto (que precisa existir na memória) ou a tira dele.
    pub(super) async fn conversation_relocate(
        &self,
        id: String,
        project_id: Option<i64>,
    ) -> Result<ConversationSummary, String> {
        self.conversation_store()?;
        if let Some(project) = project_id {
            self.project_check(project).await?;
        }
        self.with_conversations(move |store| {
            store
                .set_project(&id, project_id)
                .map(summary)
                .map_err(|_| GONE.to_owned())
        })
        .await
    }

    /// A pasta de trabalho do projeto (nada: o agente usa a das configurações).
    pub(super) async fn project_workdir(&self, project_id: i64) -> Result<Option<String>, String> {
        self.conversation_store()?;
        self.project_check(project_id).await?;
        self.with_conversations(move |store| store.project_workdir(project_id).map_err(db_error))
            .await
    }

    /// Grava a pasta de trabalho do projeto, ou a apaga. A pasta precisa existir e ser um caminho
    /// completo: é nela que o agente vai ler e escrever.
    pub(super) async fn project_workdir_update(
        &self,
        project_id: i64,
        workdir: Option<String>,
    ) -> Result<Option<String>, String> {
        self.conversation_store()?;
        self.project_check(project_id).await?;
        let folder = workdir
            .map(|w| w.trim().to_owned())
            .filter(|w| !w.is_empty());
        if let Some(path) = folder.as_deref() {
            if path.len() > 1024 {
                return Err("O caminho da pasta é longo demais.".into());
            }
            let candidate = Path::new(path);
            if !candidate.is_absolute() || !candidate.is_dir() {
                return Err(format!("A pasta não existe: {path}."));
            }
        }
        let stored = folder.clone();
        self.with_conversations(move |store| {
            store
                .set_project_workdir(project_id, stored.as_deref())
                .map_err(db_error)
        })
        .await?;
        Ok(folder)
    }

    /// A pasta de trabalho do projeto da conversa, quando ele tem uma: o agente trabalha nela.
    pub(super) async fn project_folder_of(&self, req: &ChatRequest) -> Option<PathBuf> {
        self.conversations.as_ref()?;
        let (id, first) = (req.conversation_id.clone(), req.project_id);
        self.with_conversations(move |store| {
            let project = match store.get(&id).map_err(db_error)? {
                Some(found) => found.conversation.project_id,
                None => first,
            };
            match project {
                Some(p) => store.project_workdir(p).map_err(db_error),
                None => Ok(None),
            }
        })
        .await
        .ok()
        .flatten()
        .map(PathBuf::from)
    }

    /// O projeto foi apagado: as conversas dele ficam sem projeto. Sem o banco, não há o que
    /// desligar.
    pub(super) async fn conversations_leave_project(&self, project_id: i64) -> Result<(), String> {
        if self.conversations.is_none() {
            return Ok(());
        }
        self.with_conversations(move |store| {
            store
                .unlink_project(project_id)
                .map(|_| ())
                .map_err(db_error)
        })
        .await
    }

    pub(super) async fn conversation_detail(
        &self,
        id: String,
    ) -> Result<ConversationDetail, String> {
        self.with_conversations(move |store| {
            let found = store
                .get(&id)
                .map_err(db_error)?
                .ok_or_else(|| GONE.to_owned())?;
            Ok(ConversationDetail {
                conversation: summary(found.conversation),
                messages: found
                    .messages
                    .into_iter()
                    .map(|m| ConversationMessage {
                        role: role(m.role),
                        attachments: m.attachments.iter().map(attachments::view_stored).collect(),
                        content: m.content,
                        created_at: m.created_at,
                    })
                    .collect(),
            })
        })
        .await
    }

    pub(super) async fn conversation_retitle(
        &self,
        id: String,
        title: String,
    ) -> Result<String, String> {
        let title = checked_title(&title)?;
        self.with_conversations(move |store| {
            store.rename(&id, &title).map_err(|_| GONE.to_owned())?;
            Ok(title)
        })
        .await
    }

    /// Apaga a conversa do banco e fecha a sessão de agente dela.
    pub(super) async fn conversation_remove(&self, id: String) -> Result<(), String> {
        let store = self.conversation_store()?;
        // Primeiro a marca: uma rodada em andamento não devolve a sessão nem a resposta.
        lock(&self.deleted).insert(id.clone());
        self.close_conversation_agent(&id).await;
        tokio::task::spawn_blocking(move || store.delete(&id).map(|_| ()).map_err(db_error))
            .await
            .map_err(|_| "A consulta às conversas foi interrompida.".to_owned())?
    }
}
