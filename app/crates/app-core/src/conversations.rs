//! Histórico das conversas, num SQLite próprio (`conversas.db`).
//!
//! **Segurança:** as conversas nunca ficam no `memoria.db`. A ponte MCP (`apps/central-mcp`) só
//! alcança a memória que o dono cadastrou, jamais o histórico. Por isso [`ConversationStore::open`]
//! recusa qualquer caminho cujo arquivo se chame `memoria.db`.
//!
//! A API é síncrona. Quem chama a partir do tokio deve usar `spawn_blocking`. O store é
//! `Send + Sync` (uma conexão atrás de um `Mutex`) e fica atrás de um `Arc`.
//!
//! Guarda o texto e os anexos de imagem das mensagens (a foto, ou os quadros de um vídeo, já
//! reduzidos pela interface, e uma miniatura). Eventos de ferramenta, permissões e raciocínio não
//! são guardados.
//!
//! Uma conversa pode pertencer a um projeto (`project_id`, o id do projeto no `memoria.db`). Os
//! dois bancos são separados, então não há chave estrangeira: quem apaga o projeto chama
//! [`ConversationStore::unlink_project`].
//!
//! A pasta de trabalho de um projeto (onde o agente das conversas dele trabalha) também fica
//! aqui, e não no `memoria.db`: é configuração do app, e a ponte MCP não deve alcançá-la.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};
use rusqlite::{Connection, OptionalExtension, params};

/// Tamanho máximo do id da conversa, em bytes.
pub const MAX_ID_LEN: usize = 128;

const SCHEMA_VERSION: i64 = 4;

const MIGRATION_V1: &str = "
CREATE TABLE conversations (
    id         TEXT PRIMARY KEY,
    title      TEXT NOT NULL,
    mode       TEXT NOT NULL CHECK (mode IN ('chat', 'agent')),
    engine     TEXT,
    model      TEXT,
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL
);
CREATE INDEX conversations_updated ON conversations (updated_at DESC);
CREATE TABLE messages (
    conversation_id TEXT NOT NULL REFERENCES conversations (id) ON DELETE CASCADE,
    seq             INTEGER NOT NULL,
    role            TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
    content         TEXT NOT NULL,
    created_at      INTEGER NOT NULL,
    PRIMARY KEY (conversation_id, seq)
);
";

/// v2 (03/12): a conversa pode pertencer a um projeto da memória.
const MIGRATION_V2: &str = "
ALTER TABLE conversations ADD COLUMN project_id INTEGER;
CREATE INDEX conversations_project ON conversations (project_id, updated_at DESC);
";

/// v3 (04/12): a pasta de trabalho de cada projeto, para o agente das conversas dele.
const MIGRATION_V3: &str = "
CREATE TABLE project_folders (
    project_id INTEGER PRIMARY KEY,
    workdir    TEXT NOT NULL
);
";

/// v4 (05/12): os anexos de imagem das mensagens. Apagar a conversa apaga as mensagens, e apagar
/// a mensagem apaga os anexos e os quadros deles (em cascata).
const MIGRATION_V4: &str = "
CREATE TABLE attachments (
    conversation_id TEXT NOT NULL,
    seq             INTEGER NOT NULL,
    idx             INTEGER NOT NULL,
    kind            TEXT NOT NULL CHECK (kind IN ('image', 'video')),
    name            TEXT NOT NULL,
    thumb_mime      TEXT NOT NULL,
    thumb           BLOB NOT NULL,
    PRIMARY KEY (conversation_id, seq, idx),
    FOREIGN KEY (conversation_id, seq) REFERENCES messages (conversation_id, seq) ON DELETE CASCADE
);
CREATE TABLE attachment_frames (
    conversation_id TEXT NOT NULL,
    seq             INTEGER NOT NULL,
    idx             INTEGER NOT NULL,
    frame           INTEGER NOT NULL,
    mime            TEXT NOT NULL,
    data            BLOB NOT NULL,
    at_ms           INTEGER,
    PRIMARY KEY (conversation_id, seq, idx, frame),
    FOREIGN KEY (conversation_id, seq, idx)
        REFERENCES attachments (conversation_id, seq, idx) ON DELETE CASCADE
);
";

/// Modo em que a conversa acontece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversationMode {
    Chat,
    Agent,
}

impl ConversationMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Agent => "agent",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s {
            "chat" => Ok(Self::Chat),
            "agent" => Ok(Self::Agent),
            outro => bail!("Modo de conversa desconhecido no banco: {outro}."),
        }
    }
}

/// Quem escreveu a mensagem.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageRole {
    User,
    Assistant,
}

impl MessageRole {
    fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s {
            "user" => Ok(Self::User),
            "assistant" => Ok(Self::Assistant),
            outro => bail!("Papel de mensagem desconhecido no banco: {outro}."),
        }
    }
}

/// Tipo de anexo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentKind {
    /// Uma foto: um quadro só.
    Image,
    /// Um vídeo: os quadros tirados dele, em ordem.
    Video,
}

