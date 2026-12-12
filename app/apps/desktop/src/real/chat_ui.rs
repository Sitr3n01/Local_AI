//! O Llama Chat dentro do app: um servidor local (só `127.0.0.1`) que serve a interface do
//! llama.cpp e a liga ao edge pelo caminho do app.
//!
//! - **Interface:** os arquivos de `llama-chat/b12973`, embutidos no executável, com o que o
//!   app acrescenta (`llama-chat/ia-sh`: a logo trocada, o tema e a cópia das conversas).
//! - **Chat:** `POST /v1/chat/completions` vai ao edge com a chave do Gerenciador de
//!   Credenciais (que nunca chega à página), na vaga única da GPU (o árbitro, como o chat do
//!   app) e com o contexto e a amostragem das preferências do modelo. O modelo é sempre o de
//!   chat escolhido no app.
//! - **Conversas:** `POST /ia-sh/conversas` grava a cópia das conversas no `conversas.db`, com o
//!   id `llama-<id do Llama Chat>`.
//! - **Linha de estado:** `GET /ia-sh/estado` diz o que o pedido em andamento espera (a fila do
//!   app, a carga do modelo, a leitura do contexto, o degrau de contexto que o servidor sobe), para
//!   o cabeçalho do app mostrar.
//! - **Raciocínio:** `POST /v1/chat/completions/control` pede ao edge que o modelo pare de pensar e
//!   responda (o "Pular o raciocínio"), só enquanto um pedido do Llama Chat está em andamento.
//! - **`/props`:** o modelo de chat do app, com os padrões de amostragem do perfil dele e, quando o
//!   edge tem o `/v1/models/{id}/props` (modelo carregado), os campos reais do llama-server.
//!
//! **Segurança:** só atende pedidos endereçados a `127.0.0.1:<porta>` (contra o DNS rebinding),
//! e um pedido que não seja `GET` só vale vindo da própria página (o `Origin`). A página só
//! abre dentro da janela do app (`frame-ancestors`).

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use app_core::arbiter::Mode;
use app_core::conversations::{MessageRole, MirroredConversation, MirroredMessage};
use app_core::profiles::{ContextChoice, ModelProfileInfo, ResolvedProfile, Thinking};
use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use futures::StreamExt;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::profile_map::profile_info;
use super::{Inner, RealBackend, lock, status};
use crate::backend::{ChatEvent, ChatUiInfo, EventSink, title_from_text};

mod assets {
    include!(concat!(env!("OUT_DIR"), "/llama_chat_assets.rs"));
}

/// Porta padrão. Fixa: o Llama Chat guarda as conversas no navegador, separadas por endereço.
pub const DEFAULT_PORT: u16 = 18120;
/// Variável que troca a porta (testes e uma segunda cópia do app em desenvolvimento).
pub const PORT_VAR: &str = "IA_SH_CHAT_PORT";
/// Prefixo dos ids das conversas do Llama Chat no `conversas.db`.
pub const ID_PREFIX: &str = "llama-";
/// Versão do Llama Chat embutido.
const VERSION: &str = "b12973";
/// O chat leva imagens em data URL: o limite do corpo é largo.
const BODY_LIMIT: usize = 64 * 1024 * 1024;
/// No máximo tantas conversas por cópia (a página manda as que mudaram).
const SYNC_MAX: usize = 500;
/// Na resposta do chat: o pedido trazia ferramentas e elas saíram, porque o modelo não as usa.
pub const TOOLS_DROPPED_HEADER: &str = "x-ia-sh-sem-ferramentas";
/// Na recusa por memória: o degrau de contexto que cabe agora (o "Tentar com <degrau>").
pub const FITS_HEADER: &str = "x-ia-sh-tentar-com";
/// No pedido de chat: um degrau de contexto só deste pedido (o clique no "Tentar com <degrau>").
pub const TIER_HEADER: &str = "x-ia-sh-degrau";
/// Por quanto tempo vale o `/props` que o edge deu. Cada leitura de um modelo rodando conta como
/// atividade no llama-swap (renova o TTL dele): nunca em laço, só quando o Llama Chat pede o
/// `/props`.
const EDGE_PROPS_TTL: Duration = Duration::from_secs(10);

/// A porta da variável [`PORT_VAR`], ou a padrão.
pub fn port_from_env() -> u16 {
    std::env::var(PORT_VAR)
        .ok()
        .and_then(|p| p.trim().parse().ok())
        .unwrap_or(DEFAULT_PORT)
}

#[derive(Clone)]
struct ChatUi {
    inner: Arc<Inner>,
    /// `127.0.0.1:<porta>`: o único `Host` aceito.
    host: String,
    /// `http://127.0.0.1:<porta>`: o único `Origin` aceito fora do `GET`.
    origin: String,
    /// Os pedidos de chat em andamento, para a linha de estado.
    live: Arc<Mutex<Live>>,
    /// O último `/props` que o edge deu (ou a falta dele), por modelo, por [`EDGE_PROPS_TTL`].
    edge_props: Arc<Mutex<Option<EdgeProps>>>,
}

/// O que o edge respondeu ao `/v1/models/{id}/props` de um modelo, e quando.
struct EdgeProps {
    model: String,
    at: Instant,
    props: Option<Value>,
}

impl RealBackend {
    /// Abre a porta do Llama Chat. Sem ela (já em uso), o chat do app avisa e a interface
    /// personalizada segue funcionando. Quem chama serve com [`serve_chat_ui`](Self::serve_chat_ui).
    pub fn bind_chat_ui(&self, port: u16) -> Result<std::net::TcpListener, String> {
        let bound = std::net::TcpListener::bind(("127.0.0.1", port)).and_then(|listener| {
            listener.set_nonblocking(true)?;
            let port = listener.local_addr()?.port();
            Ok((listener, port))
        });
        match bound {
            Ok((listener, port)) => {
                *lock(&self.inner.chat_ui) = Some(Ok(format!("http://127.0.0.1:{port}")));
                Ok(listener)
            }
            Err(e) => {
                let message = format!(
                    "O Llama Chat não pôde abrir na porta {port} ({e}). O chat usa a interface personalizada."
                );
                self.inner.notice(message.clone());
                *lock(&self.inner.chat_ui) = Some(Err(message.clone()));
                Err(message)
            }
        }
    }

    /// Serve o Llama Chat na porta aberta por [`bind_chat_ui`](Self::bind_chat_ui) até o app
    /// fechar. Precisa de um runtime Tokio.
    pub async fn serve_chat_ui(&self, listener: std::net::TcpListener) -> std::io::Result<()> {
        let port = listener.local_addr()?.port();
        let listener = tokio::net::TcpListener::from_std(listener)?;
        let state = ChatUi {
            inner: Arc::clone(&self.inner),
            host: format!("127.0.0.1:{port}"),
            origin: format!("http://127.0.0.1:{port}"),
            live: Arc::default(),
            edge_props: Arc::default(),
        };
        axum::serve(listener, router(state)).await
    }

    /// Onde está o Llama Chat, ou por que ele não abriu.
    pub(super) fn chat_ui_info(&self) -> ChatUiInfo {
        match lock(&self.inner.chat_ui).clone() {
            Some(Ok(url)) => ChatUiInfo {
                url: Some(url),
                reason: None,
            },
            Some(Err(reason)) => ChatUiInfo {
                url: None,
                reason: Some(reason),
            },
            None => ChatUiInfo {
                url: None,
                reason: Some("O Llama Chat ainda não abriu.".into()),
            },
        }
    }
}

fn router(state: ChatUi) -> Router {
    Router::new()
        .route("/props", get(props))
        .route("/v1/models", get(models))
        .route("/v1/chat/completions", post(chat))
        .route("/v1/chat/completions/control", post(control))
        // sem retomada de respostas em andamento: a lista vazia diz que não há o que retomar
        .route(
            "/v1/streams/lookup",
            post(|| async { axum::Json(json!([])) }),
        )
        .route("/config.json", get(|| async { axum::Json(json!({})) }))
        .route(
            "/build.json",
            get(|| async { axum::Json(json!({ "version": VERSION })) }),
        )
        .route("/ia-sh/conversas", post(sync))
        .route("/ia-sh/estado", get(estado))
        .route(
            "/ia-sh/ahri-tema.css",
            get(|| async { file_response("ahri-tema.css", assets::AHRI_THEME) }),
        )
        .route("/ia-sh/{*path}", get(extra_asset))
        // as ferramentas do servidor e o proxy de CORS ficam desligados, como num llama-server
        // sem `--tools` nem `--ui-mcp-proxy`
        .route("/tools", any(disabled))
        .route("/tools/{*rest}", any(disabled))
        .route("/cors-proxy", any(disabled))
        .fallback(asset)
        .layer(DefaultBodyLimit::max(BODY_LIMIT))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Erro no formato que o Llama Chat mostra (o do OpenAI).
fn api_error(status: StatusCode, message: &str) -> Response {
    let body = json!({ "error": { "code": status.as_u16(), "message": message, "type": "ia_sh" } });
    (status, axum::Json(body)).into_response()
}

async fn disabled() -> Response {
    api_error(StatusCode::FORBIDDEN, "Recurso desligado no Local AI.")
}

/// Só `127.0.0.1:<porta>`; fora do `GET`, só a própria página.
async fn guard(State(ui): State<ChatUi>, req: Request, next: Next) -> Response {
    let headers = req.headers();
    let text = |name: header::HeaderName| headers.get(name).and_then(|v| v.to_str().ok());
    if text(header::HOST) != Some(ui.host.as_str()) {
        return api_error(StatusCode::MISDIRECTED_REQUEST, "Endereço não aceito.");
    }
    let reads = matches!(*req.method(), Method::GET | Method::HEAD);
    if !reads && text(header::ORIGIN) != Some(ui.origin.as_str()) {
        return api_error(StatusCode::FORBIDDEN, "Pedido de outra página.");
    }
    let mut response = next.run(req).await;
    let out = response.headers_mut();
    out.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    // A página só abre dentro da janela do app (e, compilado para teste, na prévia local).
    let ancestors = if cfg!(debug_assertions) {
        "frame-ancestors 'self' http://tauri.localhost https://tauri.localhost tauri://localhost http://127.0.0.1:*"
    } else {
        "frame-ancestors 'self' http://tauri.localhost https://tauri.localhost tauri://localhost"
    };
    out.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(ancestors),
    );
    response
}

