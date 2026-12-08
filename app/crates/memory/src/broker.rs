//! Corretor de concessões: a ponte MCP pede ao app, por pipe nomeado do Windows, a permissão
//! de cada leitura da memória. Tudo falha fechado: qualquer dúvida vira `deny`.
//!
//! O pipe só abre para o usuário dono do processo (veja `pipe_security`).
//!
//! Protocolo (uma linha JSON por mensagem, UTF-8, no máximo 16 KiB por linha):
//!
//! ```text
//! -> {"v":1,"token":"...","session_id":"s1","subject":"opencode/qwen",
//!     "scope":"memories","action":"memoria_buscar","query":"bolo","notify_delivery":true}
//! <- {"decision":"allow_once","audit_id":42}  (ou "allow_session", ou {"decision":"deny","reason":"..."})
//! -> {"v":1,"type":"delivered","token":"...","session_id":"s1","audit_id":42,"result_ids":["7","9"]}
//! <- {"ack":"delivered"}                      (ou {"ack":"ignored"})
//! ```
//!
//! O app registra cada sessão em um [`SessionRegistry`] (que gera o token) e passa o token ao
//! motor por variável de ambiente. Token desconhecido ou de outra sessão é negado e auditado.
//!
//! O aviso `delivered` é opcional e aditivo: a ponte o manda, na mesma conexão, depois de devolver
//! o resultado ao agente. Ele nunca é uma permissão: só preenche `result_ids` da linha de uma
//! permissão que este mesmo corretor deu nesta conexão, uma vez, e nunca cria nem altera uma
//! decisão. Quem avisou que mandaria (`notify_delivery`) e não mandou, ou mandou um aviso
//! recusado, deixa no fim da conexão uma linha `delivery_unconfirmed` na auditoria. Clientes
//! antigos, sem esses campos, funcionam como antes.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tokio::io::{
    AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader, ReadHalf, WriteHalf, split,
};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};

use crate::pipe_security::PipeSecurity;
use crate::{AuditEntry, MemoryStore, Scope};

/// Versão do protocolo.
pub const PROTOCOL_VERSION: u32 = 1;
/// Tempo padrão que o usuário tem para responder a um pedido.
pub const DEFAULT_DECIDE_TIMEOUT: Duration = Duration::from_secs(120);

const MAX_LINE_BYTES: usize = 16 * 1024;
const CLIENT_EXTRA_WAIT: Duration = Duration::from_secs(10);
/// Quanto a ponte espera a confirmação do aviso de entrega (a leitura já aconteceu).
const DELIVERY_ACK_WAIT: Duration = Duration::from_secs(2);
const ERROR_PIPE_BUSY: i32 = 231;
/// Permissões por conexão que ainda esperam o aviso de entrega.
const MAX_PENDING_PER_CONNECTION: usize = 16;
/// Ids entregues que vão para a auditoria (o resto é cortado, com reticências).
pub const MAX_DELIVERED_IDS: usize = 100;

/// Caminho completo do pipe a partir de um nome curto.
pub fn pipe_path(name: &str) -> String {
    format!(r"\\.\pipe\{name}")
}

/// Resposta do corretor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    /// Vale só para este pedido.
    AllowOnce,
    /// Vale para este escopo até a sessão acabar.
    AllowSession,
    /// Negado.
    Deny,
}

impl Decision {
    /// `true` para as duas formas de permissão.
    pub fn is_allowed(self) -> bool {
        !matches!(self, Decision::Deny)
    }
}

/// Pedido da ponte ao app.
#[derive(Clone, Serialize, Deserialize)]
pub struct GrantRequest {
    /// Versão do protocolo (precisa ser [`PROTOCOL_VERSION`]).
    pub v: u32,
    /// Segredo da sessão.
    pub token: String,
    /// Sessão do motor.
    pub session_id: String,
    /// Quem pede (motor/modelo).
    pub subject: String,
    /// O que quer ler.
    pub scope: Scope,
    /// Ferramenta chamada (por exemplo `memoria_buscar`).
    pub action: String,
    /// Consulta ou identificador pedido.
    pub query: String,
    /// A ponte promete mandar o aviso de entrega ([`GrantClient::delivered`]) depois da leitura.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub notify_delivery: bool,
}

impl GrantRequest {
    /// Monta um pedido na versão atual do protocolo.
    pub fn new(
        token: &str,
        session_id: &str,
        subject: &str,
        scope: Scope,
        action: &str,
        query: &str,
    ) -> Self {
        Self {
            v: PROTOCOL_VERSION,
            token: token.to_owned(),
            session_id: session_id.to_owned(),
            subject: subject.to_owned(),
            scope,
            action: action.to_owned(),
            query: query.to_owned(),
            notify_delivery: false,
        }
    }

    /// Avisa o corretor de que a ponte mandará o aviso de entrega depois da leitura.
    pub fn with_delivery_notice(mut self) -> Self {
        self.notify_delivery = true;
        self
    }
}

impl fmt::Debug for GrantRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GrantRequest")
            .field("v", &self.v)
            .field("token", &"<oculto>")
            .field("session_id", &self.session_id)
            .field("subject", &self.subject)
            .field("scope", &self.scope)
            .field("action", &self.action)
            .field("query", &self.query)
            .field("notify_delivery", &self.notify_delivery)
            .finish()
    }
}

/// Resposta do app à ponte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrantReply {
    /// A decisão.
    pub decision: Decision,
    /// Motivo, quando negado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Linha da auditoria desta permissão. Só vem quando o pedido tinha `notify_delivery`;
    /// serve para o aviso de entrega.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_id: Option<i64>,
}

impl GrantReply {
    fn deny(reason: &str) -> Self {
        Self {
            decision: Decision::Deny,
            reason: Some(reason.to_owned()),
            audit_id: None,
        }
    }
}

/// Aviso "entregue": a ponte devolveu o resultado ao agente. Não é uma permissão.
#[derive(Serialize, Deserialize)]
struct DeliveredNotice {
    v: u32,
    #[serde(rename = "type")]
    kind: String,
    token: String,
    session_id: String,
    audit_id: i64,
    #[serde(default)]
    result_ids: Vec<String>,
}

