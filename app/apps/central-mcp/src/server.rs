//! O servidor MCP: cada ferramenta pede licença ao app antes de tocar no banco.

use std::sync::Arc;

use memory::broker::{GrantClient, GrantRequest, MAX_DELIVERED_IDS};
use memory::{MemoryStore, Scope};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::{ErrorData, schemars, tool, tool_router};
use serde::{Deserialize, Serialize};

use crate::config::Config;

/// Texto devolvido quando o usuário nega (ou quando não dá para perguntar).
pub const DENIED: &str = "Acesso negado pelo usuário.";

/// Tamanho máximo de cada id no aviso de entrega (chaves do perfil podem ser longas).
const MAX_ID_CHARS: usize = 64;

/// Servidor MCP da memória pessoal.
#[derive(Clone)]
pub struct Central {
    cfg: Arc<Config>,
    store: Arc<MemoryStore>,
}

/// Parâmetros de `memoria_buscar`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct BuscarParams {
    /// Texto a procurar (palavras soltas; acentos não importam).
    pub consulta: String,
    /// Quantos resultados no máximo (1 a 20; padrão 5).
    pub limite: Option<u32>,
}

/// Parâmetros de `memoria_ler`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LerParams {
    /// Identificador da memória, como veio em `memoria_buscar`.
    pub id: i64,
}

impl Central {
    /// Cria o servidor.
    pub fn new(cfg: Arc<Config>, store: Arc<MemoryStore>) -> Self {
        Self { cfg, store }
    }

    /// Pergunta ao app. Qualquer falha de comunicação conta como "negado" (`None`).
    async fn allowed(&self, scope: Scope, action: &str, query: &str) -> Option<Licence> {
        let mut client = GrantClient::connect(&self.cfg.pipe).await.ok()?;
        let req = GrantRequest::new(
            &self.cfg.token,
            &self.cfg.session,
            &self.cfg.subject,
            scope,
            action,
            query,
        )
        .with_delivery_notice();
        let reply = client.ask(&req).await;
        reply.decision.is_allowed().then_some(Licence {
            client,
            req,
            audit_id: reply.audit_id,
        })
    }

    /// Roda `read` só depois da licença do app; sem licença, não toca no banco.
    /// `read` devolve também os ids do que vai ser entregue, para o aviso de entrega.
    async fn guarded<T: Serialize>(
        &self,
        scope: Scope,
        action: &str,
        query: &str,
        read: impl FnOnce(&MemoryStore) -> Result<Option<(T, Vec<String>)>, memory::Error>,
    ) -> Result<CallToolResult, ErrorData> {
        let Some(mut licence) = self.allowed(scope, action, query).await else {
            return Ok(tool_error(DENIED));
        };
        let mut delivered_ids = Vec::new();
        let result = match read(&self.store) {
            Ok(Some((value, ids))) => match serde_json::to_string(&value) {
                Ok(text) => {
                    delivered_ids = ids;
                    Ok(CallToolResult::success(vec![ContentBlock::text(text)]))
                }
                Err(e) => Err(ErrorData::internal_error(e.to_string(), None)),
            },
            Ok(None) => Ok(tool_error("Não encontrado.")),
            Err(e) => {
                eprintln!("central-mcp: erro ao ler a memória: {e}");
                Ok(tool_error("Erro ao ler a memória."))
            }
        };
        licence.notify_delivered(delivered_ids).await;
        result
    }
}

/// A licença dada pelo app e a conexão em que ela foi dada (o aviso de entrega volta por ela).
struct Licence {
    client: GrantClient,
    req: GrantRequest,
    /// `None` com um app que não conhece o aviso de entrega.
    audit_id: Option<i64>,
}

impl Licence {
    /// Avisa o app do que foi entregue ao agente. Não é permissão e não muda o resultado: se
    /// falhar, só registra no stderr (o app marca a leitura como "entrega não confirmada").
    async fn notify_delivered(&mut self, ids: Vec<String>) {
        let Some(audit_id) = self.audit_id else {
            return;
        };
        let ids: Vec<String> = ids
            .into_iter()
            .take(MAX_DELIVERED_IDS + 1)
            .map(|id| id.chars().take(MAX_ID_CHARS).collect())
            .collect();
        if !self.client.delivered(&self.req, audit_id, &ids).await {
            eprintln!("central-mcp: o app não confirmou o aviso de entrega");
        }
    }
}

fn tool_error(text: &str) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(text)])
}

#[tool_router(server_handler)]
impl Central {
    #[tool(
        description = "Lê o perfil do usuário: fatos pessoais em pares chave/valor. Exige autorização do usuário.",
        annotations(read_only_hint = true)
    )]
    async fn perfil_ler(&self) -> Result<CallToolResult, ErrorData> {
        self.guarded(Scope::Profile, "perfil_ler", "", |s| {
            s.profile().map(|entries| {
                let ids = entries.iter().map(|e| e.key.clone()).collect();
                Some((entries, ids))
            })
        })
        .await
    }

    #[tool(
        description = "Lista os projetos do usuário com nome e resumo. Exige autorização do usuário.",
        annotations(read_only_hint = true)
    )]
    async fn projetos_listar(&self) -> Result<CallToolResult, ErrorData> {
        self.guarded(Scope::Projects, "projetos_listar", "", |s| {
            s.list_projects().map(|projects| {
                let ids = projects.iter().map(|p| p.id.to_string()).collect();
                Some((projects, ids))
            })
        })
        .await
    }

    #[tool(
        description = "Busca nas memórias do usuário e devolve títulos e trechos curtos; use memoria_ler para ler uma inteira. Exige autorização do usuário.",
        annotations(read_only_hint = true)
    )]
    async fn memoria_buscar(
        &self,
        Parameters(p): Parameters<BuscarParams>,
    ) -> Result<CallToolResult, ErrorData> {
        let limit = p.limite.unwrap_or(0) as usize;
        self.guarded(Scope::Memories, "memoria_buscar", &p.consulta, |s| {
            s.search(Scope::Memories, &p.consulta, limit).map(|hits| {
                let ids = hits
                    .iter()
                    .filter_map(|h| h.id)
                    .map(|i| i.to_string())
                    .collect();
                Some((serde_json::json!({ "resultados": hits }), ids))
            })
        })
        .await
    }

    #[tool(
        description = "Lê uma memória do usuário pelo id (texto longo pode vir cortado). Exige autorização do usuário.",
        annotations(read_only_hint = true)
    )]
    async fn memoria_ler(
        &self,
        Parameters(p): Parameters<LerParams>,
    ) -> Result<CallToolResult, ErrorData> {
        self.guarded(Scope::Memories, "memoria_ler", &p.id.to_string(), |s| {
            s.get_memory(p.id).map(|m| {
                m.map(|m| {
                    let ids = vec![m.id.to_string()];
                    (m, ids)
                })
            })
        })
        .await
    }
}