/* ---- Arquivos ---- */

fn content_type(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "webmanifest" => "application/manifest+json",
        _ => "application/octet-stream",
    }
}

fn file_response(path: &str, bytes: impl Into<Body>) -> Response {
    // Sempre relido: o app traduz e ajusta os módulos na hora de servir, com o nome do original.
    // Guardado como "imutável", um módulo de uma versão anterior do app ficaria para sempre no
    // cache do WebView2. Vem de 127.0.0.1: reler custa pouco.
    (
        [
            (header::CONTENT_TYPE, content_type(path)),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        bytes.into(),
    )
        .into_response()
}

fn find(files: &'static [(&'static str, &'static [u8])], path: &str) -> Option<&'static [u8]> {
    files
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, b)| *b)
}

/// O `index.html` do Llama Chat com o que o app acrescenta: o idioma, o script antes de tudo (o
/// tema e a primeira visita valem já na abertura) e, por último, o tema Ahri e o estilo do app.
fn index_html() -> String {
    let original = find(assets::LLAMA_CHAT, "index.html")
        .map(String::from_utf8_lossy)
        .unwrap_or_default();
    original
        .replacen("<html lang=\"en\">", "<html lang=\"pt-BR\">", 1)
        .replacen(
            "<head>",
            "<head>\n\t\t<script src=\"./ia-sh/llama.js\"></script>",
            1,
        )
        .replacen(
            "</head>",
            "\t<link rel=\"stylesheet\" href=\"./ia-sh/ahri-tema.css\">\n\t\t<link rel=\"stylesheet\" href=\"./ia-sh/llama.css\">\n\t</head>",
            1,
        )
}