const DELIVERED: &str = "delivered";

/// Resposta ao aviso de entrega. Deliberadamente sem o campo `decision`: não pode ser lida como
/// uma permissão.
#[derive(Serialize, Deserialize)]
struct Ack {
    ack: String,
}

impl Ack {
    fn new(ack: &str) -> Self {
        Self {
            ack: ack.to_owned(),
        }
    }
}

/// O que sai do corretor: a resposta a um pedido ou a um aviso.
#[derive(Serialize)]
#[serde(untagged)]
enum Outgoing {
    Grant(GrantReply),
    Ack(Ack),
}

/// O que o corretor entende de uma linha.
enum Incoming {
    Grant(GrantRequest),
    Delivered(DeliveredNotice),
    Malformed,
}

fn parse(line: &[u8]) -> Incoming {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(line) else {
        return Incoming::Malformed;
    };
    match value.get("type") {
        None => match serde_json::from_value::<GrantRequest>(value) {
            Ok(r) if r.v == PROTOCOL_VERSION => Incoming::Grant(r),
            _ => Incoming::Malformed,
        },
        Some(serde_json::Value::String(t)) if t == DELIVERED => {
            match serde_json::from_value::<DeliveredNotice>(value) {
                Ok(n) if n.v == PROTOCOL_VERSION => Incoming::Delivered(n),
                _ => Incoming::Malformed,
            }
        }
        Some(_) => Incoming::Malformed,
    }
}

/// O que quem decide (a interface do app) vê de um pedido. Não inclui o token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrantQuery {
    /// Sessão do motor.
    pub session_id: String,
    /// Quem pede.
    pub subject: String,
    /// O que quer ler.
    pub scope: Scope,
    /// Ferramenta chamada.
    pub action: String,
    /// Consulta ou identificador pedido.
    pub query: String,
}

/// Quem decide: o app mostra um aviso ao usuário; os testes usam um falso.
pub trait GrantDecider: Send + Sync + 'static {
    /// Decide um pedido. O corretor aplica o prazo e nega se estourar.
    fn decide(&self, query: &GrantQuery) -> impl Future<Output = Decision> + Send;
}

#[derive(Debug)]
struct SessionEntry {
    token: String,
    scopes: HashSet<Scope>,
}

/// Sessões ativas, seus tokens e os escopos já liberados "para a sessão".
#[derive(Debug, Clone, Default)]
pub struct SessionRegistry {
    inner: Arc<Mutex<HashMap<String, SessionEntry>>>,
}

impl SessionRegistry {
    /// Cria um registro vazio.
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, SessionEntry>> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Registra a sessão e devolve o token novo (256 bits aleatórios, em hexadecimal).
    /// Registrar de novo uma sessão existente troca o token e apaga as liberações.
    pub fn register(&self, session_id: &str) -> String {
        let bytes: [u8; 32] = rand::random();
        let token: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        self.lock().insert(
            session_id.to_owned(),
            SessionEntry {
                token: token.clone(),
                scopes: HashSet::new(),
            },
        );
        token
    }

    /// Encerra a sessão: o token deixa de valer e as liberações somem.
    pub fn revoke(&self, session_id: &str) {
        self.lock().remove(session_id);
    }

    fn verify(&self, session_id: &str, token: &str) -> bool {
        self.lock()
            .get(session_id)
            .is_some_and(|e| constant_time_eq(e.token.as_bytes(), token.as_bytes()))
    }

    fn is_granted(&self, session_id: &str, scope: Scope) -> bool {
        self.lock()
            .get(session_id)
            .is_some_and(|e| e.scopes.contains(&scope))
    }