impl AttachmentKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s {
            "image" => Ok(Self::Image),
            "video" => Ok(Self::Video),
            outro => bail!("Tipo de anexo desconhecido no banco: {outro}."),
        }
    }
}

/// Uma imagem guardada: o tipo (`image/jpeg`) e os bytes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredImage {
    pub mime: String,
    pub data: Vec<u8>,
    /// Momento do quadro no vídeo, em milissegundos.
    pub at_ms: Option<i64>,
}

/// Um anexo de mensagem: o que vai para o modelo (`frames`) e a miniatura da interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MessageAttachment {
    pub kind: AttachmentKind,
    /// Nome do arquivo, sem a pasta.
    pub name: String,
    pub thumb: StoredImage,
    pub frames: Vec<StoredImage>,
}

/// Dados para criar uma conversa. O id vem de quem chama (a UI).
#[derive(Clone, Debug)]
pub struct NewConversation {
    pub id: String,
    pub title: String,
    pub mode: ConversationMode,
    /// Id do motor (modo agente).
    pub engine: Option<String>,
    pub model: Option<String>,
    /// Projeto da memória a que a conversa pertence.
    pub project_id: Option<i64>,
}

/// Uma conversa, sem as mensagens. Os tempos são em milissegundos Unix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub mode: ConversationMode,
    pub engine: Option<String>,
    pub model: Option<String>,
    pub project_id: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// Uma mensagem. `seq` começa em 1 e cresce de um em um dentro da conversa.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredMessage {
    pub seq: i64,
    pub role: MessageRole,
    pub content: String,
    pub created_at: i64,
    /// Os anexos, na ordem em que foram enviados.
    pub attachments: Vec<MessageAttachment>,
}

/// Conversa com as mensagens em ordem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConversationWithMessages {
    pub conversation: Conversation,
    pub messages: Vec<StoredMessage>,
}

/// Uma fala de uma conversa espelhada: o papel, o texto e quando foi dita (ms Unix).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirroredMessage {
    pub role: MessageRole,
    pub content: String,
    pub created_at: i64,
}

/// Uma conversa de chat que mora em outra interface (o Llama Chat) e é copiada para cá como
/// está nela agora. A cópia substitui o título e as falas anteriores; o projeto dado aqui fica.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MirroredConversation {
    pub id: String,
    pub title: String,
    pub model: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages: Vec<MirroredMessage>,
}

/// Banco das conversas.
pub struct ConversationStore {
    conn: Mutex<Connection>,
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn validate_id(id: &str) -> Result<()> {
    if id.trim().is_empty() {
        bail!("O id da conversa não pode ser vazio.");
    }
    if id.len() > MAX_ID_LEN {
        bail!("O id da conversa passa de {MAX_ID_LEN} bytes.");
    }
    Ok(())
}

fn row_to_conversation(row: &rusqlite::Row<'_>) -> rusqlite::Result<(Conversation, String)> {
    let mode: String = row.get(2)?;
    Ok((
        Conversation {
            id: row.get(0)?,
            title: row.get(1)?,
            mode: ConversationMode::Chat,
            engine: row.get(3)?,
            model: row.get(4)?,
            created_at: row.get(5)?,
            updated_at: row.get(6)?,
            project_id: row.get(7)?,
        },
        mode,
    ))
}

fn finish(parts: (Conversation, String)) -> Result<Conversation> {
    let (mut c, mode) = parts;
    c.mode = ConversationMode::parse(&mode)?;
    Ok(c)
}

const CONVERSATION_COLS: &str =
    "id, title, mode, engine, model, created_at, updated_at, project_id";

/// Lê os anexos da conversa e os põe nas mensagens deles.
fn load_attachments(conn: &Connection, id: &str, messages: &mut [StoredMessage]) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT seq, idx, kind, name, thumb_mime, thumb FROM attachments
         WHERE conversation_id = ?1 ORDER BY seq, idx",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, Vec<u8>>(5)?,
        ))
    })?;
    let mut found: Vec<(i64, i64, MessageAttachment)> = Vec::new();
    for row in rows {
        let (seq, idx, kind, name, thumb_mime, thumb) = row?;
        found.push((
            seq,
            idx,
            MessageAttachment {
                kind: AttachmentKind::parse(&kind)?,
                name,
                thumb: StoredImage {
                    mime: thumb_mime,
                    data: thumb,
                    at_ms: None,
                },
                frames: Vec::new(),
            },
        ));
    }
    if found.is_empty() {
        return Ok(());
    }
    let mut stmt = conn.prepare(
        "SELECT seq, idx, mime, data, at_ms FROM attachment_frames
         WHERE conversation_id = ?1 ORDER BY seq, idx, frame",
    )?;
    let rows = stmt.query_map([id], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, i64>(1)?,
            StoredImage {
                mime: r.get(2)?,
                data: r.get(3)?,
                at_ms: r.get(4)?,
            },
        ))
    })?;
    for row in rows {
        let (seq, idx, image) = row?;
        if let Some((_, _, attachment)) = found.iter_mut().find(|(s, i, _)| *s == seq && *i == idx)
        {
            attachment.frames.push(image);
        }
    }
    for (seq, _, attachment) in found {
        if let Some(message) = messages.iter_mut().find(|m| m.seq == seq) {
            message.attachments.push(attachment);
        }
    }
    Ok(())
}