/// O Llama Chat em português, na hora de servir os módulos: `(arquivo, texto como está no
/// módulo, texto no lugar)`. Cada texto vai com o que o cerca (a crase, o `label:`, a tag), para
/// nunca trocar uma tecla ou um identificador com o mesmo nome. A tabela é da versão `b12973`:
/// o teste `every_translation_finds_its_text` aponta o que sumiu numa versão nova.
pub(super) const TRANSLATIONS: &[(&str, &str, &str)] = &[
    (
        MAIN,
        "`Images require a vision-capable model`",
        "`Imagens precisam de um modelo com visão`",
    ),
    (
        MAIN,
        "`Audio files require an audio-capable model`",
        "`Áudio precisa de um modelo que aceite áudio`",
    ),
    (
        MAIN,
        "`Video files require a video-capable model`",
        "`Vídeos precisam de um modelo que aceite vídeo`",
    ),
    (MAIN, "`text files`", "`arquivos de texto`"),
    (MAIN, "`Recents`", "`Recentes`"),
    (MAIN, ">Stop</span>", ">Parar</span>"),
    (
        MAIN,
        "n=(e,t)=>`${e} ${t}${e===1?``:`s`} ago`",
        "n=(e,t)=>`há ${e} ${t===`minute`?`minuto`:t===`hour`?`hora`:`dia`}${e===1?``:`s`}`",
    ),
    (MAIN, "`just now`", "`agora`"),
    (
        MAIN,
        "placeholder=\"Search\" role=\"combobox\"",
        "placeholder=\"Buscar conversas\" role=\"combobox\"",
    ),
    (MAIN, "M7(n,()=>`Close`", "M7(n,()=>`Fechar`"),
    (MAIN, "M7(r,()=>`Navigate`", "M7(r,()=>`Navegar`"),
    (MAIN, "M7(x(i),()=>`Open`", "M7(x(i),()=>`Abrir`"),
    (MAIN, "M7(e,()=>`Back`", "M7(e,()=>`Voltar`"),
    (MAIN, ">Hello there</h1>", ">Olá</h1>"),
    (
        MAIN,
        "`Type a message`} or upload\n\t\t\tfiles to get started`",
        "`Escreva uma mensagem`} ou envie\n\t\t\tarquivos para começar`",
    ),
    (MAIN, "`Type a message...`", "`Escreva uma mensagem...`"),
    (MAIN, "`New chat`", "`Nova conversa`"),
    (MAIN, "`Search`", "`Buscar`"),
    (MAIN, "`Search conversations...`", "`Buscar conversas...`"),
    (
        SEARCH_PAGE,
        "`Search conversations...`",
        "`Buscar conversas...`",
    ),
    (MAIN, "`Recent conversations`", "`Recentes`"),
    (MAIN, "`Ungrouped`", "`Sem grupo`"),
    // os menus da barra lateral (conversa, grupo, seção) e o que eles abrem; antes das genéricas,
    // porque o "Edit" do menu da conversa renomeia
    (
        MAIN,
        "label:t.conversation.pinned?`Unpin`:`Pin`",
        "label:t.conversation.pinned?`Desafixar`:`Fixar`",
    ),
    (
        MAIN,
        "label:`Edit`,onclick:l(()=>oV.openConversationRename",
        "label:`Renomear`,onclick:l(()=>oV.openConversationRename",
    ),
    (MAIN, "`Move to group`", "`Mover para um grupo`"),
    (MAIN, "label:`Remove from group`", "label:`Tirar do grupo`"),
    (
        MAIN,
        "label:`Export`,onclick:l(()=>void Q.downloadConversation",
        "label:`Exportar`,onclick:l(()=>void Q.downloadConversation",
    ),
    (
        MAIN,
        "label:`Select`,onclick:l(t.onEnterSelectionMode)",
        "label:`Selecionar`,onclick:l(t.onEnterSelectionMode)",
    ),
    (MAIN, "label:`Open in new tab`", "label:`Abrir em nova aba`"),
    (MAIN, "`Pinned`", "`Fixadas`"),
    (
        MAIN,
        "placeholder:`Search groups`",
        "placeholder:`Buscar grupos`",
    ),
    (MAIN, "<span>New group</span>", "<span>Novo grupo</span>"),
    (MAIN, "`New group`", "`Novo grupo`"),
    (MAIN, "`Rename group`", "`Renomear o grupo`"),
    (
        MAIN,
        "`Choose a new name for this group.`",
        "`Escolha um novo nome para o grupo.`",
    ),
    (
        MAIN,
        "`Name a group to sort chats into.`",
        "`Dê um nome ao grupo para organizar as conversas.`",
    ),
    (
        MAIN,
        "for:`group-name`,children:(e,t)=>{R();var n=Xe(`Name`)",
        "for:`group-name`,children:(e,t)=>{R();var n=Xe(`Nome`)",
    ),
    (
        MAIN,
        "placeholder:`e.g. Research`",
        "placeholder:`Por exemplo, Pesquisa`",
    ),
    (MAIN, "`Create group`", "`Criar o grupo`"),
    (
        MAIN,
        "`Search or create a group`",
        "`Buscar ou criar um grupo`",
    ),
    (MAIN, ">No matching groups<", ">Nenhum grupo encontrado<"),
    (
        MAIN,
        ">Start a chat in this group<",
        ">Começar uma conversa neste grupo<",
    ),
    (
        MAIN,
        "tooltip:`New chat in group`",
        "tooltip:`Nova conversa no grupo`",
    ),
    (
        MAIN,
        "`New chat in ${t.group.name??``}`",
        "`Nova conversa em ${t.group.name??``}`",
    ),
    (
        MAIN,
        "triggerTooltip:`Group actions`",
        "triggerTooltip:`Ações do grupo`",
    ),
    (
        MAIN,
        "triggerTooltip:`More actions`",
        "triggerTooltip:`Mais ações`",
    ),
    (MAIN, "`${G(f)??``} actions`", "`Ações de ${G(f)??``}`"),
    (
        MAIN,
        "t.expanded?`Show less`:`Show more`",
        "t.expanded?`Mostrar menos`:`Mostrar mais`",
    ),
    (
        MAIN,
        "`<!> Rename conversation`",
        "`<!> Renomear a conversa`",
    ),
    (
        MAIN,
        "Xe(`Choose a new title for this conversation.`)",
        "Xe(`Escolha um novo título para a conversa.`)",
    ),
    (
        MAIN,
        "placeholder:`Conversation title`",
        "placeholder:`Título da conversa`",
    ),
    (
        MAIN,
        ">Conversation title</label>",
        ">Título da conversa</label>",
    ),
    (
        MAIN,
        "title:`Delete Conversation`",
        "title:`Apagar a conversa`",
    ),
    (
        MAIN,
        "`Are you sure you want to delete this conversation? This action cannot be undone and will permanently remove all messages in this conversation.`",
        "`Apagar esta conversa? Não dá para desfazer: todas as mensagens dela serão apagadas para sempre.`",
    ),
    // o modo de seleção, que o "Selecionar" abre
    (
        MAIN,
        "`Unavailable for mixed state selection`",
        "`Indisponível: a seleção mistura conversas fixadas e não fixadas`",
    ),
    (
        MAIN,
        "t.selectedCount===1?`Unpin`:`Unpin all`:t.selectedCount===1?`Pin`:`Pin all`:`Pin`",
        "t.selectedCount===1?`Desafixar`:`Desafixar todas`:t.selectedCount===1?`Fixar`:`Fixar todas`:`Fixar`",
    ),
    (
        MAIN,
        "G(c)?`Deselect all`:`Select all`",
        "G(c)?`Desmarcar todas`:`Marcar todas`",
    ),
    (MAIN, "(G(s),`Export`)", "(G(s),`Exportar`)"),
    (MAIN, "`Export selected`", "`Exportar as selecionadas`"),
    (MAIN, "`Delete selected`", "`Apagar as selecionadas`"),
    (MAIN, "`Exit bulk selection mode`", "`Sair da seleção`"),
    (
        MAIN,
        "t.selectedCount===1?`Delete`:`Delete ${t.selectedCount}`",
        "t.selectedCount===1?`Apagar`:`Apagar ${t.selectedCount}`",
    ),
    (
        MAIN,
        "`This action cannot be undone. The selected conversation${G(n)??``} and ${G(i)??``} messages will be permanently removed, including any forks.`",
        "`Não dá para desfazer. ${G(n)?`As conversas selecionadas e as mensagens delas serão apagadas`:`A conversa selecionada e as mensagens dela serão apagadas`} para sempre, com as ramificações.`",
    ),
    (
        MAIN,
        "`Delete ${G(s)??``} conversation${G(c)??``}`",
        "`Apagar ${G(s)??``} conversa${G(c)??``}`",
    ),
    // curto: a barra corta o que passa de uns 65 px
    (
        MAIN,
        "`${t.selectedCount??``} / ${t.visibleCount??``} selected`",
        "`${t.selectedCount??``} de ${t.visibleCount??``}`",
    ),
    (
        MAIN,
        "`Deselect ${t.conversation.name}`:`Select ${t.conversation.name}`",
        "`Desmarcar ${t.conversation.name}`:`Marcar ${t.conversation.name}`",
    ),
    (
        MAIN,
        "aria-label=\"Bulk actions for selected conversations\"",
        "aria-label=\"Ações das conversas selecionadas\"",
    ),
    // a janela de apagar e a de ramificar uma mensagem
    (
        MAIN,
        "`Delete ${i.deletionInfo.totalCount} Messages`:`Delete`",
        "`Apagar ${i.deletionInfo.totalCount} mensagens`:`Apagar`",
    ),
    (
        MAIN,
        "`This will delete ${i.deletionInfo.totalCount} messages including: ${i.deletionInfo.userMessages} user message${i.deletionInfo.userMessages>1?`s`:``} and ${i.deletionInfo.assistantMessages} assistant response${i.deletionInfo.assistantMessages>1?`s`:``}. All messages in this branch and their responses will be permanently removed. This action cannot be undone.`",
        "`Isto apaga ${i.deletionInfo.totalCount} mensagens: ${i.deletionInfo.userMessages} sua${i.deletionInfo.userMessages>1?`s`:``} e ${i.deletionInfo.assistantMessages} resposta${i.deletionInfo.assistantMessages>1?`s`:``} do modelo. Todas as mensagens deste ramo e as respostas delas serão apagadas para sempre. Não dá para desfazer.`",
    ),
    (
        MAIN,
        "`Are you sure you want to delete this message? This action cannot be undone.`",
        "`Apagar esta mensagem? Não dá para desfazer.`",
    ),
    (MAIN, "title:`Delete Message`", "title:`Apagar a mensagem`"),
    (MAIN, "confirmText:`Fork`", "confirmText:`Ramificar`"),
    (
        MAIN,
        "description:`Create a new conversation branching from this message.`",
        "description:`Cria uma conversa nova que parte desta mensagem.`",
    ),
    (
        MAIN,
        "title:`Fork Conversation`",
        "title:`Ramificar a conversa`",
    ),
    (
        MAIN,
        "for:`fork-name`,children:(e,t)=>{R();var n=Xe(`Title`)",
        "for:`fork-name`,children:(e,t)=>{R();var n=Xe(`Título`)",
    ),
    (
        MAIN,
        "placeholder:`Enter fork name`",
        "placeholder:`Nome da conversa nova`",
    ),
    (
        MAIN,
        "Xe(`Include all attachments`)",
        "Xe(`Levar todos os anexos`)",
    ),
    // a edição de uma mensagem e a janela de descartar as mudanças
    (
        MAIN,
        "for=\"save-only-switch\">Update without re-sending</label>",
        "for=\"save-only-switch\">Atualizar sem reenviar</label>",
    ),
    (
        MAIN,
        "for=\"branch-after-edit\">Branch conversation after edit</label>",
        "for=\"branch-after-edit\">Ramificar a conversa depois de editar</label>",
    ),
    (MAIN, "`<!> Cancel`", "`<!> Cancelar`"),
    (MAIN, "`<!> Save`", "`<!> Salvar`"),
    (
        MAIN,
        "placeholder:`Edit your message...`",
        "placeholder:`Edite a mensagem...`",
    ),
    (
        MAIN,
        "placeholder=\"Edit system message...\"",
        "placeholder=\"Edite a mensagem de sistema...\"",
    ),
    (
        MAIN,
        "cancelText:`Keep editing`,confirmText:`Discard`,description:`You have unsaved changes. Are you sure you want to discard them?`",
        "cancelText:`Continuar editando`,confirmText:`Descartar`,description:`Há mudanças que não foram salvas. Descartar mesmo assim?`",
    ),
    (
        MAIN,
        "title:`Discard changes?`",
        "title:`Descartar as mudanças?`",
    ),
    // Importar e exportar (Configurações → Chat)
    (
        MAIN,
        "DELETE:`Delete`,DELETE_ALL:`Delete all conversations`,DELETE_ALL_NOTE:`Permanently delete all conversations and their messages. This action cannot be undone. Consider exporting your conversations first if you want to keep a backup.`,DELETE_ALL_TITLE:`Delete All`,EXPORT:`Export`,IMPORT:`Import`,IMPORT_NOTE:`Bring in one or more conversations, your settings, or both at once. You see what each file holds before anything changes; conversations already in your library are left as they are.`,IMPORT_NOTE_SHORT:`Conversations, your settings or both, from a .jsonl, a .zip or a .json. You see what each file holds before anything changes.`,INCLUDE_SENSITIVE:`Include API keys and MCP server headers`,SENSITIVE_INCLUDED:`The file will hold your credentials: share it with no one you do not trust.`,SENSITIVE_LEFT_OUT:`Left out by default to keep your credentials safe.`",
        "DELETE:`Apagar`,DELETE_ALL:`Apagar todas as conversas`,DELETE_ALL_NOTE:`Apaga para sempre todas as conversas e as mensagens delas. Não dá para desfazer. Se quiser guardar uma cópia, exporte as conversas antes.`,DELETE_ALL_TITLE:`Apagar tudo`,EXPORT:`Exportar`,IMPORT:`Importar`,IMPORT_NOTE:`Traga uma ou mais conversas, os ajustes ou os dois de uma vez. Você vê o que cada arquivo traz antes de qualquer mudança; as conversas que já estão aqui ficam como estão.`,IMPORT_NOTE_SHORT:`Conversas, ajustes ou os dois, de um .jsonl, um .zip ou um .json. Você vê o que cada arquivo traz antes de qualquer mudança.`,INCLUDE_SENSITIVE:`Incluir as chaves de API e os cabeçalhos dos servidores MCP`,SENSITIVE_INCLUDED:`O arquivo vai guardar as suas credenciais: não o passe a quem você não confia.`,SENSITIVE_LEFT_OUT:`Ficam de fora por padrão, para as suas credenciais ficarem seguras.`",
    ),
    (
        MAIN,
        "description:`Pick which ones: one is saved as a JSONL file, several as a ZIP.`,label:`Conversations`",
        "description:`Escolha quais: uma vira um arquivo JSONL, várias, um ZIP.`,label:`Conversas`",
    ),
    (
        MAIN,
        "description:`Your chat settings and preferences as a JSON file.`,label:`Settings`",
        "description:`Os ajustes e as preferências do chat num arquivo JSON.`,label:`Ajustes`",
    ),
    (
        MAIN,
        "description:`All conversations and settings in one ZIP, to restore in one drop.`,label:`Everything`",
        "description:`Todas as conversas e os ajustes num ZIP, para restaurar tudo de uma vez.`,label:`Tudo`",
    ),
    (
        MAIN,
        "<span class=\"text-label\">Drop files here or click to browse</span>",
        "<span class=\"text-label\">Solte os arquivos aqui ou clique para escolher</span>",
    ),
    (
        MAIN,
        "A conversation (.jsonl), several in a .zip, settings (.json) or a full backup</span>",
        "Uma conversa (.jsonl), várias num .zip, os ajustes (.json) ou uma cópia completa</span>",
    ),
    (
        MAIN,
        "`Select Conversations to ${t.mode===`export`?`Export`:`Import`}`",
        "`${t.mode===`export`?`Escolha as conversas para exportar`:`Escolha as conversas para importar`}`",
    ),
    (
        MAIN,
        "Xe(`Choose which conversations you want to export. Selected conversations will be downloaded\n\t\t\t\t\t\tas a JSON file.`)",
        "Xe(`As conversas marcadas são baixadas num arquivo JSON.`)",
    ),
    (
        MAIN,
        "Xe(`Choose which conversations you want to import. Selected conversations will be merged\n\t\t\t\t\t\twith your existing conversations.`)",
        "Xe(`As conversas marcadas se juntam às que você já tem.`)",
    ),
    (
        MAIN,
        "`(${G(s).length??``} shown)`",
        "`(${G(s).length??``} na lista)`",
    ),
    (
        MAIN,
        "`No conversations found matching \"${G(i)??``}\"`",
        "`Nenhuma conversa com \"${G(i)??``}\"`",
    ),
    (MAIN, "`Untitled conversation`", "`Conversa sem título`"),
    // A instrução do "Pedir um título ao modelo": em inglês, o título de uma conversa em português
    // podia vir em inglês (10/12). O llama.js troca a padrão antiga guardada pela desta.
    (
        MAIN,
        "DEFAULT_PROMPT:`Based on the following interaction, generate a short, concise title (maximum 6-8 words) that captures the main topic. Return ONLY the title text, nothing else. Do not use quotes.\n\nUser: {{USER}}\n\nAssistant: {{ASSISTANT}}\n\nTitle:`",
        "DEFAULT_PROMPT:`Com base na conversa abaixo, dê um título curto (de 6 a 8 palavras no máximo) com o assunto principal, no idioma da conversa. Responda só com o título, sem mais nada e sem aspas.\n\nUsuário: {{USER}}\n\nAssistente: {{ASSISTANT}}\n\nTítulo:`",
    ),
    (
        MAIN,
        "`${t.mode===`export`?`Export`:`Import`} (${G(a).size??``})`",
        "`${t.mode===`export`?`Exportar`:`Importar`} (${G(a).size??``})`",
    ),
    (
        MAIN,
        "`${G(a).size??``} of ${t.conversations.length??``} selected `",
        "`${G(a).size??``} de ${t.conversations.length??``} marcadas `",
    ),
    (
        MAIN,
        "<th class=\"p-3 text-left text-label\">Conversation Name</th><th class=\"w-32 p-3 text-left text-label\">Messages</th>",
        "<th class=\"p-3 text-left text-label\">Conversa</th><th class=\"w-32 p-3 text-left text-label\">Mensagens</th>",
    ),
    (
        MAIN,
        "Xe(`Import conversation?`)",
        "Xe(`Importar a conversa?`)",
    ),
    (MAIN, "Xe(`Import settings?`)", "Xe(`Importar os ajustes?`)"),
    (
        MAIN,
        ">No settings would change.</p>",
        ">Nenhum ajuste mudaria.</p>",
    ),
    (MAIN, "Xe(`Import`)", "Xe(`Importar`)"),
    (
        MAIN,
        "`<!> Imported Conversations`",
        "`<!> Conversas importadas`",
    ),
    (
        MAIN,
        "`${t.conversations.length??``} conversation${t.conversations.length===1?``:`s`} imported. Select\n\t\t\t\t\tone to open it.`",
        "`${t.conversations.length??``} conversa${t.conversations.length===1?``:`s`} importada${t.conversations.length===1?``:`s`}. Escolha uma para abrir.`",
    ),
    (
        MAIN,
        "`Are you sure you want to delete all conversations? This action cannot be undone and will permanently remove all your conversations and messages.`",
        "`Apagar todas as conversas? Não dá para desfazer: todas as conversas e mensagens serão apagadas para sempre.`",
    ),
    (
        MAIN,
        "confirmText:`Delete All`",
        "confirmText:`Apagar tudo`",
    ),
    // os avisos (Xw) que podem aparecer aqui
    (
        MAIN,
        "Xw.success(`Settings exported`)",
        "Xw.success(`Ajustes exportados`)",
    ),
    (
        MAIN,
        "Xw.success(`Exported ${e.length} conversation${e.length===1?``:`s`} and settings`)",
        "Xw.success(`${e.length} conversa${e.length===1?``:`s`} e os ajustes exportados`)",
    ),
    (
        MAIN,
        "Xw.success(`Exported ${t.length} conversation${t.length===1?``:`s`}`)",
        "Xw.success(`${t.length} conversa${t.length===1?``:`s`} exportada${t.length===1?``:`s`}`)",
    ),
    (
        MAIN,
        "Xw.error(`Export failed`)",
        "Xw.error(`A exportação falhou`)",
    ),
    (
        MAIN,
        "`No conversations to export`",
        "`Nenhuma conversa para exportar`",
    ),
    (
        MAIN,
        "Xw.error(`Failed to export conversations`)",
        "Xw.error(`Não foi possível exportar as conversas`)",
    ),
    (
        MAIN,
        "Xw.info(`No conversations to delete`)",
        "Xw.info(`Nenhuma conversa para apagar`)",
    ),
    (
        MAIN,
        "Xw.error(`Failed to delete conversations`)",
        "Xw.error(`Não foi possível apagar as conversas`)",
    ),
    (
        MAIN,
        "Xw.success(`All conversations deleted`)",
        "Xw.success(`Todas as conversas foram apagadas`)",
    ),
    (
        MAIN,
        "Xw.error(`${t.name} is not a Llama Chat export`)",
        "Xw.error(`${t.name} não é uma exportação do Llama Chat`)",
    ),
    (
        MAIN,
        "Xw.success(`Conversation forked`)",
        "Xw.success(`Conversa ramificada`)",
    ),
    (
        MAIN,
        "Xw.error(`Failed to fork conversation`)",
        "Xw.error(`Não foi possível ramificar a conversa`)",
    ),
    (
        MAIN,
        "Xw.error(`Failed to update pin state`)",
        "Xw.error(`Não foi possível fixar ou desafixar`)",
    ),
    (MAIN, "`Message copied to clipboard`", "`Mensagem copiada`"),
    (
        MAIN,
        "t=`Copied to clipboard`,n=`Failed to copy to clipboard`",
        "t=`Copiado`,n=`Não foi possível copiar`",
    ),
    (
        MAIN,
        "t=`Code copied to clipboard`,n=`Failed to copy code`",
        "t=`Código copiado`,n=`Não foi possível copiar o código`",
    ),
    (
        MAIN,
        "Xw.success(`PDF \"${i.name}\" processed as ${t.length} images for vision model.`",
        "Xw.success(`PDF \"${i.name}\" lido como ${t.length} imagens.`",
    ),
    (
        MAIN,
        "Xw.success(`PDF \"${i.name}\" processed as text content.`",
        "Xw.success(`PDF \"${i.name}\" lido como texto.`",
    ),
    (
        MAIN,
        "Xw.success(`PDF parsing as images enabled!`",
        "Xw.success(`PDFs lidos como imagens.`",
    ),
    (
        MAIN,
        "Xw.warning(`PDF setting changed: Non-vision model detected, PDFs will be processed as text instead of images.`",
        "Xw.warning(`O modelo não lê imagens: os PDFs serão lidos como texto.`",
    ),
    (
        MAIN,
        "Xw.info(`You can enable parsing PDF as images with vision models.`,{action:{label:`Enable PDF as Images`",
        "Xw.info(`Com um modelo que lê imagens, os PDFs podem ser lidos como imagens.`,{action:{label:`Ler PDFs como imagens`",
    ),
    // a janela de erro do servidor e as falhas de conexão
    (
        MAIN,
        "`TCP Timeout`:`Server Error`",
        "`Sem resposta`:`Erro do servidor`",
    ),
    (
        MAIN,
        "`The request did not receive a response from the server before timing out.`:`The server responded with an error message. Review the details below.`",
        "`O servidor não respondeu a tempo.`:`O servidor respondeu com um erro. Veja os detalhes abaixo.`",
    ),
    (
        MAIN,
        "<span class=\"font-medium\">Context size:</span>",
        "<span class=\"font-medium\">Tamanho do contexto:</span>",
    ),
    (
        MAIN,
        "<span class=\"font-medium\">Prompt tokens:</span>",
        "<span class=\"font-medium\">Tokens do prompt:</span>",
    ),
    (MAIN, "Xe(`Close`)", "Xe(`Fechar`)"),
    (
        MAIN,
        "<span class=\"sr-only\">Close</span>",
        "<span class=\"sr-only\">Fechar</span>",
    ),
    (
        MAIN,
        "HTTP:{ACCESS_DENIED:`Access denied`,GENERIC:`Request failed`,INTERNAL_ERROR:`Server error - check server logs`,NOT_FOUND:`Not found`,TEMPORARILY_UNAVAILABLE:`Server temporarily unavailable`},NETWORK:{GENERIC:`Failed to connect to server`,NXDOMAIN:`Server not found - check server address`,REFUSED:`Connection refused - server may be offline`,TIMEOUT:`Request timed out`,UNREACHABLE:`Server is not running or unreachable`}",
        "HTTP:{ACCESS_DENIED:`Acesso negado`,GENERIC:`O pedido falhou`,INTERNAL_ERROR:`Erro no servidor: veja o registro dele`,NOT_FOUND:`Não encontrado`,TEMPORARILY_UNAVAILABLE:`Servidor indisponível no momento`},NETWORK:{GENERIC:`Não foi possível falar com o servidor`,NXDOMAIN:`Servidor não encontrado: confira o endereço`,REFUSED:`Conexão recusada: o servidor pode estar desligado`,TIMEOUT:`O pedido demorou demais`,UNREACHABLE:`O servidor não está rodando ou não responde`}",
    ),
    (
        MAIN,
        "Error(o?`Stream connection lost and its session is gone`:`Stream connection lost and could not be resumed`)",
        "Error(o?`A conexão com a resposta caiu, e o servidor já a descartou`:`A conexão com a resposta caiu e não pôde ser retomada`)",
    ),
    (MAIN, "Error(`Stream error`)", "Error(`Erro na resposta`)"),
    // a janela de anexos que o modelo não aceita e a de arquivos vazios
    (
        MAIN,
        "Xe(`File Upload Error`)",
        "Xe(`Não foi possível anexar`)",
    ),
    (
        MAIN,
        "Xe(`Some files cannot be uploaded with the current model.`)",
        "Xe(`O modelo atual não aceita alguns destes arquivos.`)",
    ),
    (
        MAIN,
        ">File type not supported</p>",
        ">Tipo de arquivo não aceito</p>",
    ),
    (
        MAIN,
        ">Unsupported File Types</h4>",
        ">Tipos de arquivo não aceitos</h4>",
    ),
    (
        MAIN,
        "`Not supported by current model`",
        "`O modelo atual não aceita`",
    ),
    (
        MAIN,
        ">This model supports:</h4>",
        ">Este modelo aceita:</h4>",
    ),
    (MAIN, "Xe(`Got it`)", "Xe(`Entendi`)"),
    (MAIN, "`<!> Empty Files Detected`", "`<!> Arquivos vazios`"),
    (MAIN, ">Empty Files:</div>", ">Arquivos vazios:</div>"),
    (MAIN, ">What happened:</div>", ">O que aconteceu:</div>"),
    (
        MAIN,
        "<li>Empty files cannot be processed or sent to the AI model</li> <li>These files have been automatically removed from your attachments</li> <li>You can try uploading files with content instead</li>",
        "<li>Um arquivo vazio não pode ser lido nem enviado ao modelo</li> <li>Eles saíram dos anexos</li> <li>Anexe arquivos com conteúdo</li>",
    ),
    (
        MAIN,
        "Xe(`The following files are empty and have been removed from your attachments:`)",
        "Xe(`Estes arquivos estão vazios e saíram dos anexos:`)",
    ),
    (MAIN, "`No conversations available`", "`Nenhuma conversa`"),
    (
        MAIN,
        ">No conversations yet</p>",
        ">Nenhuma conversa ainda</p>",
    ),
    (MAIN, "`Close Sidebar`", "`Recolher a barra lateral`"),
    (MAIN, "`Open Sidebar`", "`Abrir a barra lateral`"),
    (MAIN, "`Go to start`", "`Ir para o início`"),
    (MAIN, "`Today`", "`Hoje`"),
    (MAIN, "`Yesterday`", "`Ontem`"),
    (MAIN, "`Settings`", "`Configurações`"),
    (MAIN, "`Collapse navigation`", "`Recolher a barra lateral`"),
    (MAIN, "`Expand navigation`", "`Abrir a barra lateral`"),
    (
        LAYOUT,
        "`Collapse navigation`",
        "`Recolher a barra lateral`",
    ),
    (LAYOUT, "`Expand navigation`", "`Abrir a barra lateral`"),
    // o layout: a importação de conversas e ajustes, os avisos e a versão nova
    (
        LAYOUT,
        "B(`Update available`)",
        "B(`Versão nova disponível`)",
    ),
    (
        LAYOUT,
        ">A new version is available. Reload to update.</p>",
        ">Há uma versão nova. Recarregue para atualizar.</p>",
    ),
    (LAYOUT, "B(`Reload`)", "B(`Recarregar`)"),
    (
        LAYOUT,
        "`\"${A.ui.openImported.conv.name}\" was already in your library. Open it now?`:`\"${A.ui.openImported?.conv.name??``}\" is now in your library. Open it now?`",
        "`\"${A.ui.openImported.conv.name}\" já estava aqui. Abrir agora?`:`\"${A.ui.openImported?.conv.name??``}\" foi importada. Abrir agora?`",
    ),
    (
        LAYOUT,
        "`Already in your library`:`Conversation imported`",
        "`A conversa já estava aqui`:`Conversa importada`",
    ),
    (
        LAYOUT,
        "cancelText:`Not now`,confirmText:`Open`",
        "cancelText:`Agora não`,confirmText:`Abrir`",
    ),
    (
        LAYOUT,
        "`Skipped ${a.length} conversation${a.length===1?``:`s`} already in your library`",
        "`${a.length===1?`1 conversa já estava aqui e ficou de fora`:`${a.length} conversas já estavam aqui e ficaram de fora`}`",
    ),
    (
        LAYOUT,
        "`The same conversation was dropped twice, keeping the newest copy`:`${n} conversations were dropped more than once, keeping the newest copies`",
        "`A mesma conversa veio duas vezes: fica a cópia mais nova`:`${n} conversas vieram mais de uma vez: ficam as cópias mais novas`",
    ),
    (
        LAYOUT,
        "q.error(`Failed to import conversations`)",
        "q.error(`Não foi possível importar as conversas`)",
    ),
    (
        LAYOUT,
        "q.error(`Failed to import conversation`)",
        "q.error(`Não foi possível importar a conversa`)",
    ),
    (
        LAYOUT,
        "q.error(`Failed to import settings`)",
        "q.error(`Não foi possível importar os ajustes`)",
    ),
    (
        LAYOUT,
        "q.success(`Settings imported successfully`)",
        "q.success(`Ajustes importados`)",
    ),
    (
        LAYOUT,
        "`containerAriaLabel`,3,`Notifications`),ae=O(a,`closeButtonAriaLabel`,3,`Close toast`)",
        "`containerAriaLabel`,3,`Avisos`),ae=O(a,`closeButtonAriaLabel`,3,`Fechar o aviso`)",
    ),
    (MAIN, "`Reasoning`", "`Raciocínio`"),
    (MAIN, "`Reasoning...`", "`Raciocinando...`"),
    (MAIN, "`Reasoning effort`", "`Esforço de raciocínio`"),
    (MAIN, "`Skip reasoning`", "`Pular o raciocínio`"),
    (MAIN, ">Send</span>", ">Enviar</span>"),
    (MAIN, "`Stop`", "`Parar`"),
    (
        MAIN,
        ">Toggle content</span>",
        ">Mostrar ou esconder</span>",
    ),
    (
        MAIN,
        "`Add files, prompts, tools or MCP Servers`",
        "`Anexar arquivos, prompts, ferramentas ou servidores MCP`",
    ),
    (MAIN, "`Add files`", "`Anexar arquivos`"),
    (MAIN, "`System Message`", "`Mensagem de sistema`"),
    (MAIN, "`Tools`", "`Ferramentas`"),
    (MAIN, "`Copy`", "`Copiar`"),
    (MAIN, "`Copied to clipboard`", "`Copiado`"),
    (MAIN, "`Edit`", "`Editar`"),
    (MAIN, "tooltip:`Delete`", "tooltip:`Apagar`"),
    (MAIN, "label:`Delete`", "label:`Apagar`"),
    (MAIN, "Xe(`Delete`)", "Xe(`Apagar`)"),
    (MAIN, "\"aria-label\":`Delete`", "\"aria-label\":`Apagar`"),
    (MAIN, "confirmText:`Delete`", "confirmText:`Apagar`"),
    (MAIN, "`Fork conversation`", "`Ramificar a conversa`"),
    (MAIN, "`Regenerate`", "`Gerar de novo`"),
    (MAIN, "`Share`", "`Compartilhar`"),
    (MAIN, "`Rename`", "`Renomear`"),
    (MAIN, "`Cancel`", "`Cancelar`"),
    (MAIN, "`Save`", "`Salvar`"),
    (MAIN, "`Select model`", "`Escolher modelo`"),
    (MAIN, "`Processing...`", "`Processando...`"),
    (
        MAIN,
        "`Preparing response...`",
        "`Preparando a resposta...`",
    ),
    (MAIN, "`Processing (${", "`Processando (${"),
    (
        MAIN,
        "`Processing ${e}% (ETA: ${r}s)`",
        "`Processando ${e}% (faltam ${r} s)`",
    ),
    (MAIN, "`Processing ${e}%`", "`Processando ${e}%`"),
    (MAIN, "label:`Reading`", "label:`Lendo`"),
    // as ferramentas do servidor ficam desligadas: o @ não busca arquivos do computador
    (
        MAIN,
        "`File search is unavailable on this server (started without --tools)`",
        "`Este chat não busca arquivos do computador. Para trabalhar numa pasta, use o modo Agente.`",
    ),
    // os ajustes avançados (Preferências → Chat): as seções e o que fica à vista
    (MAIN, "title:`General`", "title:`Geral`"),
    (MAIN, "title:`Display`", "title:`Exibição`"),
    (MAIN, "title:`Voice`", "title:`Voz`"),
    (MAIN, "title:`Agentic`", "title:`Ciclo de ferramentas`"),
    (MAIN, "title:`Import/Export`", "title:`Importar e exportar`"),
    (
        MAIN,
        "title:`Sampling & Penalties`",
        "title:`Amostragem e penalidades`",
    ),
    (MAIN, "title:`Developer`", "title:`Avançado`"),
    (
        MAIN,
        "DESCRIPTION:`How the app looks, chats and talks to the server.`",
        "DESCRIPTION:`Aparência, conversa e conexão do chat.`",
    ),
    (
        SETTINGS_PAGE,
        ">Settings</h1>",
        ">Ajustes avançados do chat</h1>",
    ),
    (
        SETTINGS_PAGE,
        ">How the app looks, chats and talks to the server.</p>",
        ">Aparência, conversa e conexão do chat.</p>",
    ),
    (MAIN, "label:`Theme`", "label:`Tema`"),
    (MAIN, "Xe(`Save settings`)", "Xe(`Salvar os ajustes`)"),
    (
        MAIN,
        "tooltipText:`Processing`",
        "tooltipText:`Processando`",
    ),
];
const MAIN: &str = "_app/immutable/chunks/TtCsTxBZ.js";
const LAYOUT: &str = "_app/immutable/nodes/0.BnpMq4Tq.js";
const SEARCH_PAGE: &str = "_app/immutable/nodes/6.CDWqxdQc.js";
const SETTINGS_PAGE: &str = "_app/immutable/nodes/7.6lZRlp0Q.js";