    /// `false` se a sessão já não existe.
    fn grant(&self, session_id: &str, scope: Scope) -> bool {
        match self.lock().get_mut(session_id) {
            Some(e) => {
                e.scopes.insert(scope);
                true
            }
            None => false,
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

struct Ctx<D> {
    registry: SessionRegistry,
    decider: Arc<D>,
    audit: Arc<MemoryStore>,
    timeout: Duration,
}

/// Estado de uma conexão: as permissões que ela recebeu e cujo aviso de entrega ainda não veio.
/// Só o corretor mexe aqui; o aviso só vale para um id que está nesta lista.
#[derive(Default)]
struct ConnState {
    /// Id da linha da auditoria -> a linha (para a sessão e para o registro de "não confirmado").
    awaiting: BTreeMap<i64, AuditEntry>,
}

fn entry_of(req: &GrantRequest, decision: &str) -> AuditEntry {
    AuditEntry {
        session_id: req.session_id.clone(),
        subject: req.subject.clone(),
        scope: req.scope.as_str().to_owned(),
        action: req.action.clone(),
        query: req.query.clone(),
        result_ids: String::new(),
        decision: decision.to_owned(),
    }
}

/// Junta os ids para a coluna `result_ids` (separados por vírgula, no máximo [`MAX_DELIVERED_IDS`]).
fn join_ids(ids: &[String]) -> String {
    let mut out: Vec<String> = ids
        .iter()
        .take(MAX_DELIVERED_IDS)
        .map(|i| i.replace(',', "_"))
        .collect();
    if ids.len() > MAX_DELIVERED_IDS {
        out.push("…".to_owned());
    }
    out.join(",")
}

impl<D> Ctx<D> {
    /// Grava na auditoria e devolve o id da linha. `None` se não conseguiu (e então o pedido
    /// deve ser negado).
    fn audit(&self, req: Option<&GrantRequest>, decision: &str) -> Option<i64> {
        let entry = match req {
            Some(r) => entry_of(r, decision),
            None => AuditEntry {
                decision: decision.to_owned(),
                ..AuditEntry::default()
            },
        };
        self.audit.audit_log(&entry).ok()
    }

    async fn process(&self, line: &[u8], conn: &mut ConnState) -> Outgoing
    where
        D: GrantDecider,
    {
        match parse(line) {
            Incoming::Grant(req) => Outgoing::Grant(self.process_grant(&req, conn).await),
            Incoming::Delivered(notice) => Outgoing::Ack(self.process_delivered(&notice, conn)),
            Incoming::Malformed => {
                self.audit(None, "deny_malformed");
                Outgoing::Grant(GrantReply::deny("Pedido inválido."))
            }
        }
    }

    async fn process_grant(&self, req: &GrantRequest, conn: &mut ConnState) -> GrantReply
    where
        D: GrantDecider,
    {
        if !self.registry.verify(&req.session_id, &req.token) {
            self.audit(Some(req), "deny_bad_token");
            return GrantReply::deny("Token ou sessão inválidos.");
        }
        if self.registry.is_granted(&req.session_id, req.scope) {
            return self.finish(req, Decision::AllowSession, "allow_session_cached", conn);
        }
        let query = GrantQuery {
            session_id: req.session_id.clone(),
            subject: req.subject.clone(),
            scope: req.scope,
            action: req.action.clone(),
            query: req.query.clone(),
        };
        match tokio::time::timeout(self.timeout, self.decider.decide(&query)).await {
            Err(_) => {
                self.audit(Some(req), "deny_timeout");
                GrantReply::deny("O usuário não respondeu a tempo.")
            }
            Ok(Decision::Deny) => {
                self.audit(Some(req), "deny");
                GrantReply::deny("Negado pelo usuário.")
            }
            Ok(Decision::AllowOnce) => self.finish(req, Decision::AllowOnce, "allow_once", conn),
            Ok(Decision::AllowSession) => {
                let reply = self.finish(req, Decision::AllowSession, "allow_session", conn);
                if reply.decision.is_allowed() && !self.registry.grant(&req.session_id, req.scope) {
                    if let Some(id) = reply.audit_id {
                        conn.awaiting.remove(&id);
                    }
                    self.audit(Some(req), "deny_session_gone");
                    return GrantReply::deny("A sessão terminou.");
                }
                reply
            }
        }
    }

    /// Audita uma permissão; se a auditoria falhar, nega. Quando a ponte prometeu o aviso de
    /// entrega, anota a linha como "à espera dele" e devolve o id.
    fn finish(
        &self,
        req: &GrantRequest,
        decision: Decision,
        label: &str,
        conn: &mut ConnState,
    ) -> GrantReply {
        let Some(id) = self.audit(Some(req), label) else {
            return GrantReply::deny("Falha ao gravar a auditoria.");
        };
        let mut audit_id = None;
        if req.notify_delivery {
            audit_id = Some(id);
            if conn.awaiting.len() < MAX_PENDING_PER_CONNECTION {
                conn.awaiting.insert(id, entry_of(req, label));
            }
        }
        GrantReply {
            decision,
            reason: None,
            audit_id,
        }
    }

    /// Trata o aviso de entrega. Nunca decide nada: só preenche `result_ids` da linha de uma
    /// permissão que esta conexão recebeu. O resto é ignorado e auditado.
    fn process_delivered(&self, notice: &DeliveredNotice, conn: &mut ConnState) -> Ack {
        let ignore = |decision: &str| {
            let entry = AuditEntry {
                session_id: notice.session_id.clone(),
                action: DELIVERED.to_owned(),
                query: notice.audit_id.to_string(),
                decision: decision.to_owned(),
                ..AuditEntry::default()
            };
            let _ = self.audit.audit_log(&entry);
            Ack::new("ignored")
        };
        if !self.registry.verify(&notice.session_id, &notice.token) {
            return ignore("delivered_bad_token");
        }
        let Some(issued) = conn.awaiting.get(&notice.audit_id) else {
            return ignore("delivered_unknown");
        };
        if issued.session_id != notice.session_id {
            return ignore("delivered_wrong_session");
        }
        let ids = join_ids(&notice.result_ids);
        if !ids.is_empty()
            && !self
                .audit
                .audit_set_result_ids(notice.audit_id, &ids)
                .unwrap_or(false)
        {
            return ignore("delivered_failed");
        }
        conn.awaiting.remove(&notice.audit_id);
        Ack::new(DELIVERED)
    }

    /// A conexão acabou: toda permissão que ficou sem aviso de entrega vira um registro
    /// `delivery_unconfirmed` (a leitura aconteceu, mas não se sabe o que foi entregue).
    fn flush_unconfirmed(&self, conn: ConnState) {
        for (_, mut entry) in conn.awaiting {
            "delivery_unconfirmed".clone_into(&mut entry.decision);
            let _ = self.audit.audit_log(&entry);
        }
    }
}

/// Cria uma instância do pipe, sempre com o descritor de segurança do usuário atual.
fn create_instance(
    name: &str,
    first: bool,
    security: &PipeSecurity,
) -> io::Result<NamedPipeServer> {
    let mut options = ServerOptions::new();
    options
        .first_pipe_instance(first)
        .reject_remote_clients(true);
    // SAFETY: `security.as_raw()` aponta para um `SECURITY_ATTRIBUTES` válido, com um descritor
    // válido, que pertence a `security`; e `security` está emprestado durante toda a chamada.
    // O Windows copia o descritor ao criar a instância, então nada é guardado depois.
    unsafe { options.create_with_security_attributes_raw(name, security.as_raw()) }
}

/// Servidor do pipe. Crie com [`Broker::bind`] (o pipe já existe quando ela retorna) e rode
/// com [`Broker::run`].
pub struct Broker<D> {
    next: NamedPipeServer,
    name: String,
    security: PipeSecurity,
    ctx: Arc<Ctx<D>>,
}

impl<D: GrantDecider> Broker<D> {
    /// Cria a primeira instância do pipe (falha se já houver outro servidor com o mesmo nome).
    /// `pipe_name` é o caminho completo, como `\\.\pipe\ia-sh-memoria` (veja [`pipe_path`]).
    /// O pipe só abre para o usuário dono do processo; se não der para montar essa restrição,
    /// o pipe não é criado.
    pub fn bind(
        pipe_name: &str,
        registry: SessionRegistry,
        decider: Arc<D>,
        audit: Arc<MemoryStore>,
        decide_timeout: Duration,
    ) -> io::Result<Self> {
        let security = PipeSecurity::current_user_only()?;
        let next = create_instance(pipe_name, true, &security)?;
        Ok(Self {
            next,
            name: pipe_name.to_owned(),
            security,
            ctx: Arc::new(Ctx {
                registry,
                decider,
                audit,
                timeout: decide_timeout,
            }),
        })
    }

    /// Atende conexões para sempre (cada uma em sua tarefa). Para parar, cancele a tarefa.
    pub async fn run(self) -> io::Result<()> {
        let Self {
            mut next,
            name,
            security,
            ctx,
        } = self;
        loop {
            next.connect().await?;
            let conn = std::mem::replace(&mut next, create_instance(&name, false, &security)?);
            tokio::spawn(handle_connection(conn, Arc::clone(&ctx)));
        }
    }
}

/// Atalho: [`Broker::bind`] seguido de [`Broker::run`].
pub async fn serve<D: GrantDecider>(
    pipe_name: &str,
    registry: SessionRegistry,
    decider: Arc<D>,
    audit: Arc<MemoryStore>,
    decide_timeout: Duration,
) -> io::Result<()> {
    Broker::bind(pipe_name, registry, decider, audit, decide_timeout)?
        .run()
        .await
}

async fn handle_connection<D: GrantDecider>(pipe: NamedPipeServer, ctx: Arc<Ctx<D>>) {
    let mut conn = ConnState::default();
    serve_connection(pipe, &ctx, &mut conn).await;
    ctx.flush_unconfirmed(conn);
}

async fn serve_connection<D: GrantDecider>(
    pipe: NamedPipeServer,
    ctx: &Ctx<D>,
    conn: &mut ConnState,
) {
    let (read, mut write) = split(pipe);
    let mut read = BufReader::new(read);
    loop {
        let mut line = Vec::new();
        let n = (&mut read)
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .await;
        let (reply, keep_open) = match n {
            Ok(0) | Err(_) => return,
            Ok(_) if line.last() == Some(&b'\n') && line.len() <= MAX_LINE_BYTES => {
                (ctx.process(&line, conn).await, true)
            }
            // linha grande demais ou cortada: nega e fecha
            Ok(_) => {
                ctx.audit(None, "deny_malformed");
                (Outgoing::Grant(GrantReply::deny("Pedido inválido.")), false)
            }
        };
        let mut out = serde_json::to_vec(&reply).unwrap_or_default();
        out.push(b'\n');
        if write.write_all(&out).await.is_err() || write.flush().await.is_err() || !keep_open {
            return;
        }
    }
}

/// Cliente do corretor (usado pela ponte).
pub struct GrantClient {
    read: BufReader<ReadHalf<NamedPipeClient>>,
    write: WriteHalf<NamedPipeClient>,
    wait: Duration,
    broken: bool,
}

impl GrantClient {
    /// Conecta ao pipe. Falha se o app não estiver rodando (a ponte deve tratar como negado).
    pub async fn connect(pipe_name: &str) -> io::Result<Self> {
        let mut tries = 0;
        let client = loop {
            match ClientOptions::new().open(pipe_name) {
                Ok(c) => break c,
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY) && tries < 20 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => return Err(e),
            }
        };
        let (read, write) = split(client);
        Ok(Self {
            read: BufReader::new(read),
            write,
            wait: DEFAULT_DECIDE_TIMEOUT + CLIENT_EXTRA_WAIT,
            broken: false,
        })
    }

    /// Troca o tempo máximo de espera pela resposta (o padrão é o prazo do app mais 10 s).
    pub fn with_wait(mut self, wait: Duration) -> Self {
        self.wait = wait;
        self
    }

    /// Faz o pedido. Nunca falha: pipe quebrado, resposta inválida ou demora viram `Deny`.
    /// Depois de uma falha a conexão fica inutilizada e todo novo pedido é negado.
    pub async fn ask(&mut self, req: &GrantRequest) -> GrantReply {
        if self.broken {
            return GrantReply::deny("Conexão com o app perdida.");
        }
        match tokio::time::timeout(self.wait, self.exchange::<_, GrantReply>(req)).await {
            Ok(Ok(reply)) => reply,
            Ok(Err(reason)) => {
                self.broken = true;
                GrantReply::deny(reason)
            }
            Err(_) => {
                self.broken = true;
                GrantReply::deny("O app não respondeu a tempo.")
            }
        }
    }

    /// Avisa que o resultado da leitura permitida em `audit_id` (de [`GrantReply::audit_id`]) foi
    /// entregue ao agente, com os ids entregues. `true` só se o app confirmou o registro.
    ///
    /// Não é uma permissão e não bloqueia: espera no máximo 2 s e nunca falha. Se não deu certo,
    /// o app marca a leitura como "entrega não confirmada" quando a conexão fechar.
    pub async fn delivered(&mut self, req: &GrantRequest, audit_id: i64, ids: &[String]) -> bool {
        if self.broken {
            return false;
        }
        let notice = DeliveredNotice {
            v: PROTOCOL_VERSION,
            kind: DELIVERED.to_owned(),
            token: req.token.clone(),
            session_id: req.session_id.clone(),
            audit_id,
            result_ids: ids.iter().take(MAX_DELIVERED_IDS + 1).cloned().collect(),
        };
        match tokio::time::timeout(DELIVERY_ACK_WAIT, self.exchange::<_, Ack>(&notice)).await {
            Ok(Ok(ack)) => ack.ack == DELIVERED,
            Ok(Err(_)) | Err(_) => {
                self.broken = true;
                false
            }
        }
    }

    async fn exchange<T: Serialize, R: DeserializeOwned>(
        &mut self,
        msg: &T,
    ) -> Result<R, &'static str> {
        let mut out = serde_json::to_vec(msg).map_err(|_| "Pedido inválido.")?;
        out.push(b'\n');
        self.write
            .write_all(&out)
            .await
            .map_err(|_| "Conexão com o app perdida.")?;
        self.write
            .flush()
            .await
            .map_err(|_| "Conexão com o app perdida.")?;
        let mut line = Vec::new();
        let n = (&mut self.read)
            .take(MAX_LINE_BYTES as u64 + 1)
            .read_until(b'\n', &mut line)
            .await
            .map_err(|_| "Conexão com o app perdida.")?;
        if n == 0 {
            return Err("Conexão com o app perdida.");
        }
        serde_json::from_slice(&line).map_err(|_| "Resposta inválida do app.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    fn unique_pipe() -> String {
        pipe_path(&format!(
            "ia-sh-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ))
    }

    /// Decisor falso: devolve a decisão configurada, conta chamadas e pode demorar.
    struct Fake {
        decision: Decision,
        delay: Duration,
        calls: AtomicUsize,
    }

    impl Fake {
        fn new(decision: Decision) -> Arc<Self> {
            Arc::new(Self {
                decision,
                delay: Duration::ZERO,
                calls: AtomicUsize::new(0),
            })
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl GrantDecider for Fake {
        async fn decide(&self, _q: &GrantQuery) -> Decision {
            self.calls.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(self.delay).await;
            self.decision
        }
    }

    struct Harness {
        pipe: String,
        registry: SessionRegistry,
        audit: Arc<MemoryStore>,
        task: tokio::task::JoinHandle<io::Result<()>>,
    }

    impl Drop for Harness {
        fn drop(&mut self) {
            self.task.abort();
        }
    }

    fn start(decider: &Arc<Fake>, timeout: Duration, audit: Arc<MemoryStore>) -> Harness {
        let pipe = unique_pipe();
        let registry = SessionRegistry::new();
        let broker = Broker::bind(
            &pipe,
            registry.clone(),
            Arc::clone(decider),
            Arc::clone(&audit),
            timeout,
        )
        .unwrap();
        Harness {
            pipe,
            registry,
            audit,
            task: tokio::spawn(broker.run()),
        }
    }

    fn mem_audit() -> Arc<MemoryStore> {
        Arc::new(MemoryStore::open_in_memory().unwrap())
    }

    async fn ask(h: &Harness, session: &str, token: &str, scope: Scope) -> GrantReply {
        let mut c = GrantClient::connect(&h.pipe).await.unwrap();
        c.ask(&GrantRequest::new(
            token,
            session,
            "opencode/qwen",
            scope,
            "tool",
            "q",
        ))
        .await
    }

    fn decisions(h: &Harness) -> Vec<String> {
        let mut v: Vec<_> = h
            .audit
            .audit_recent(50)
            .unwrap()
            .into_iter()
            .map(|r| r.decision)
            .collect();
        v.reverse();
        v
    }

    #[tokio::test]
    async fn allow_once_asks_every_time() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        for _ in 0..2 {
            let r = ask(&h, "s1", &token, Scope::Memories).await;
            assert_eq!(r.decision, Decision::AllowOnce);
        }
        assert_eq!(fake.calls(), 2);
        assert_eq!(decisions(&h), ["allow_once", "allow_once"]);
        let row = &h.audit.audit_recent(1).unwrap()[0];
        assert_eq!(
            (
                row.session_id.as_str(),
                row.subject.as_str(),
                row.scope.as_str()
            ),
            ("s1", "opencode/qwen", "memories")
        );
    }

    #[tokio::test]
    async fn allow_session_is_cached_per_scope_and_dies_with_the_session() {
        let fake = Fake::new(Decision::AllowSession);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");

        assert_eq!(
            ask(&h, "s1", &token, Scope::Memories).await.decision,
            Decision::AllowSession
        );
        assert_eq!(
            ask(&h, "s1", &token, Scope::Memories).await.decision,
            Decision::AllowSession
        );
        assert_eq!(fake.calls(), 1, "o segundo pedido veio do cache");
        // outro escopo pergunta de novo
        ask(&h, "s1", &token, Scope::Profile).await;
        assert_eq!(fake.calls(), 2);
        // outra sessão não herda
        let t2 = h.registry.register("s2");
        ask(&h, "s2", &t2, Scope::Memories).await;
        assert_eq!(fake.calls(), 3);
        assert_eq!(
            decisions(&h),
            [
                "allow_session",
                "allow_session_cached",
                "allow_session",
                "allow_session"
            ]
        );

        // revogar apaga token e cache
        h.registry.revoke("s1");
        let r = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(r.decision, Decision::Deny);
        assert_eq!(fake.calls(), 3);
        // registrar de novo gera outro token e zera o cache
        let t3 = h.registry.register("s1");
        assert_ne!(t3, token);
        ask(&h, "s1", &t3, Scope::Memories).await;
        assert_eq!(fake.calls(), 4);
    }

    #[tokio::test]
    async fn deny_is_not_cached_and_is_audited() {
        let fake = Fake::new(Decision::Deny);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        for _ in 0..2 {
            let r = ask(&h, "s1", &token, Scope::Profile).await;
            assert_eq!(r.decision, Decision::Deny);
            assert!(r.reason.is_some());
        }
        assert_eq!(fake.calls(), 2);
        assert_eq!(decisions(&h), ["deny", "deny"]);
    }

    #[tokio::test]
    async fn decider_timeout_denies_and_is_audited() {
        let fake = Arc::new(Fake {
            decision: Decision::AllowOnce,
            delay: Duration::from_secs(30),
            calls: AtomicUsize::new(0),
        });
        let h = start(&fake, Duration::from_millis(100), mem_audit());
        let token = h.registry.register("s1");
        let r = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(r.decision, Decision::Deny);
        assert_eq!(decisions(&h), ["deny_timeout"]);
    }

    #[tokio::test]
    async fn bad_token_unknown_session_and_mismatch_are_denied_without_asking() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let t1 = h.registry.register("s1");
        let _t2 = h.registry.register("s2");

        assert_eq!(
            ask(&h, "s1", "errado", Scope::Memories).await.decision,
            Decision::Deny
        );
        assert_eq!(
            ask(&h, "s1", "", Scope::Memories).await.decision,
            Decision::Deny
        );
        assert_eq!(
            ask(&h, "nao-existe", &t1, Scope::Memories).await.decision,
            Decision::Deny
        );
        // token de uma sessão usado em outra
        assert_eq!(
            ask(&h, "s2", &t1, Scope::Memories).await.decision,
            Decision::Deny
        );
        assert_eq!(fake.calls(), 0);
        assert_eq!(decisions(&h), ["deny_bad_token"; 4]);
        // o token nunca vai para a auditoria
        let dump = format!("{:?}", h.audit.audit_recent(10).unwrap());
        assert!(!dump.contains(&t1));
    }

    #[tokio::test]
    async fn malformed_requests_are_denied_and_audited() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");

        let lines: Vec<String> = vec![
            "isto não é json".into(),
            "{}".into(),
            format!(
                r#"{{"v":2,"token":"{token}","session_id":"s1","subject":"x","scope":"memories","action":"a","query":"q"}}"#
            ),
            format!(
                r#"{{"v":1,"token":"{token}","session_id":"s1","subject":"x","scope":"tudo","action":"a","query":"q"}}"#
            ),
        ];
        for l in lines {
            let mut c = tokio::net::windows::named_pipe::ClientOptions::new()
                .open(&h.pipe)
                .unwrap();
            c.write_all(format!("{l}\n").as_bytes()).await.unwrap();
            let mut reply = String::new();
            BufReader::new(&mut c).read_line(&mut reply).await.unwrap();
            let r: GrantReply = serde_json::from_str(&reply).unwrap();
            assert_eq!(r.decision, Decision::Deny, "{l}");
        }
        // linha enorme: nega e fecha a conexão
        let mut c = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(&h.pipe)
            .unwrap();
        let big = format!("{}\n", "a".repeat(MAX_LINE_BYTES * 2));
        let _ = c.write_all(big.as_bytes()).await;
        let mut reply = String::new();
        let _ = BufReader::new(&mut c).read_line(&mut reply).await;
        if let Ok(r) = serde_json::from_str::<GrantReply>(&reply) {
            assert_eq!(r.decision, Decision::Deny);
        }
        assert_eq!(fake.calls(), 0);
        assert!(decisions(&h).iter().all(|d| d == "deny_malformed"));
        assert!(decisions(&h).len() >= 4);
    }

    #[tokio::test]
    async fn audit_failure_denies_even_when_user_allowed() {
        // banco só para leitura: a auditoria não consegue gravar
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        drop(MemoryStore::open(&path).unwrap());
        let ro = Arc::new(MemoryStore::open_read_only(&path).unwrap());

        let fake = Fake::new(Decision::AllowSession);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, ro);
        let token = h.registry.register("s1");
        let r = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(r.decision, Decision::Deny);
        // e a liberação de sessão não vazou para o cache
        let r = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(r.decision, Decision::Deny);
        assert_eq!(fake.calls(), 2);
    }

    #[tokio::test]
    async fn missing_pipe_fails_to_connect() {
        assert!(GrantClient::connect(&unique_pipe()).await.is_err());
    }

    #[tokio::test]
    async fn client_denies_on_garbage_reply_and_stays_closed() {
        // servidor falso que responde lixo
        let pipe = unique_pipe();
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe)
            .unwrap();
        tokio::spawn(async move {
            server.connect().await.unwrap();
            let (r, mut w) = split(server);
            let mut r = BufReader::new(r);
            let mut line = String::new();
            let _ = r.read_line(&mut line).await;
            let _ = w.write_all(b"lixo\n").await;
            let _ = r.read_line(&mut line).await;
        });
        let mut c = GrantClient::connect(&pipe).await.unwrap();
        let req = GrantRequest::new("t", "s", "x", Scope::Profile, "a", "q");
        assert_eq!(c.ask(&req).await.decision, Decision::Deny);
        assert_eq!(c.ask(&req).await.decision, Decision::Deny);
    }

    #[tokio::test]
    async fn client_denies_when_app_is_silent() {
        let pipe = unique_pipe();
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe)
            .unwrap();
        tokio::spawn(async move {
            server.connect().await.unwrap();
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let mut c = GrantClient::connect(&pipe)
            .await
            .unwrap()
            .with_wait(Duration::from_millis(150));
        let req = GrantRequest::new("t", "s", "x", Scope::Profile, "a", "q");
        let r = c.ask(&req).await;
        assert_eq!(r.decision, Decision::Deny);
    }

    #[tokio::test]
    async fn client_denies_when_server_closes() {
        let pipe = unique_pipe();
        let server = ServerOptions::new()
            .first_pipe_instance(true)
            .create(&pipe)
            .unwrap();
        tokio::spawn(async move {
            server.connect().await.unwrap();
            drop(server);
        });
        let mut c = GrantClient::connect(&pipe).await.unwrap();
        let req = GrantRequest::new("t", "s", "x", Scope::Profile, "a", "q");
        assert_eq!(c.ask(&req).await.decision, Decision::Deny);
    }

    #[tokio::test]
    async fn second_server_with_same_name_is_refused() {
        let fake = Fake::new(Decision::Deny);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let second = Broker::bind(
            &h.pipe,
            SessionRegistry::new(),
            Arc::clone(&fake),
            mem_audit(),
            DEFAULT_DECIDE_TIMEOUT,
        );
        assert!(second.is_err(), "outro processo não pode assumir o pipe");
    }

    #[tokio::test]
    async fn many_clients_in_parallel() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let mut set = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let pipe = h.pipe.clone();
            let token = token.clone();
            set.spawn(async move {
                let mut c = GrantClient::connect(&pipe).await.unwrap();
                c.ask(&GrantRequest::new(
                    &token,
                    "s1",
                    "x",
                    Scope::Memories,
                    "a",
                    "q",
                ))
                .await
            });
        }
        while let Some(r) = set.join_next().await {
            assert_eq!(r.unwrap().decision, Decision::AllowOnce);
        }
        assert_eq!(fake.calls(), 8);
    }