impl ConversationStore {
    /// Caminho padrão: `conversas.db` na pasta de dados do app, ao lado do `settings.toml`.
    pub fn default_path() -> Option<PathBuf> {
        crate::app_dirs::data_dir().map(|dir| dir.join("conversas.db"))
    }

    /// Abre (ou cria) o banco e aplica as migrações. Recusa um arquivo chamado `memoria.db`.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.eq_ignore_ascii_case("memoria.db") {
            bail!("As conversas não podem ficar no memoria.db.");
        }
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)
                .with_context(|| format!("Não consegui criar {}.", dir.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("Não consegui abrir {}.", path.display()))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA secure_delete = ON;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            bail!("O conversas.db é de uma versão mais nova do app (esquema {version}).");
        }
        if version < 1 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_V1} PRAGMA user_version = 1; COMMIT;"
            ))
            .context("Falha ao criar o esquema das conversas.")?;
        }
        if version < 2 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_V2} PRAGMA user_version = 2; COMMIT;"
            ))
            .context("Falha ao atualizar o esquema das conversas (projetos).")?;
        }
        if version < 3 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_V3} PRAGMA user_version = 3; COMMIT;"
            ))
            .context("Falha ao atualizar o esquema das conversas (pastas dos projetos).")?;
        }
        if version < 4 {
            conn.execute_batch(&format!(
                "BEGIN; {MIGRATION_V4} PRAGMA user_version = 4; COMMIT;"
            ))
            .context("Falha ao atualizar o esquema das conversas (anexos).")?;
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Cria a conversa. Erro se o id já existe.
    pub fn create(&self, new: &NewConversation) -> Result<Conversation> {
        validate_id(&new.id)?;
        let now = now_ms();
        let conn = self.lock();
        conn.execute(
            "INSERT INTO conversations
                (id, title, mode, engine, model, created_at, updated_at, project_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
            params![
                new.id,
                new.title,
                new.mode.as_str(),
                new.engine,
                new.model,
                now,
                new.project_id
            ],
        )
        .map_err(|e| match e {
            rusqlite::Error::SqliteFailure(f, _)
                if f.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                anyhow!("Já existe uma conversa com o id {}.", new.id)
            }
            outro => anyhow!(outro).context("Falha ao criar a conversa."),
        })?;
        Ok(Conversation {
            id: new.id.clone(),
            title: new.title.clone(),
            mode: new.mode,
            engine: new.engine.clone(),
            model: new.model.clone(),
            project_id: new.project_id,
            created_at: now,
            updated_at: now,
        })
    }

    /// Acrescenta uma mensagem ao fim e atualiza o `updated_at`. Erro se a conversa não existe.
    pub fn append_message(
        &self,
        conversation_id: &str,
        role: MessageRole,
        content: &str,
    ) -> Result<StoredMessage> {
        self.append_message_with(conversation_id, role, content, &[])
    }

    /// Como [`append_message`](Self::append_message), com anexos, tudo numa transação só.
    pub fn append_message_with(
        &self,
        conversation_id: &str,
        role: MessageRole,
        content: &str,
        attachments: &[MessageAttachment],
    ) -> Result<StoredMessage> {
        validate_id(conversation_id)?;
        let now = now_ms();
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let exists = tx
            .query_row(
                "SELECT 1 FROM conversations WHERE id = ?1",
                [conversation_id],
                |_| Ok(()),
            )
            .optional()?
            .is_some();
        if !exists {
            bail!("A conversa {conversation_id} não existe.");
        }
        let seq: i64 = tx.query_row(
            "SELECT COALESCE(MAX(seq), 0) + 1 FROM messages WHERE conversation_id = ?1",
            [conversation_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO messages (conversation_id, seq, role, content, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![conversation_id, seq, role.as_str(), content, now],
        )?;
        for (idx, attachment) in attachments.iter().enumerate() {
            tx.execute(
                "INSERT INTO attachments
                    (conversation_id, seq, idx, kind, name, thumb_mime, thumb)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    conversation_id,
                    seq,
                    idx as i64,
                    attachment.kind.as_str(),
                    attachment.name,
                    attachment.thumb.mime,
                    attachment.thumb.data
                ],
            )?;
            for (frame, image) in attachment.frames.iter().enumerate() {
                tx.execute(
                    "INSERT INTO attachment_frames
                        (conversation_id, seq, idx, frame, mime, data, at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        conversation_id,
                        seq,
                        idx as i64,
                        frame as i64,
                        image.mime,
                        image.data,
                        image.at_ms
                    ],
                )?;
            }
        }
        tx.execute(
            "UPDATE conversations SET updated_at = ?2 WHERE id = ?1",
            params![conversation_id, now],
        )?;
        tx.commit()?;
        Ok(StoredMessage {
            seq,
            role,
            content: content.to_owned(),
            created_at: now,
            attachments: attachments.to_vec(),
        })
    }

    /// Conversas mais recentes primeiro (por `updated_at`), até `limit`. As de id que começa por
    /// `skip_prefix` (vazio = nenhuma) saem na consulta, antes do limite.
    pub fn list_recent(&self, limit: usize, skip_prefix: &str) -> Result<Vec<Conversation>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {CONVERSATION_COLS} FROM conversations
             WHERE (?2 = '' OR substr(id, 1, length(?2)) <> ?2)
             ORDER BY updated_at DESC, rowid DESC LIMIT ?1"
        ))?;
        let rows = stmt.query_map(params![limit as i64, skip_prefix], row_to_conversation)?;
        rows.map(|r| finish(r?)).collect()
    }

    /// Lê a conversa com as mensagens em ordem. `None` se não existe.
    pub fn get(&self, id: &str) -> Result<Option<ConversationWithMessages>> {
        let conn = self.lock();
        let Some(parts) = conn
            .query_row(
                &format!("SELECT {CONVERSATION_COLS} FROM conversations WHERE id = ?1"),
                [id],
                row_to_conversation,
            )
            .optional()?
        else {
            return Ok(None);
        };
        let conversation = finish(parts)?;
        let mut stmt = conn.prepare(
            "SELECT seq, role, content, created_at FROM messages
             WHERE conversation_id = ?1 ORDER BY seq",
        )?;
        let rows = stmt.query_map([id], |r| {
            Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get(3)?))
        })?;
        let mut messages = Vec::new();
        for row in rows {
            let (seq, role, content, created_at) = row?;
            messages.push(StoredMessage {
                seq,
                role: MessageRole::parse(&role)?,
                content,
                created_at,
                attachments: Vec::new(),
            });
        }
        load_attachments(&conn, id, &mut messages)?;
        Ok(Some(ConversationWithMessages {
            conversation,
            messages,
        }))
    }

    /// Troca o título. Não mexe no `updated_at`. Erro se a conversa não existe.
    pub fn rename(&self, id: &str, title: &str) -> Result<()> {
        let n = self.lock().execute(
            "UPDATE conversations SET title = ?2 WHERE id = ?1",
            params![id, title],
        )?;
        if n == 0 {
            bail!("A conversa {id} não existe.");
        }
        Ok(())
    }

    /// Apaga a conversa e as mensagens. Devolve `false`, sem erro, se ela não existia.
    pub fn delete(&self, id: &str) -> Result<bool> {
        let n = self
            .lock()
            .execute("DELETE FROM conversations WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    /// As conversas de um projeto, mais recentes primeiro, até `limit`. `skip_prefix` como em
    /// [`list_recent`](Self::list_recent).
    pub fn list_by_project(
        &self,
        project_id: i64,
        limit: usize,
        skip_prefix: &str,
    ) -> Result<Vec<Conversation>> {
        let conn = self.lock();
        let mut stmt = conn.prepare(&format!(
            "SELECT {CONVERSATION_COLS} FROM conversations WHERE project_id = ?1
             AND (?3 = '' OR substr(id, 1, length(?3)) <> ?3)
             ORDER BY updated_at DESC, rowid DESC LIMIT ?2"
        ))?;
        let rows = stmt.query_map(
            params![project_id, limit as i64, skip_prefix],
            row_to_conversation,
        )?;
        rows.map(|r| finish(r?)).collect()
    }

    /// Põe a conversa num projeto, ou a tira (`None`). Não mexe no `updated_at`. Erro se a
    /// conversa não existe; quem chama confere se o projeto existe.
    pub fn set_project(&self, id: &str, project_id: Option<i64>) -> Result<Conversation> {
        let conn = self.lock();
        let n = conn.execute(
            "UPDATE conversations SET project_id = ?2 WHERE id = ?1",
            params![id, project_id],
        )?;
        if n == 0 {
            bail!("A conversa {id} não existe.");
        }
        let parts = conn.query_row(
            &format!("SELECT {CONVERSATION_COLS} FROM conversations WHERE id = ?1"),
            [id],
            row_to_conversation,
        )?;
        finish(parts)
    }

    /// Tira do projeto todas as conversas dele e esquece a pasta dele (o projeto foi apagado).
    /// Devolve quantas conversas eram.
    pub fn unlink_project(&self, project_id: i64) -> Result<usize> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM project_folders WHERE project_id = ?1",
            [project_id],
        )?;
        Ok(conn.execute(
            "UPDATE conversations SET project_id = NULL WHERE project_id = ?1",
            [project_id],
        )?)
    }

    /// Grava a cópia de uma conversa de outra interface: cria a conversa (modo chat) ou troca o
    /// título e as falas dela pelos de agora, numa transação só. Uma conversa de agente com o
    /// mesmo id não é tocada (erro).
    pub fn mirror(&self, mirrored: &MirroredConversation) -> Result<()> {
        validate_id(&mirrored.id)?;
        let mut conn = self.lock();
        let tx = conn.transaction()?;
        let mode: Option<String> = tx
            .query_row(
                "SELECT mode FROM conversations WHERE id = ?1",
                [&mirrored.id],
                |r| r.get(0),
            )
            .optional()?;
        match mode.as_deref() {
            None => {
                tx.execute(
                    "INSERT INTO conversations
                        (id, title, mode, engine, model, created_at, updated_at, project_id)
                     VALUES (?1, ?2, 'chat', NULL, ?3, ?4, ?5, NULL)",
                    params![
                        mirrored.id,
                        mirrored.title,
                        mirrored.model,
                        mirrored.created_at,
                        mirrored.updated_at
                    ],
                )?;
            }
            Some("chat") => {
                tx.execute(
                    "UPDATE conversations
                     SET title = ?2, model = COALESCE(?3, model), updated_at = ?4
                     WHERE id = ?1",
                    params![
                        mirrored.id,
                        mirrored.title,
                        mirrored.model,
                        mirrored.updated_at
                    ],
                )?;
                tx.execute(
                    "DELETE FROM messages WHERE conversation_id = ?1",
                    [&mirrored.id],
                )?;
            }
            Some(_) => bail!("A conversa {} é de agente.", mirrored.id),
        }
        for (i, message) in mirrored.messages.iter().enumerate() {
            tx.execute(
                "INSERT INTO messages (conversation_id, seq, role, content, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    mirrored.id,
                    i as i64 + 1,
                    message.role.as_str(),
                    message.content,
                    message.created_at
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// A pasta de trabalho do projeto, se ele tem uma.
    pub fn project_workdir(&self, project_id: i64) -> Result<Option<String>> {
        Ok(self
            .lock()
            .query_row(
                "SELECT workdir FROM project_folders WHERE project_id = ?1",
                [project_id],
                |r| r.get(0),
            )
            .optional()?)
    }

    /// Grava a pasta de trabalho do projeto, ou a apaga (`None`, e o agente volta à pasta das
    /// configurações). Quem chama confere se o projeto e a pasta existem.
    pub fn set_project_workdir(&self, project_id: i64, workdir: Option<&str>) -> Result<()> {
        let conn = self.lock();
        match workdir.map(str::trim).filter(|w| !w.is_empty()) {
            Some(folder) => conn.execute(
                "INSERT INTO project_folders (project_id, workdir) VALUES (?1, ?2)
                 ON CONFLICT (project_id) DO UPDATE SET workdir = excluded.workdir",
                params![project_id, folder],
            )?,
            None => conn.execute(
                "DELETE FROM project_folders WHERE project_id = ?1",
                [project_id],
            )?,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_keeps_its_folder_until_it_is_cleared_or_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConversationStore::open(dir.path().join("conversas.db")).unwrap();
        assert_eq!(store.project_workdir(7).unwrap(), None);
        store
            .set_project_workdir(7, Some(r"C:\projetos\site"))
            .unwrap();
        store
            .set_project_workdir(8, Some(r"C:\projetos\api"))
            .unwrap();
        store
            .set_project_workdir(7, Some(r"C:\projetos\site-novo"))
            .unwrap();
        assert_eq!(
            store.project_workdir(7).unwrap().as_deref(),
            Some(r"C:\projetos\site-novo")
        );
        store.set_project_workdir(7, Some("   ")).unwrap();
        assert_eq!(store.project_workdir(7).unwrap(), None);
        store.unlink_project(8).unwrap();
        assert_eq!(store.project_workdir(8).unwrap(), None);
    }

    fn new_conv(id: &str) -> NewConversation {
        NewConversation {
            id: id.into(),
            title: format!("Conversa {id}"),
            mode: ConversationMode::Chat,
            engine: None,
            model: Some("m1".into()),
            project_id: None,
        }
    }

    fn open_tmp() -> (tempfile::TempDir, PathBuf, ConversationStore) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conversas.db");
        let store = ConversationStore::open(&path).unwrap();
        (dir, path, store)
    }

    #[test]
    fn roundtrip_survives_reopen() {
        let (_d, path, store) = open_tmp();
        let mut n = new_conv("a");
        n.mode = ConversationMode::Agent;
        n.engine = Some("opencode".into());
        let created = store.create(&n).unwrap();
        store.append_message("a", MessageRole::User, "oi").unwrap();
        store
            .append_message("a", MessageRole::Assistant, "olá")
            .unwrap();
        drop(store);

        let store = ConversationStore::open(&path).unwrap();
        let got = store.get("a").unwrap().unwrap();
        assert_eq!(got.conversation.mode, ConversationMode::Agent);
        assert_eq!(got.conversation.engine.as_deref(), Some("opencode"));
        assert_eq!(got.conversation.model.as_deref(), Some("m1"));
        assert_eq!(got.conversation.created_at, created.created_at);
        assert_eq!(got.messages.len(), 2);
        assert_eq!(got.messages[0].role, MessageRole::User);
        assert_eq!(got.messages[1].content, "olá");
        assert!(store.get("zzz").unwrap().is_none());
    }

    #[test]
    fn seq_grows_and_messages_are_ordered() {
        let (_d, _p, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        for i in 0..5 {
            let m = store
                .append_message("a", MessageRole::User, &format!("m{i}"))
                .unwrap();
            assert_eq!(m.seq, i + 1);
        }
        let got = store.get("a").unwrap().unwrap();
        let seqs: Vec<_> = got.messages.iter().map(|m| m.seq).collect();
        assert_eq!(seqs, [1, 2, 3, 4, 5]);
        assert_eq!(got.messages[4].content, "m4");
    }

    #[test]
    fn skipped_prefix_leaves_the_query_before_the_limit() {
        let (_d, _p, store) = open_tmp();
        store.create(&new_conv("app-1")).unwrap();
        for id in ["llama-1", "llama-2", "llama-3"] {
            std::thread::sleep(std::time::Duration::from_millis(3));
            store.create(&new_conv(id)).unwrap();
        }
        let ids = |list: Vec<Conversation>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(store.list_recent(2, "llama-").unwrap()), ["app-1"]);
        assert_eq!(store.list_recent(2, "").unwrap().len(), 2);
        store.set_project("llama-1", Some(5)).unwrap();
        store.set_project("app-1", Some(5)).unwrap();
        assert_eq!(
            ids(store.list_by_project(5, 1, "llama-").unwrap()),
            ["app-1"]
        );
    }

    #[test]
    fn recent_order_and_limit() {
        let (_d, _p, store) = open_tmp();
        for id in ["a", "b", "c"] {
            store.create(&new_conv(id)).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        // "a" recebe mensagem por último e vira a mais recente.
        store.append_message("a", MessageRole::User, "x").unwrap();
        let ids: Vec<_> = store
            .list_recent(10, "")
            .unwrap()
            .into_iter()
            .map(|c| c.id)
            .collect();
        assert_eq!(ids, ["a", "c", "b"]);
        assert_eq!(store.list_recent(2, "").unwrap().len(), 2);
        assert!(store.list_recent(0, "").unwrap().is_empty());
    }

    #[test]
    fn rename_works_and_fails_for_missing() {
        let (_d, _p, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        store.rename("a", "Novo").unwrap();
        assert_eq!(store.get("a").unwrap().unwrap().conversation.title, "Novo");
        assert!(store.rename("nada", "x").is_err());
    }

    #[test]
    fn delete_removes_rows_and_is_idempotent() {
        let (_d, path, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        store.create(&new_conv("b")).unwrap();
        store.append_message("a", MessageRole::User, "x").unwrap();
        store.append_message("b", MessageRole::User, "y").unwrap();
        assert!(store.delete("a").unwrap());
        assert!(!store.delete("a").unwrap());
        assert!(!store.delete("nunca-existiu").unwrap());

        let raw = Connection::open(&path).unwrap();
        let count = |sql: &str| -> i64 { raw.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(
            count("SELECT COUNT(*) FROM conversations WHERE id = 'a'"),
            0
        );
        assert_eq!(
            count("SELECT COUNT(*) FROM messages WHERE conversation_id = 'a'"),
            0
        );
        assert_eq!(count("SELECT COUNT(*) FROM messages"), 1);
    }

    #[test]
    fn secure_delete_is_on() {
        let (_d, _p, store) = open_tmp();
        let v: i64 = store
            .lock()
            .query_row("PRAGMA secure_delete", [], |r| r.get(0))
            .unwrap();
        assert_eq!(v, 1);
    }

    #[test]
    fn invalid_ids_are_rejected() {
        let (_d, _p, store) = open_tmp();
        assert!(store.create(&new_conv("")).is_err());
        assert!(store.create(&new_conv("   ")).is_err());
        assert!(
            store
                .create(&new_conv(&"x".repeat(MAX_ID_LEN + 1)))
                .is_err()
        );
        assert!(store.create(&new_conv(&"x".repeat(MAX_ID_LEN))).is_ok());
    }

    #[test]
    fn duplicate_id_is_an_error() {
        let (_d, _p, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        assert!(store.create(&new_conv("a")).is_err());
    }

    #[test]
    fn message_in_missing_conversation_fails() {
        let (_d, _p, store) = open_tmp();
        let err = store
            .append_message("nada", MessageRole::User, "x")
            .unwrap_err();
        assert!(err.to_string().contains("não existe"));
    }

    #[test]
    fn refuses_memoria_db() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("memoria.db");
        assert!(ConversationStore::open(&path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn default_path_ends_with_conversas_db() {
        if std::env::var_os("APPDATA").is_none() {
            return;
        }
        let p = ConversationStore::default_path().unwrap();
        assert!(p.ends_with(Path::new(crate::app_dirs::APP_ID).join("conversas.db")));
    }

    #[test]
    fn a_v1_database_is_migrated_and_keeps_its_conversations() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conversas.db");
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch(&format!(
                "BEGIN; {MIGRATION_V1} PRAGMA user_version = 1; COMMIT;
                 INSERT INTO conversations VALUES ('velha', 'De antes', 'chat', NULL, 'm1', 1, 2);
                 INSERT INTO messages VALUES ('velha', 1, 'user', 'oi', 1);"
            ))
            .unwrap();
        }
        let store = ConversationStore::open(&path).unwrap();
        let got = store.get("velha").unwrap().unwrap();
        assert_eq!(got.conversation.title, "De antes");
        assert_eq!(got.conversation.project_id, None);
        assert_eq!(got.messages.len(), 1);
        let version: i64 = store
            .lock()
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, SCHEMA_VERSION);
        // abrir de novo não tenta migrar outra vez
        drop(store);
        let store = ConversationStore::open(&path).unwrap();
        store.set_project("velha", Some(7)).unwrap();
        assert_eq!(store.list_by_project(7, 10, "").unwrap().len(), 1);
    }

    #[test]
    fn a_newer_schema_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conversas.db");
        Connection::open(&path)
            .unwrap()
            .execute_batch("PRAGMA user_version = 99;")
            .unwrap();
        let err = ConversationStore::open(&path).err().unwrap();
        assert!(err.to_string().contains("mais nova"), "{err}");
    }

    #[test]
    fn conversations_belong_to_a_project_and_can_move() {
        let (_d, _p, store) = open_tmp();
        let mut in_project = new_conv("a");
        in_project.project_id = Some(3);
        assert_eq!(store.create(&in_project).unwrap().project_id, Some(3));
        store.create(&new_conv("b")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(3));
        let mut other = new_conv("c");
        other.project_id = Some(3);
        store.create(&other).unwrap();

        let ids = |list: Vec<Conversation>| list.into_iter().map(|c| c.id).collect::<Vec<_>>();
        assert_eq!(ids(store.list_by_project(3, 10, "").unwrap()), ["c", "a"]);
        assert_eq!(store.list_by_project(3, 1, "").unwrap().len(), 1);
        assert!(store.list_by_project(4, 10, "").unwrap().is_empty());
        // a lista geral continua com todas
        assert_eq!(store.list_recent(10, "").unwrap().len(), 3);

        let before = store.get("b").unwrap().unwrap().conversation.updated_at;
        let moved = store.set_project("b", Some(3)).unwrap();
        assert_eq!(moved.project_id, Some(3));
        assert_eq!(
            moved.updated_at, before,
            "mover não conta como mensagem nova"
        );
        assert_eq!(store.set_project("a", None).unwrap().project_id, None);
        assert_eq!(ids(store.list_by_project(3, 10, "").unwrap()), ["c", "b"]);
        assert!(store.set_project("nada", Some(3)).is_err());

        assert_eq!(store.unlink_project(3).unwrap(), 2);
        assert!(store.list_by_project(3, 10, "").unwrap().is_empty());
        assert_eq!(
            store.get("c").unwrap().unwrap().conversation.project_id,
            None
        );
        assert_eq!(store.unlink_project(3).unwrap(), 0);
    }

    fn photo(name: &str, bytes: &[u8]) -> MessageAttachment {
        MessageAttachment {
            kind: AttachmentKind::Image,
            name: name.into(),
            thumb: StoredImage {
                mime: "image/jpeg".into(),
                data: vec![1, 2],
                at_ms: None,
            },
            frames: vec![StoredImage {
                mime: "image/jpeg".into(),
                data: bytes.to_vec(),
                at_ms: None,
            }],
        }
    }

    #[test]
    fn attachments_come_back_in_order_with_their_frames() {
        let (_d, path, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        let video = MessageAttachment {
            kind: AttachmentKind::Video,
            name: "praia.mp4".into(),
            thumb: StoredImage {
                mime: "image/jpeg".into(),
                data: vec![9],
                at_ms: None,
            },
            frames: (0..3)
                .map(|i| StoredImage {
                    mime: "image/jpeg".into(),
                    data: vec![i as u8; 4],
                    at_ms: Some(i * 1500),
                })
                .collect(),
        };
        let sent = store
            .append_message_with(
                "a",
                MessageRole::User,
                "o que tem aqui?",
                &[photo("gato.png", &[7, 7, 7]), video.clone()],
            )
            .unwrap();
        assert_eq!(sent.attachments.len(), 2);
        store
            .append_message("a", MessageRole::Assistant, "um gato e uma praia")
            .unwrap();
        drop(store);

        let store = ConversationStore::open(&path).unwrap();
        let got = store.get("a").unwrap().unwrap();
        assert_eq!(
            got.messages[0].attachments[0],
            photo("gato.png", &[7, 7, 7])
        );
        assert_eq!(got.messages[0].attachments[1], video);
        assert!(got.messages[1].attachments.is_empty());
    }

    #[test]
    fn deleting_the_conversation_deletes_its_attachments() {
        let (_d, path, store) = open_tmp();
        store.create(&new_conv("a")).unwrap();
        store.create(&new_conv("b")).unwrap();
        for id in ["a", "b"] {
            store
                .append_message_with(id, MessageRole::User, "", &[photo("x.jpg", &[1])])
                .unwrap();
        }
        assert!(store.delete("a").unwrap());
        let raw = Connection::open(&path).unwrap();
        let count = |sql: &str| -> i64 { raw.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT COUNT(*) FROM attachments"), 1);
        assert_eq!(count("SELECT COUNT(*) FROM attachment_frames"), 1);
        assert_eq!(
            count("SELECT COUNT(*) FROM attachments WHERE conversation_id = 'a'"),
            0
        );
    }

    #[test]
    fn a_v3_database_gains_attachments_and_keeps_its_messages() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("conversas.db");
        {
            let raw = Connection::open(&path).unwrap();
            raw.execute_batch(&format!(
                "BEGIN; {MIGRATION_V1} {MIGRATION_V2} {MIGRATION_V3} PRAGMA user_version = 3; COMMIT;
                 INSERT INTO conversations VALUES ('velha', 'De antes', 'chat', NULL, 'm1', 1, 2, NULL);
                 INSERT INTO messages VALUES ('velha', 1, 'user', 'oi', 1);"
            ))
            .unwrap();
        }
        let store = ConversationStore::open(&path).unwrap();
        let got = store.get("velha").unwrap().unwrap();
        assert_eq!(got.messages.len(), 1);
        assert!(got.messages[0].attachments.is_empty());
        store
            .append_message_with(
                "velha",
                MessageRole::User,
                "e esta?",
                &[photo("a.jpg", &[3])],
            )
            .unwrap();
        assert_eq!(
            store.get("velha").unwrap().unwrap().messages[1]
                .attachments
                .len(),
            1
        );
    }

    #[test]
    fn store_is_send_and_sync() {
        fn assert_both<T: Send + Sync>() {}
        assert_both::<ConversationStore>();
    }

    fn mirrored(id: &str, title: &str, texts: &[(MessageRole, &str)]) -> MirroredConversation {
        MirroredConversation {
            id: id.into(),
            title: title.into(),
            model: Some("qwen4".into()),
            created_at: 1_000,
            updated_at: 2_000,
            messages: texts
                .iter()
                .enumerate()
                .map(|(i, (role, content))| MirroredMessage {
                    role: *role,
                    content: (*content).into(),
                    created_at: 1_000 + i as i64,
                })
                .collect(),
        }
    }

    #[test]
    fn a_mirror_creates_the_chat_and_then_replaces_its_messages() {
        use MessageRole::{Assistant, User};
        let (_d, _p, store) = open_tmp();
        store
            .mirror(&mirrored(
                "llama-1",
                "Oi",
                &[(User, "oi"), (Assistant, "olá")],
            ))
            .unwrap();
        let got = store.get("llama-1").unwrap().unwrap();
        assert_eq!(got.conversation.mode, ConversationMode::Chat);
        assert_eq!(got.conversation.title, "Oi");
        assert_eq!(got.conversation.created_at, 1_000);
        assert_eq!(got.conversation.updated_at, 2_000);
        assert_eq!(got.messages.len(), 2);

        // o usuário pôs a conversa num projeto aqui; a próxima cópia não o tira
        store.set_project("llama-1", Some(4)).unwrap();
        let mut next = mirrored(
            "llama-1",
            "Saudação",
            &[(User, "oi"), (Assistant, "olá de novo"), (User, "tchau")],
        );
        next.updated_at = 3_000;
        next.model = None;
        store.mirror(&next).unwrap();
        let got = store.get("llama-1").unwrap().unwrap();
        assert_eq!(got.conversation.title, "Saudação");
        assert_eq!(got.conversation.project_id, Some(4));
        assert_eq!(got.conversation.model.as_deref(), Some("qwen4"));
        assert_eq!(got.conversation.updated_at, 3_000);
        let texts: Vec<_> = got.messages.iter().map(|m| m.content.as_str()).collect();
        assert_eq!(texts, ["oi", "olá de novo", "tchau"]);
        assert_eq!(got.messages[2].seq, 3);
    }

    #[test]
    fn a_mirror_never_touches_an_agent_conversation() {
        let (_d, _p, store) = open_tmp();
        let mut agent = new_conv("llama-2");
        agent.mode = ConversationMode::Agent;
        store.create(&agent).unwrap();
        store
            .append_message("llama-2", MessageRole::User, "tarefa")
            .unwrap();
        assert!(
            store
                .mirror(&mirrored("llama-2", "x", &[(MessageRole::User, "outra")]))
                .is_err()
        );
        let got = store.get("llama-2").unwrap().unwrap();
        assert_eq!(got.messages[0].content, "tarefa");
    }
}