/// Ajustes de integração presos ao b12973. O formulário do Llama Chat guarda uma cópia dos
/// ajustes: salvar o objeto inteiro desfazia a pesquisa na web alterada pelo app em outra cópia.
/// Só os campos editados no formulário são aplicados, preservando as alterações externas.
///
/// O "Compartilhar" sai (decisão do dono, 05/12): ele publica a conversa num dataset do Hugging
/// Face. Saem o botão das ações da resposta, o item do menu dela e o do menu da conversa, e o
/// diálogo não abre mais por nenhum caminho.
const MODULE_PATCHES: &[(&str, &str, &str)] = &[
    // O app é Windows; o Llama Chat b12973 desenha o modificador como ⌘ em todo sistema.
    (MAIN, "<span>⌘</span>", "<span>Ctrl</span>"),
    // Tira o selo de visão de "Anexar arquivos" nas duas versões do menu.
    (
        MAIN,
        ",[nm.HAS_VISION_MODALITY]:{icon:ah[eh.VISION],label:Ig[nm.HAS_VISION_MODALITY]}",
        "",
    ),
    // Usa o mesmo desenho de ejeção da bandeja.
    (
        MAIN,
        "name:`eject`,size:24,node:[[`path`,{d:`M4 13a1 1 0 0 1-.72-1.695l7.257-7.668a2 2 0 0 1 2.926 0l7.256 7.668A1 1 0 0 1 20 13z`}],[`rect`,{x:`3`,y:`17`,width:`18`,height:`4`,rx:`1`}]]",
        "name:`eject`,size:24,node:[[`path`,{d:`M12 12V3m-4 4 4-4 4 4`}],[`rect`,{x:`4`,y:`16`,width:`16`,height:`5`,rx:`2`}]]",
    ),
    (
        MAIN,
        "share:A,get showDeleteDialog",
        "share:void 0,get showDeleteDialog",
    ),
    (
        MAIN,
        "{...Ag,onclick:l(()=>oV.openConversationShare({conversationId:t.conversation.id}))},",
        "",
    ),
    (
        MAIN,
        "openConversationShare(e){this.conversationShare=e}",
        "openConversationShare(e){}",
    ),
    (
        MAIN,
        "c=M(p({...JC.config})),l=P(()=>(G(s).fields??[])",
        "iaShBaseline={...JC.config},c=M(p({...iaShBaseline})),l=P(()=>(G(s).fields??[])",
    ),
    (
        MAIN,
        "JC.updateMultipleConfig(e),t.onClose?.()",
        "JC.loadConfig(),JC.updateMultipleConfig(Object.fromEntries(Object.entries(e).filter(([key,value])=>JSON.stringify(value)!==JSON.stringify(iaShBaseline[key])))),v(),t.onClose?.()",
    ),
    (
        MAIN,
        "function v(){k(c,{...JC.config},!0)}",
        "function v(){iaShBaseline={...JC.config};k(c,{...JC.config},!0)}",
    ),
    // Os selos de estatística da resposta copiavam o próprio texto ("456 tokens") ao clicar, sem
    // nenhum sinal de cópia (10/12): o clique não faz nada, e a classe deixa o `llama.css` tirar o
    // cursor de mão. A dica do selo segue no hover.
    (MAIN, "function r(){Zw(String(t.value))}", "function r(){}"),
    (
        MAIN,
        "function p$(e,t){T(t,!0);let n=z(t,`class`,3,``)",
        "function p$(e,t){T(t,!0);let n=()=>`ia-sh-estatistica ${t.class??``}`",
    ),
    // Os números num formato só: o tempo saía com ponto ("7.0s") ao lado da velocidade com vírgula
    // ("65,05 t/s"), e a velocidade era "t/s" na resposta e "tokens/s" no prompt.
    (
        MAIN,
        "`${t.toFixed(1)}s`",
        "`${t.toLocaleString(void 0,{minimumFractionDigits:1,maximumFractionDigits:1})} s`",
    ),
    (
        MAIN,
        "return`${G(e)??``} t/s`",
        "return`${G(e)??``} tokens/s`",
    ),
];