    #[test]
    fn debug_hides_token() {
        let r = GrantRequest::new("segredo", "s", "x", Scope::Profile, "a", "q");
        assert!(!format!("{r:?}").contains("segredo"));
    }

    #[test]
    fn tokens_are_unique_and_long() {
        let reg = SessionRegistry::new();
        let a = reg.register("a");
        let b = reg.register("b");
        assert_ne!(a, b);
        assert_eq!(a.len(), 64);
    }

    // ---- A5: o pipe é só do usuário atual ----

    #[tokio::test]
    async fn pipe_dacl_has_only_the_current_user() {
        use crate::pipe_security::{current_user_sid, tests::read_dacl};
        use std::os::windows::io::AsRawHandle;

        let fake = Fake::new(Decision::AllowOnce);
        let pipe = unique_pipe();
        let registry = SessionRegistry::new();
        let token = registry.register("s1");
        let broker = Broker::bind(
            &pipe,
            registry,
            Arc::clone(&fake),
            mem_audit(),
            DEFAULT_DECIDE_TIMEOUT,
        )
        .unwrap();

        // a DACL lida de volta do handle: um único ACE de "permitido", para o SID do usuário
        let dacl = read_dacl(broker.next.as_raw_handle()).unwrap();
        assert_eq!(
            dacl.aces,
            [(0, current_user_sid().unwrap())],
            "só o usuário atual pode ter acesso: {dacl:?}"
        );
        assert!(dacl.protected, "a DACL não pode herdar ACEs: {dacl:?}");

        // e o próprio usuário consegue abrir o pipe e ser atendido
        let task = tokio::spawn(broker.run());
        let mut c = GrantClient::connect(&pipe).await.unwrap();
        let r = c
            .ask(&GrantRequest::new(
                &token,
                "s1",
                "x",
                Scope::Memories,
                "a",
                "q",
            ))
            .await;
        assert_eq!(r.decision, Decision::AllowOnce);
        task.abort();
    }