/// Rótulos e descrições dos ajustes, com o contexto original completo, presos ao b12973.
fn settings_translations() -> &'static HashMap<String, String> {
    static TABLE: OnceLock<HashMap<String, String>> = OnceLock::new();
    TABLE.get_or_init(|| {
        serde_json::from_str(include_str!("../../llama-chat/ia-sh/traducoes.json"))
            .expect("tabela de tradução dos ajustes inválida")
    })
}

/// As traduções cujo texto o Llama Chat embutido não tem (vazio: a tabela é desta versão).
#[cfg(test)]
pub(super) fn missing_translations() -> Vec<(&'static str, &'static str)> {
    let mut missing: Vec<_> = TRANSLATIONS
        .iter()
        .chain(MODULE_PATCHES)
        .filter(|(file, from, _)| {
            find(assets::LLAMA_CHAT, file)
                .is_none_or(|bytes| !String::from_utf8_lossy(bytes).contains(from))
        })
        .map(|(file, from, _)| (*file, *from))
        .collect();
    let main = String::from_utf8_lossy(find(assets::LLAMA_CHAT, MAIN).unwrap());
    missing.extend(
        settings_translations()
            .keys()
            .filter(|from| !main.contains(from.as_str()))
            .map(|from| (MAIN, from.as_str())),
    );
    missing
}

/// Os módulos traduzidos, montados uma vez.
fn translated_files() -> &'static HashMap<&'static str, Bytes> {
    static FILES: OnceLock<HashMap<&'static str, Bytes>> = OnceLock::new();
    FILES.get_or_init(|| {
        let mut texts: HashMap<&'static str, String> = HashMap::new();
        for (file, from, to) in MODULE_PATCHES.iter().chain(TRANSLATIONS) {
            let Some(original) = find(assets::LLAMA_CHAT, file) else {
                continue;
            };
            let text = texts
                .entry(file)
                .or_insert_with(|| String::from_utf8_lossy(original).into_owned());
            *text = text.replace(from, to);
        }
        if let Some(main) = texts.get_mut(MAIN) {
            for (from, to) in settings_translations() {
                *main = main.replace(from, to);
            }
        }
        if let Some(settings) = texts.get_mut(SETTINGS_PAGE) {
            *settings =
                settings.replace("m.success(`Settings saved`)", "m.success(`Ajustes salvos`)");
        }
        texts
            .into_iter()
            .map(|(file, text)| (file, Bytes::from(text)))
            .collect()
    })
}

async fn asset(method: Method, uri: axum::http::Uri) -> Response {
    if !matches!(method, Method::GET | Method::HEAD) {
        return api_error(StatusCode::METHOD_NOT_ALLOWED, "Método não aceito.");
    }
    let path = uri.path().trim_start_matches('/');
    if path.is_empty() || path == "index.html" {
        return file_response("index.html", index_html());
    }
    if let Some(bytes) = translated_files().get(path) {
        return file_response(path, bytes.clone());
    }
    match find(assets::LLAMA_CHAT, path) {
        Some(bytes) => file_response(path, bytes),
        None => api_error(StatusCode::NOT_FOUND, "Arquivo não encontrado."),
    }
}

async fn extra_asset(axum::extract::Path(path): axum::extract::Path<String>) -> Response {
    match find(assets::IA_SH, &path) {
        Some(bytes) => file_response(&path, bytes),
        None => api_error(StatusCode::NOT_FOUND, "Arquivo não encontrado."),
    }
}

/* ---- O modelo ---- */

/// O modelo de chat escolhido no app, se há um.
fn chat_model(inner: &Inner) -> Option<String> {
    inner
        .env
        .settings()
        .chat_model
        .map(|m| m.trim().to_owned())
        .filter(|m| !m.is_empty())
}

/// O que o servidor diz do modelo, buscando a lista se ela ainda não veio.
async fn known_model(inner: &Inner, id: &str) -> Option<edge_client::ModelInfo> {
    if let Some(found) = inner.model_info(id) {
        return Some(found);
    }
    let models = inner.env.client().ok()?.list_models().await.ok()?;
    *lock(&inner.models) = models;
    inner.model_info(id)
}

/// Os padrões de amostragem do perfil do modelo de chat, no formato do `params` do `/props` do
/// llama-server: os do servidor para o modo chat (os do raciocínio desligado, se for o caso) por
/// baixo e, por cima, o que o dono escolheu para o modelo, que é o que vale no pedido
/// (`X-CIA-Sampling`). Só entra o que tem valor.
fn profile_params(
    profile: &ResolvedProfile,
    info: Option<&ModelProfileInfo>,
) -> Map<String, Value> {
    let base = info
        .and_then(|info| info.chat.as_ref())
        .map(|mode| {
            if profile.thinking == Thinking::Off && !mode.sampling_when_thinking_off.is_empty() {
                mode.sampling_when_thinking_off
            } else {
                mode.sampling
            }
        })
        .unwrap_or_default();
    let set = &profile.sampling_overrides;
    let mut params = Map::new();
    let mut put = |key: &str, value: Option<Value>| {
        if let Some(value) = value {
            params.insert(key.to_owned(), value);
        }
    };
    put(
        "temperature",
        set.temperature.or(base.temperature).map(Value::from),
    );
    put("top_p", set.top_p.or(base.top_p).map(Value::from));
    put("top_k", set.top_k.or(base.top_k).map(Value::from));
    put("min_p", set.min_p.or(base.min_p).map(Value::from));
    put(
        "repeat_penalty",
        set.repeat_penalty.or(base.repeat_penalty).map(Value::from),
    );
    put(
        "presence_penalty",
        set.presence_penalty
            .or(base.presence_penalty)
            .map(Value::from),
    );
    put("max_tokens", profile.max_tokens.map(Value::from));
    put("n_predict", profile.max_tokens.map(Value::from));
    params
}

/// O `/props` que o edge deu para `model` (modelo carregado), guardado por [`EDGE_PROPS_TTL`].
/// Sem a rota (edge antigo), modelo parado, erro ou demora: `None`, e o `/props` segue sem ele.
async fn edge_props(ui: &ChatUi, model: &str) -> Option<Value> {
    if model.is_empty() {
        return None;
    }
    if let Some(cached) = lock(&ui.edge_props).as_ref()
        && cached.model == model
        && cached.at.elapsed() < EDGE_PROPS_TTL
    {
        return cached.props.clone();
    }
    let props = match ui.inner.env.client() {
        Ok(client) => client.model_props(model).await.ok().flatten(),
        Err(_) => None,
    };
    *lock(&ui.edge_props) = Some(EdgeProps {
        model: model.to_owned(),
        at: Instant::now(),
        props: props.clone(),
    });
    props
}

/// O `/props` de um llama-server num modelo só: o modelo de chat do app. Com o `/props` real do
/// edge (modelo carregado) por baixo (modelo de chat, `chat_template_caps`, modalidades...), o que
/// é do app vale por cima: a janela do degrau, os padrões de amostragem do perfil, o que a
/// interface liga e desliga.
async fn props(State(ui): State<ChatUi>) -> Response {
    let inner = &ui.inner;
    let model = chat_model(inner).unwrap_or_default();
    let known = known_model(inner, &model).await;
    let profile = inner.resolve_profile(&model, Mode::Chat, None);
    let info = known.as_ref().map(profile_info);
    let window = if profile.window_tokens > 0 {
        profile.window_tokens
    } else {
        known.as_ref().and_then(|m| m.context_length).unwrap_or(0)
    };
    // o nome do menu de modelos do app (o curto), não o inteiro do servidor
    let name = inner.model_name(&model).unwrap_or_else(|| model.clone());
    let real = match edge_props(&ui, &model).await {
        Some(Value::Object(real)) => real,
        _ => Map::new(),
    };
    let vision = known.as_ref().is_some_and(|m| m.capabilities.vision)
        || real
            .get("modalities")
            .and_then(|m| m.get("vision"))
            .and_then(Value::as_bool)
            .unwrap_or(false);

    let mut settings = real
        .get("default_generation_settings")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    let mut params = settings
        .get("params")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();
    params.extend(profile_params(&profile, info.as_ref()));
    settings.insert("params".into(), Value::Object(params));
    if window > 0 || !settings.contains_key("n_ctx") {
        settings.insert("n_ctx".into(), json!(window));
    }

    let mut body = real;
    for (key, value) in [
        ("default_generation_settings", Value::Object(settings)),
        ("total_slots", json!(1)),
        ("model_alias", json!(model)),
        ("model_path", json!(name)),
        (
            "modalities",
            json!({ "vision": vision, "video": false, "audio": false }),
        ),
        ("endpoint_slots", json!(false)),
        ("endpoint_props", json!(false)),
        ("endpoint_metrics", json!(false)),
        ("ui", json!(true)),
        ("ui_settings", json!({})),
        ("build_info", json!(format!("{VERSION} (Local AI)"))),
        ("is_sleeping", json!(false)),
        ("cors_proxy_enabled", json!(false)),
        // as ferramentas que rodam no navegador e os MCP que ele alcança (a pesquisa na web)
        ("ui_agent", json!(true)),
        // o que só o app sabe: a página mostra o "Pular o raciocínio" se o edge o oferece
        (
            "ia_sh",
            json!({ "pularRaciocinio": known.as_ref().is_some_and(|m| m.capabilities.reasoning_control) }),
        ),
    ] {
        body.insert(key.to_owned(), value);
    }
    (
        [(header::CACHE_CONTROL, "no-store")],
        axum::Json(Value::Object(body)),
    )
        .into_response()
}