    #[tokio::test]
    async fn accept_loop_keeps_creating_instances() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        // cada conexão obriga o corretor a criar uma instância nova (com FILE_CREATE_PIPE_INSTANCE)
        for _ in 0..6 {
            let r = ask(&h, "s1", &token, Scope::Memories).await;
            assert_eq!(r.decision, Decision::AllowOnce);
        }
        assert!(!h.task.is_finished(), "o laço de aceite morreu");
    }

    // ---- A14: o aviso de entrega ----

    /// Pede com a promessa de aviso. Devolve o cliente (a conexão precisa continuar aberta).
    async fn ask_notify(
        h: &Harness,
        session: &str,
        token: &str,
        scope: Scope,
    ) -> (GrantClient, GrantRequest, GrantReply) {
        let mut c = GrantClient::connect(&h.pipe).await.unwrap();
        let req = GrantRequest::new(token, session, "opencode/qwen", scope, "tool", "q")
            .with_delivery_notice();
        let reply = c.ask(&req).await;
        (c, req, reply)
    }

    fn ids(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    async fn notice_ack(c: &mut GrantClient, n: &DeliveredNotice) -> Ack {
        c.exchange::<_, Ack>(n).await.unwrap()
    }

    fn notice(token: &str, session: &str, audit_id: i64, result_ids: &[&str]) -> DeliveredNotice {
        DeliveredNotice {
            v: PROTOCOL_VERSION,
            kind: DELIVERED.to_owned(),
            token: token.to_owned(),
            session_id: session.to_owned(),
            audit_id,
            result_ids: ids(result_ids),
        }
    }

    fn result_ids_of(h: &Harness, id: i64) -> String {
        h.audit
            .audit_recent(50)
            .unwrap()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap()
            .result_ids
    }

    /// Espera a auditoria ter `decision` (a conexão fecha em outra tarefa).
    async fn wait_for_decision(h: &Harness, decision: &str) -> bool {
        for _ in 0..100 {
            if decisions(h).iter().any(|d| d == decision) {
                return true;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        false
    }

    #[tokio::test]
    async fn delivered_notice_fills_result_ids() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let (mut c, req, reply) = ask_notify(&h, "s1", &token, Scope::Memories).await;
        let id = reply
            .audit_id
            .expect("o corretor devolve o id da auditoria");
        assert!(reply.decision.is_allowed());
        assert_eq!(result_ids_of(&h, id), "");

        assert!(c.delivered(&req, id, &ids(&["7", "a,b", "9"])).await);
        let rows = h.audit.audit_recent(10).unwrap();
        assert_eq!(rows.len(), 1, "o aviso não cria linha nova: {rows:?}");
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].result_ids, "7,a_b,9");
        assert_eq!(rows[0].decision, "allow_once", "a decisão não muda");

        // fechada a conexão, nada fica "não confirmado"
        drop(c);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(decisions(&h), ["allow_once"]);
    }

    #[tokio::test]
    async fn delivered_list_is_capped() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let (mut c, req, reply) = ask_notify(&h, "s1", &token, Scope::Memories).await;
        let id = reply.audit_id.unwrap();
        let many: Vec<String> = (0..500).map(|i| i.to_string()).collect();
        assert!(c.delivered(&req, id, &many).await);
        let stored = result_ids_of(&h, id);
        assert!(stored.starts_with("0,1,2,3,"), "{stored}");
        assert!(stored.chars().count() <= 500, "{stored}");
    }

    #[tokio::test]
    async fn missing_notice_is_recorded_as_unconfirmed() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let (c, _req, reply) = ask_notify(&h, "s1", &token, Scope::Memories).await;
        assert!(reply.audit_id.is_some());
        drop(c); // a ponte caiu antes de avisar
        assert!(
            wait_for_decision(&h, "delivery_unconfirmed").await,
            "{:?}",
            decisions(&h)
        );
        let rows = h.audit.audit_recent(10).unwrap();
        assert_eq!(decisions(&h), ["allow_once", "delivery_unconfirmed"]);
        assert_eq!(rows[0].result_ids, "");
        assert_eq!(
            (rows[0].session_id.as_str(), rows[0].action.as_str()),
            ("s1", "tool")
        );
    }

    #[tokio::test]
    async fn old_client_without_notice_still_works_and_gets_no_extra_row() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let mut c = GrantClient::connect(&h.pipe).await.unwrap();
        let req = GrantRequest::new(&token, "s1", "x", Scope::Memories, "a", "q");
        let reply = c.ask(&req).await;
        assert_eq!(reply.decision, Decision::AllowOnce);
        assert_eq!(reply.audit_id, None, "sem a promessa, nada de id");
        drop(c);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(decisions(&h), ["allow_once"]);

        // a linha de um cliente antigo, byte a byte, sem os campos novos
        let mut raw = tokio::net::windows::named_pipe::ClientOptions::new()
            .open(&h.pipe)
            .unwrap();
        let line = format!(
            r#"{{"v":1,"token":"{token}","session_id":"s1","subject":"x","scope":"memories","action":"a","query":"q"}}"#
        );
        raw.write_all(format!("{line}\n").as_bytes()).await.unwrap();
        let mut out = String::new();
        BufReader::new(&mut raw).read_line(&mut out).await.unwrap();
        assert_eq!(out.trim(), r#"{"decision":"allow_once"}"#);
    }

    #[tokio::test]
    async fn notice_with_wrong_token_or_session_is_ignored_and_audited() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let t1 = h.registry.register("s1");
        let t2 = h.registry.register("s2");
        let (mut c, req, reply) = ask_notify(&h, "s1", &t1, Scope::Memories).await;
        let id = reply.audit_id.unwrap();

        // token errado
        let ack = notice_ack(&mut c, &notice("errado", "s1", id, &["1"])).await;
        assert_eq!(ack.ack, "ignored");
        // token de uma sessão, dizendo ser de outra
        let ack = notice_ack(&mut c, &notice(&t1, "s2", id, &["1"])).await;
        assert_eq!(ack.ack, "ignored");
        // sessão e token certos de s2, mas o id é de uma permissão de s1
        let ack = notice_ack(&mut c, &notice(&t2, "s2", id, &["1"])).await;
        assert_eq!(ack.ack, "ignored");
        // sessão que nem existe
        let ack = notice_ack(&mut c, &notice(&t1, "nao-existe", id, &["1"])).await;
        assert_eq!(ack.ack, "ignored");
        // outra conexão, com token e sessão certos: o id não é dela
        let mut other = GrantClient::connect(&h.pipe).await.unwrap();
        let ack = notice_ack(&mut other, &notice(&t1, "s1", id, &["1"])).await;
        assert_eq!(ack.ack, "ignored");

        assert_eq!(result_ids_of(&h, id), "");
        assert_eq!(
            decisions(&h),
            [
                "allow_once",
                "delivered_bad_token",
                "delivered_bad_token",
                "delivered_wrong_session",
                "delivered_bad_token",
                "delivered_unknown",
            ]
        );
        let dump = format!("{:?}", h.audit.audit_recent(50).unwrap());
        assert!(!dump.contains(&t1) && !dump.contains("errado"));
        assert_eq!(fake.calls(), 1, "avisos nunca chegam ao decisor");

        // os avisos recusados não gastaram o direito do aviso verdadeiro
        assert!(c.delivered(&req, id, &ids(&["5"])).await);
        assert_eq!(result_ids_of(&h, id), "5");
        // e um segundo aviso para a mesma linha é recusado
        let ack = notice_ack(&mut c, &notice(&t1, "s1", id, &["6"])).await;
        assert_eq!(ack.ack, "ignored");
        assert_eq!(result_ids_of(&h, id), "5");
    }

    #[tokio::test]
    async fn notice_never_unlocks_a_denied_read() {
        let fake = Fake::new(Decision::Deny);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let (mut c, req, reply) = ask_notify(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(reply.decision, Decision::Deny);
        assert_eq!(reply.audit_id, None);
        let denied = h.audit.audit_recent(1).unwrap()[0].clone();
        assert_eq!(denied.decision, "deny");

        // aviso forjado, com token certo, para a linha da negativa
        let ack = notice_ack(&mut c, &notice(&token, "s1", denied.id, &["7"])).await;
        assert_eq!(ack.ack, "ignored");
        assert!(!c.delivered(&req, denied.id, &ids(&["7"])).await);

        let rows = h.audit.audit_recent(10).unwrap();
        let row = rows.iter().find(|r| r.id == denied.id).unwrap();
        assert_eq!(
            (row.decision.as_str(), row.result_ids.as_str()),
            ("deny", "")
        );
        // nada foi liberado: o próximo pedido pergunta de novo e é negado
        let r = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(r.decision, Decision::Deny);
        assert_eq!(fake.calls(), 2);
        // uma resposta de aviso nunca pode ser lida como permissão
        assert!(serde_json::from_str::<GrantReply>(r#"{"ack":"delivered"}"#).is_err());
    }

    #[tokio::test]
    async fn notice_does_not_grant_the_session() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        let (mut c, req, reply) = ask_notify(&h, "s1", &token, Scope::Memories).await;
        assert!(
            c.delivered(&req, reply.audit_id.unwrap(), &ids(&["1"]))
                .await
        );
        // allow_once continua perguntando a cada leitura
        let _ = ask(&h, "s1", &token, Scope::Memories).await;
        assert_eq!(fake.calls(), 2);
    }

    #[tokio::test]
    async fn malformed_notice_is_denied_not_acked() {
        let fake = Fake::new(Decision::AllowOnce);
        let h = start(&fake, DEFAULT_DECIDE_TIMEOUT, mem_audit());
        let token = h.registry.register("s1");
        for l in [
            format!(r#"{{"v":1,"type":"delivered","token":"{token}","session_id":"s1"}}"#),
            format!(
                r#"{{"v":2,"type":"delivered","token":"{token}","session_id":"s1","audit_id":1}}"#
            ),
            format!(r#"{{"v":1,"type":"outro","token":"{token}","session_id":"s1"}}"#),
        ] {
            let mut c = tokio::net::windows::named_pipe::ClientOptions::new()
                .open(&h.pipe)
                .unwrap();
            c.write_all(format!("{l}\n").as_bytes()).await.unwrap();
            let mut reply = String::new();
            BufReader::new(&mut c).read_line(&mut reply).await.unwrap();
            let r: GrantReply = serde_json::from_str(&reply).unwrap();
            assert_eq!(r.decision, Decision::Deny, "{l}");
        }
        assert_eq!(fake.calls(), 0);
        assert_eq!(decisions(&h), ["deny_malformed"; 3]);
    }
}