async fn models(State(ui): State<ChatUi>) -> Response {
    let model = chat_model(&ui.inner).unwrap_or_default();
    let window = known_model(&ui.inner, &model)
        .await
        .and_then(|m| m.context_length)
        .unwrap_or(0);
    let entry = json!({
        "id": model, "object": "model", "owned_by": "ia-sh", "aliases": [model],
        "meta": { "n_ctx": window },
    });
    axum::Json(json!({ "object": "list", "data": if model.is_empty() { json!([]) } else { json!([entry]) } }))
        .into_response()
}

/* ---- Chat ---- */

/// Ajusta o pedido do Llama Chat ao edge: o modelo é o do app; sem ferramentas qualificadas, o
/// pedido segue sem elas (o edge recusaria o pedido inteiro); e o esforço de raciocínio vai pelas
/// preferências do modelo (`X-CIA-Sampling`), nunca pelo corpo. Devolve se o pedido trazia
/// ferramentas e elas saíram: a página avisa que a pesquisa na web não valeu.
pub(super) fn shape_request(body: &mut Map<String, Value>, model: &str, tools: bool) -> bool {
    body.insert("model".into(), Value::String(model.to_owned()));
    body.remove("reasoning_effort");
    if tools {
        return false;
    }
    let offered = ["tools", "functions"].iter().any(|key| {
        body.get(*key)
            .and_then(Value::as_array)
            .is_some_and(|list| !list.is_empty())
    });
    for key in [
        "tools",
        "tool_choice",
        "parallel_tool_calls",
        "functions",
        "function_call",
    ] {
        body.remove(key);
    }
    if let Some(Value::Array(messages)) = body.get_mut("messages") {
        messages.retain(|m| m.get("role").and_then(Value::as_str) != Some("tool"));
        for message in messages.iter_mut() {
            if let Some(m) = message.as_object_mut() {
                m.remove("tool_calls");
                m.remove("function_call");
            }
        }
        // a fala do assistente que só chamava ferramenta fica vazia: sai
        messages.retain(|m| {
            m.get("role").and_then(Value::as_str) != Some("assistant")
                || m.get("content")
                    .is_some_and(|c| c.as_str().is_none_or(|s| !s.trim().is_empty()))
        });
    }
    offered
}

async fn chat(State(ui): State<ChatUi>, headers: HeaderMap, body: Bytes) -> Response {
    let inner = &ui.inner;
    let Ok(Value::Object(mut request)) = serde_json::from_slice::<Value>(&body) else {
        return api_error(StatusCode::BAD_REQUEST, "Pedido ilegível.");
    };
    let Some(model) = chat_model(inner) else {
        return api_error(
            StatusCode::CONFLICT,
            "Escolha um modelo de chat no menu de modelos do app.",
        );
    };
    if !inner.roles.role_of(&model).allows_chat() {
        return api_error(
            StatusCode::CONFLICT,
            &format!("O modelo \"{model}\" é só para o modo agente; escolha outro para o chat."),
        );
    }
    if let Err(message) = inner.ensure_online().await {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, &message);
    }
    let tools = known_model(inner, &model)
        .await
        .is_some_and(|m| m.capabilities.function_calling);
    let tools_dropped = shape_request(&mut request, &model, tools);
    // O "Sobre você" vai na frente da mensagem de sistema do Llama Chat (se o dono deixou ligado).
    if let Some(preamble) = inner.chat_preamble().await {
        super::personalization::apply_preamble(&mut request, &preamble);
    }
    // O "Tentar com <degrau>": um degrau só deste pedido, sem mudar o que o dono guardou.
    let tier_once = headers
        .get(TIER_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|t| matches!(ContextChoice::parse(t), Some(ContextChoice::Tier(_))));
    let profile = inner.resolve_profile(&model, Mode::Chat, tier_once);
    let Ok(client) = inner.env.client() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "A chave do servidor local não pôde ser lida.",
        );
    };
    let Ok(payload) = serde_json::to_vec(&Value::Object(request)) else {
        return api_error(StatusCode::BAD_REQUEST, "Pedido ilegível.");
    };

    // A linha de estado: o pedido fica em /ia-sh/estado até a resposta acabar ou a página desistir.
    let entry = LiveEntry::new(&ui.live);
    // A vaga única da GPU, como no chat do app. Fechar a página na espera desiste da vez.
    let ticket = inner.arbiter.enqueue(Mode::Chat, "Llama Chat");
    entry.update(|w| w.queued = Some(ticket.position));
    let lease = match inner.arbiter.acquire(ticket).await {
        Ok(lease) => lease,
        Err(e) => return api_error(StatusCode::SERVICE_UNAVAILABLE, &e.to_string()),
    };
    entry.update(|w| {
        w.queued = None;
        w.serving = true;
    });
    // Com a vaga, o mesmo retrato do servidor da linha do chat do app: carregando o modelo, na
    // fila de outro programa, lendo o contexto. Cada pedaço da resposta conta como sinal de vida.
    let seen = status::mark();
    let watch = status::Watch::start(Arc::clone(&ui.inner), entry.sink(), Arc::clone(&seen));
    let forwarded = client
        .forward_chat(
            payload,
            Some(profile.context_header()),
            Some(profile.sampling_header.as_str()),
        )
        .await;
    let forwarded = match forwarded {
        Ok(f) => f,
        Err(e) => {
            return api_error(
                StatusCode::BAD_GATEWAY,
                &format!("O servidor local não respondeu: {e}"),
            );
        }
    };
    if forwarded.status >= 400 {
        // a recusa do edge com o texto do app ("Não cabe agora."), não o JSON dele
        let status = StatusCode::from_u16(forwarded.status).unwrap_or(StatusCode::BAD_GATEWAY);
        let error = edge_error(forwarded).await;
        drop(lease);
        drop(watch);
        drop(entry);
        return match error {
            edge_client::EdgeError::Capacity { message } => {
                // o degrau que cabe agora, para a página oferecer o "Tentar com <degrau>"
                let fits = inner.refusal(&model, profile.tier.as_deref()).await.fits;
                let advice = if fits.is_some() {
                    ""
                } else {
                    " Escolha um contexto menor no menu de modelos do app ou feche um programa e tente de novo."
                };
                let mut response = api_error(status, &format!("Não cabe agora. {message}{advice}"));
                if let Some(fits) = fits.and_then(|f| HeaderValue::from_str(&f).ok()) {
                    response
                        .headers_mut()
                        .insert(HeaderName::from_static(FITS_HEADER), fits);
                }
                response
            }
            other => api_error(status, &other.to_string()),
        };
    }
    // O servidor subiu o degrau para atender este pedido: a linha de estado diz até o texto chegar.
    let mut growing = forwarded.context.as_ref().is_some_and(|c| c.grew());
    if growing {
        let tier = forwarded.context.as_ref().and_then(|c| c.tier.clone());
        entry.update(|w| w.growing = tier);
    }
    // A vaga e a linha de estado ficam com a resposta até o fim dela (ou até a página desistir).
    let mut lease = Some(lease);
    let mut watching = Some((watch, entry));
    let stream = forwarded.body.map(move |chunk| {
        match &chunk {
            Ok(bytes) if !bytes.is_empty() => {
                *lock(&seen) = Instant::now();
                if growing && shows_text(bytes) {
                    growing = false;
                    if let Some((_, entry)) = &watching {
                        entry.update(|w| w.growing = None);
                    }
                }
            }
            Ok(_) => {}
            Err(_) => {
                lease.take();
                watching.take();
            }
        }
        chunk.map_err(|e| std::io::Error::other(e.to_string()))
    });
    let mut response = Response::new(Body::from_stream(stream));
    *response.status_mut() =
        StatusCode::from_u16(forwarded.status).unwrap_or(StatusCode::BAD_GATEWAY);
    let kind = forwarded
        .content_type
        .and_then(|c| HeaderValue::from_str(&c).ok())
        .unwrap_or(HeaderValue::from_static("application/json"));
    response.headers_mut().insert(header::CONTENT_TYPE, kind);
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if tools_dropped {
        response.headers_mut().insert(
            HeaderName::from_static(TOOLS_DROPPED_HEADER),
            HeaderValue::from_static("1"),
        );
    }
    response
}

/* ---- A linha de estado ---- */

/// Os pedidos de chat em andamento, na ordem de chegada: o primeiro é o que a vaga atende.
#[derive(Default)]
struct Live {
    next: u64,
    requests: BTreeMap<u64, Waiting>,
}

/// O que um pedido espera agora.
#[derive(Default)]
struct Waiting {
    /// Posição na fila do app (a vaga única), enquanto espera por ela.
    queued: Option<usize>,
    /// A linha do servidor (`ChatEvent::Status`), quando há o que dizer.
    line: Option<ChatEvent>,
    /// O pedido tem a vaga: a resposta dele está a caminho ou em andamento.
    serving: bool,
    /// O degrau de contexto que o servidor subiu para atender o pedido, até o texto chegar.
    growing: Option<String>,
}

/// Um pedido em [`Live`]. Sai de lá quando é solto: no fim da resposta, num erro ou quando a
/// página desiste.
struct LiveEntry {
    live: Arc<Mutex<Live>>,
    id: u64,
}

impl LiveEntry {
    fn new(live: &Arc<Mutex<Live>>) -> Self {
        let mut state = lock(live);
        state.next += 1;
        let id = state.next;
        state.requests.insert(id, Waiting::default());
        Self {
            live: Arc::clone(live),
            id,
        }
    }

    fn update(&self, change: impl FnOnce(&mut Waiting)) {
        if let Some(waiting) = lock(&self.live).requests.get_mut(&self.id) {
            change(waiting);
        }
    }

    /// O destino de [`status::Watch`]: guarda a última linha; a fase `none` a apaga.
    fn sink(&self) -> EventSink {
        let live = Arc::clone(&self.live);
        let id = self.id;
        Arc::new(move |event| {
            let shown = match &event {
                ChatEvent::Status { phase, .. } => phase != "none",
                _ => return Ok(()),
            };
            if let Some(waiting) = lock(&live).requests.get_mut(&id) {
                waiting.line = shown.then_some(event);
            }
            Ok(())
        })
    }
}

impl Drop for LiveEntry {
    fn drop(&mut self) {
        lock(&self.live).requests.remove(&self.id);
    }
}

/// O que o pedido atendido espera: a página pergunta a cada segundo enquanto um pedido dela está
/// em andamento e conta à janela do app, que mostra no cabeçalho. `linha` tem o formato do
/// `ChatEvent::Status` do chat do app; `contexto` é o degrau de contexto que o servidor está
/// subindo para este pedido (a pílula "Ampliando o contexto para…"); `pularRaciocinio` diz se o
/// modelo de chat aceita o "Pular o raciocínio".
async fn estado(State(ui): State<ChatUi>) -> Response {
    let (active, queued, line, mut growing) = {
        let state = lock(&ui.live);
        let first = state.requests.values().next();
        (
            first.is_some(),
            first.and_then(|w| w.queued),
            first.and_then(|w| serde_json::to_value(w.line.as_ref()?).ok()),
            first.and_then(|w| w.growing.clone()),
        )
    };
    let model = chat_model(&ui.inner);
    // Antes de o servidor responder, é a recarga do modelo que ele mostra no status.
    if active
        && growing.is_none()
        && let Some(reloading) = ui.inner.reloading().await
        && matches!(reloading.reason.as_str(), "grow" | "retry-grow")
        && model.as_deref() == Some(reloading.model.as_str())
    {
        growing = reloading.tier;
    }
    let skip = model
        .and_then(|m| ui.inner.model_info(&m))
        .is_some_and(|m| m.capabilities.reasoning_control);
    let body = json!({
        "ativo": active,
        "fila": queued,
        "linha": line,
        "contexto": growing,
        "pularRaciocinio": skip,
    });
    ([(header::CACHE_CONTROL, "no-store")], axum::Json(body)).into_response()
}

/// A resposta do chat já traz texto da resposta (não só o papel ou o raciocínio)?
fn shows_text(chunk: &[u8]) -> bool {
    const KEY: &[u8] = b"\"content\":\"";
    chunk
        .windows(KEY.len() + 1)
        .any(|w| w.starts_with(KEY) && w[KEY.len()] != b'"')
}

/// "Pular o raciocínio": o modelo para de pensar e responde. Só vale para a resposta do Llama
/// Chat que está em andamento (ela já tem a vaga: este pedido não pede outra), e o edge decide
/// se o modelo dele sabe. Um edge antigo (sem a rota) dá 404, e a página não mostra o botão.
async fn control(State(ui): State<ChatUi>, body: Bytes) -> Response {
    let inner = &ui.inner;
    let Ok(Value::Object(request)) = serde_json::from_slice::<Value>(&body) else {
        return api_error(StatusCode::BAD_REQUEST, "Pedido ilegível.");
    };
    if request.get("action").and_then(Value::as_str) != Some("reasoning_end") {
        return api_error(StatusCode::BAD_REQUEST, "Ação não aceita.");
    }
    let Some(id) = request
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.len() <= 200)
    else {
        return api_error(StatusCode::BAD_REQUEST, "Falta o id da resposta.");
    };
    if !lock(&ui.live).requests.values().any(|w| w.serving) {
        return api_error(
            StatusCode::CONFLICT,
            "Nenhuma resposta do Llama Chat está em andamento.",
        );
    }
    let Some(model) = chat_model(inner) else {
        return api_error(
            StatusCode::CONFLICT,
            "Escolha um modelo de chat no menu de modelos do app.",
        );
    };
    let offered = known_model(inner, &model)
        .await
        .is_some_and(|m| m.capabilities.reasoning_control);
    if !offered {
        return api_error(
            StatusCode::NOT_FOUND,
            "O servidor local não pula o raciocínio deste modelo.",
        );
    }
    let Ok(client) = inner.env.client() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "A chave do servidor local não pôde ser lida.",
        );
    };
    match client.end_reasoning(id, &model).await {
        Ok(edge_client::ControlOutcome::Done) => {
            axum::Json(json!({ "success": true })).into_response()
        }
        Ok(edge_client::ControlOutcome::NotRunning(message)) => {
            api_error(StatusCode::CONFLICT, &message)
        }
        Ok(edge_client::ControlOutcome::Unsupported) => api_error(
            StatusCode::NOT_FOUND,
            "O servidor local não pula o raciocínio.",
        ),
        Err(e) => api_error(
            StatusCode::BAD_GATEWAY,
            &format!("O servidor local não respondeu: {e}"),
        ),
    }
}

/// O erro de uma resposta do edge que não deu certo, lido do corpo dela (os textos são os do app,
/// os mesmos do chat dele).
async fn edge_error(forwarded: edge_client::Forwarded) -> edge_client::EdgeError {
    const MAX: usize = 64 * 1024;
    let (status, retry) = (forwarded.status, forwarded.retry_after_s);
    let mut body = Vec::new();
    let mut chunks = forwarded.body;
    while let Some(Ok(chunk)) = chunks.next().await {
        body.extend_from_slice(&chunk);
        if body.len() >= MAX {
            break;
        }
    }
    edge_client::error_from_response(status, retry, &String::from_utf8_lossy(&body))
}

/* ---- Cópia das conversas ---- */

#[derive(Deserialize)]
struct SyncBody {
    #[serde(default)]
    conversas: Vec<SyncConversation>,
    #[serde(default)]
    apagadas: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncConversation {
    id: String,
    #[serde(default)]
    titulo: String,
    #[serde(default)]
    modelo: Option<String>,
    criada_em: i64,
    atualizada_em: i64,
    falas: Vec<SyncMessage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SyncMessage {
    role: String,
    content: String,
    #[serde(default)]
    created_at: i64,
}

/// O id do Llama Chat (um UUID) vira `llama-<id>`; outro formato é recusado.
fn mirrored_id(raw: &str) -> Option<String> {
    let ok = !raw.is_empty()
        && raw.len() <= 100
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    ok.then(|| format!("{ID_PREFIX}{raw}"))
}

fn mirrored(c: SyncConversation) -> Option<MirroredConversation> {
    let id = mirrored_id(&c.id)?;
    let messages: Vec<_> = c
        .falas
        .into_iter()
        .filter_map(|m| {
            let role = match m.role.as_str() {
                "user" => MessageRole::User,
                "assistant" => MessageRole::Assistant,
                _ => return None,
            };
            Some(MirroredMessage {
                role,
                content: m.content,
                created_at: m.created_at,
            })
        })
        .collect();
    if messages.is_empty() {
        return None;
    }
    let first_user = messages
        .iter()
        .find(|m| m.role == MessageRole::User)
        .map(|m| m.content.as_str())
        .unwrap_or("");
    let title = if c.titulo.trim().is_empty() {
        title_from_text(first_user)
    } else {
        title_from_text(&c.titulo)
    };
    Some(MirroredConversation {
        id,
        title,
        model: c.modelo.filter(|m| !m.trim().is_empty()),
        created_at: c.criada_em,
        updated_at: c.atualizada_em.max(c.criada_em),
        messages,
    })
}

async fn sync(State(ui): State<ChatUi>, body: Bytes) -> Response {
    let Ok(sent) = serde_json::from_slice::<SyncBody>(&body) else {
        return api_error(StatusCode::BAD_REQUEST, "Cópia ilegível.");
    };
    if sent.conversas.len() > SYNC_MAX || sent.apagadas.len() > SYNC_MAX {
        return api_error(
            StatusCode::PAYLOAD_TOO_LARGE,
            "Conversas demais de uma vez.",
        );
    }
    let Some(store) = ui.inner.conversations.clone() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "As conversas não estão disponíveis.",
        );
    };
    // uma conversa apagada pelo app nesta execução não volta pela cópia
    let deleted_here = lock(&ui.inner.deleted).clone();
    let copies: Vec<_> = sent
        .conversas
        .into_iter()
        .filter_map(mirrored)
        .filter(|c| !deleted_here.contains(&c.id))
        .collect();
    let gone: Vec<_> = sent
        .apagadas
        .iter()
        .filter_map(|id| mirrored_id(id))
        .collect();
    let done = tokio::task::spawn_blocking(move || -> Result<usize, String> {
        for copy in &copies {
            store.mirror(copy).map_err(|e| format!("{e:#}"))?;
        }
        for id in &gone {
            store.delete(id).map_err(|e| format!("{e:#}"))?;
        }
        Ok(copies.len())
    })
    .await;
    match done {
        Ok(Ok(saved)) => axum::Json(json!({ "gravadas": saved })).into_response(),
        Ok(Err(e)) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            &format!("A cópia não foi gravada: {e}"),
        ),
        Err(_) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "A cópia foi interrompida.",
        ),
    }
}
