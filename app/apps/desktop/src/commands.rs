//! Comandos Tauri chamados pela UI (`ui/api.js`). Cada um só delega ao
//! [`Backend`] guardado no estado do app.

use std::sync::Arc;

use tauri::ipc::Channel;
use tauri::{AppHandle, State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FilePath};

use crate::backend::{
    AuditItem, Backend, ChatEvent, ChatRequest, ConversationDetail, ConversationSummary, EventSink,
    MemoryDraft, MemoryGrantAnswer, MemoryNote, ModeState, ModelInfo, PermissionAnswer, Prefs,
    PrefsSaved, PrefsView, ProfileFact, ProjectDraft, ProjectNote, RunMode, Settings,
};

/// Backend compartilhado, registrado com `Builder::manage`.
pub type SharedBackend = Arc<dyn Backend>;

/// Lê as configurações.
#[tauri::command]
pub async fn settings_get(backend: State<'_, SharedBackend>) -> Result<Settings, String> {
    backend.settings_get().await
}

/// Grava as configurações.
#[tauri::command]
pub async fn settings_save(
    backend: State<'_, SharedBackend>,
    settings: Settings,
) -> Result<Settings, String> {
    backend.settings_save(settings).await
}

/// Lista os modelos disponíveis.
#[tauri::command]
pub async fn models_list(backend: State<'_, SharedBackend>) -> Result<Vec<ModelInfo>, String> {
    backend.models_list().await
}

/// Envia uma mensagem; os eventos da rodada chegam por `on_event`.
#[tauri::command]
pub async fn chat_send(
    app: AppHandle,
    backend: State<'_, SharedBackend>,
    req: ChatRequest,
    on_event: Channel<ChatEvent>,
) -> Result<(), String> {
    let sink: EventSink = Arc::new(move |event| {
        // Pedido que espera o dono: com a janela na bandeja, ele precisa ser avisado.
        if matches!(
            event,
            ChatEvent::PermissionRequest(_) | ChatEvent::MemoryGrantRequest(_)
        ) {
            crate::tray::request_attention(&app);
        }
        on_event.send(event).map_err(|e| e.to_string())
    });
    backend.chat_send(req, sink).await
}

/// Interrompe uma rodada em andamento.
#[tauri::command]
pub async fn chat_cancel(backend: State<'_, SharedBackend>, run_id: String) -> Result<(), String> {
    backend.chat_cancel(run_id).await
}

/// Estado do árbitro de modos.
#[tauri::command]
pub async fn mode_state(backend: State<'_, SharedBackend>) -> Result<ModeState, String> {
    backend.mode_state().await
}

/// Resposta do usuário a um pedido de permissão do agente.
#[tauri::command]
pub async fn permission_answer(
    backend: State<'_, SharedBackend>,
    answer: PermissionAnswer,
) -> Result<(), String> {
    backend.permission_answer(answer).await
}

/// Resposta do usuário a um pedido de acesso à memória.
#[tauri::command]
pub async fn memory_grant_answer(
    backend: State<'_, SharedBackend>,
    answer: MemoryGrantAnswer,
) -> Result<(), String> {
    backend.memory_grant_answer(answer).await
}

/// Lista as memórias, da mais recente para a mais antiga.
#[tauri::command]
pub async fn memory_list(backend: State<'_, SharedBackend>) -> Result<Vec<MemoryNote>, String> {
    backend.memory_list().await
}

/// Cria (sem `id`) ou edita (com `id`) uma memória.
#[tauri::command]
pub async fn memory_save(
    backend: State<'_, SharedBackend>,
    draft: MemoryDraft,
) -> Result<MemoryNote, String> {
    backend.memory_save(draft).await
}

/// Apaga uma memória.
#[tauri::command]
pub async fn memory_delete(backend: State<'_, SharedBackend>, id: i64) -> Result<(), String> {
    backend.memory_delete(id).await
}

/// Lista os projetos da memória pessoal.
#[tauri::command]
pub async fn project_list(backend: State<'_, SharedBackend>) -> Result<Vec<ProjectNote>, String> {
    backend.project_list().await
}

/// Cria (sem `id`) ou edita (com `id`) um projeto.
#[tauri::command]
pub async fn project_save(
    backend: State<'_, SharedBackend>,
    draft: ProjectDraft,
) -> Result<ProjectNote, String> {
    backend.project_save(draft).await
}

/// Apaga um projeto (as memórias dele ficam sem projeto).
#[tauri::command]
pub async fn project_delete(backend: State<'_, SharedBackend>, id: i64) -> Result<(), String> {
    backend.project_delete(id).await
}

/// Lê o perfil.
#[tauri::command]
pub async fn profile_get(backend: State<'_, SharedBackend>) -> Result<Vec<ProfileFact>, String> {
    backend.profile_get().await
}

/// Cria ou substitui um fato do perfil.
#[tauri::command]
pub async fn profile_set(
    backend: State<'_, SharedBackend>,
    fact: ProfileFact,
) -> Result<ProfileFact, String> {
    backend.profile_set(fact).await
}

/// Apaga um fato do perfil.
#[tauri::command]
pub async fn profile_delete(backend: State<'_, SharedBackend>, key: String) -> Result<(), String> {
    backend.profile_delete(key).await
}

/// Lê as leituras mais recentes da auditoria. Não existe comando que a edite ou apague.
#[tauri::command]
pub async fn audit_recent(
    backend: State<'_, SharedBackend>,
    limit: Option<usize>,
) -> Result<Vec<AuditItem>, String> {
    backend.audit_recent(limit).await
}

/// Lista as conversas guardadas, da mais recente para a mais antiga (só as de um projeto, com
/// `projectId`).
#[tauri::command]
pub async fn conversation_list(
    backend: State<'_, SharedBackend>,
    limit: Option<usize>,
    project_id: Option<i64>,
) -> Result<Vec<ConversationSummary>, String> {
    backend.conversation_list(limit, project_id).await
}

/// Põe uma conversa num projeto, ou a tira (`projectId` nulo), e devolve como ficou.
#[tauri::command]
pub async fn conversation_move(
    backend: State<'_, SharedBackend>,
    id: String,
    project_id: Option<i64>,
) -> Result<ConversationSummary, String> {
    backend.conversation_move(id, project_id).await
}

/// A pasta de trabalho do projeto (nula: o agente usa a das configurações).
#[tauri::command]
pub async fn project_workdir_get(
    backend: State<'_, SharedBackend>,
    project_id: i64,
) -> Result<Option<String>, String> {
    backend.project_workdir_get(project_id).await
}

/// Grava a pasta de trabalho do projeto (nula volta à das configurações) e devolve como ficou.
#[tauri::command]
pub async fn project_workdir_set(
    backend: State<'_, SharedBackend>,
    project_id: i64,
    workdir: Option<String>,
) -> Result<Option<String>, String> {
    backend.project_workdir_set(project_id, workdir).await
}

/// Lê uma conversa com as mensagens.
#[tauri::command]
pub async fn conversation_get(
    backend: State<'_, SharedBackend>,
    id: String,
) -> Result<ConversationDetail, String> {
    backend.conversation_get(id).await
}

/// Troca o título de uma conversa e devolve como ficou.
#[tauri::command]
pub async fn conversation_rename(
    backend: State<'_, SharedBackend>,
    id: String,
    title: String,
) -> Result<String, String> {
    backend.conversation_rename(id, title).await
}

/// Apaga uma conversa e fecha a sessão de agente dela.
#[tauri::command]
pub async fn conversation_delete(
    backend: State<'_, SharedBackend>,
    id: String,
) -> Result<(), String> {
    backend.conversation_delete(id).await
}

/// As escolhas guardadas de um modelo, nos dois modos.
#[tauri::command]
pub async fn model_prefs_get(
    backend: State<'_, SharedBackend>,
    model: String,
) -> Result<PrefsView, String> {
    backend.model_prefs_get(model).await
}

/// Valida e guarda as escolhas de um modelo num modo; devolve como ficaram e os avisos.
#[tauri::command]
pub async fn model_prefs_save(
    backend: State<'_, SharedBackend>,
    model: String,
    mode: RunMode,
    prefs: Prefs,
) -> Result<PrefsSaved, String> {
    backend.model_prefs_save(model, mode, prefs).await
}

/// Apaga as escolhas de um modelo num modo.
#[tauri::command]
pub async fn model_prefs_reset(
    backend: State<'_, SharedBackend>,
    model: String,
    mode: RunMode,
) -> Result<PrefsSaved, String> {
    backend.model_prefs_reset(model, mode).await
}

/// Estado do servidor e da máquina para o painel da direita.
#[tauri::command]
pub async fn server_snapshot(
    backend: State<'_, SharedBackend>,
) -> Result<crate::server_view::ServerView, String> {
    backend.server_snapshot().await
}

/// Pinta a barra de título do Windows nas cores do tema da interface (`dark`).
#[tauri::command]
pub fn window_theme(window: tauri::WebviewWindow, dark: bool) -> Result<(), String> {
    crate::title_bar::paint(&window, dark)
}

/// A página completa do servidor.
#[tauri::command]
pub async fn server_detail(
    backend: State<'_, SharedBackend>,
) -> Result<crate::server_view::ServerDetail, String> {
    backend.server_detail().await
}

/// Uma ação no servidor local (carregar, trocar, descarregar, iniciar, encerrar, Claude Desktop).
/// Volta quando a ação termina.
#[tauri::command]
pub async fn server_action(
    backend: State<'_, SharedBackend>,
    action: crate::server_control::ServerAction,
) -> Result<(), String> {
    backend.server_action(action).await
}

/// Tira o modelo da memória (o botão de ejetar do painel do servidor, pedido do dono de 10/12).
/// É a única ação no servidor que a janela principal pede; as outras são só da bandeja.
#[tauri::command]
pub async fn server_unload(backend: State<'_, SharedBackend>, model: String) -> Result<(), String> {
    backend
        .server_action(crate::server_control::ServerAction::Unload { model })
        .await
}

/// O Claude Desktop como a bandeja do servidor o vê.
#[tauri::command]
pub async fn server_claude(
    backend: State<'_, SharedBackend>,
) -> Result<crate::server_control::ClaudeView, String> {
    backend.server_claude().await
}

/// Da bandeja: mostra a janela principal e, com `route` (por exemplo `servidor`), abre essa tela.
#[tauri::command]
pub fn tray_open(app: tauri::AppHandle, route: Option<String>) -> Result<(), String> {
    let route = route.filter(|r| crate::tray::valid_route(r));
    crate::tray::open_main(&app, route.as_deref());
    Ok(())
}

/// Da bandeja: fecha a janela flutuante (Esc).
#[tauri::command]
pub fn tray_hide(app: tauri::AppHandle) -> Result<(), String> {
    use tauri::Manager;
    if let Some(window) = app.get_webview_window(crate::tray::LABEL) {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Avisos de inicialização, entregues uma vez.
#[tauri::command]
pub async fn notices_take(backend: State<'_, SharedBackend>) -> Result<Vec<String>, String> {
    backend.notices_take().await
}

/// Onde está o Llama Chat (a interface do chat), ou por que ele não abriu.
#[tauri::command]
pub async fn chat_ui(
    backend: State<'_, SharedBackend>,
) -> Result<crate::backend::ChatUiInfo, String> {
    backend.chat_ui().await
}

/// Abre o diálogo nativo de pasta e devolve o caminho escolhido, ou `None` se o usuário cancelou.
///
/// É o único jeito de a interface abrir um diálogo: o plugin `dialog` fica registrado só aqui,
/// sem nenhuma permissão `dialog:*` no capability. A pasta não é gravada neste comando; a
/// interface a coloca no campo e salva pelo caminho normal de `settings_save`.
#[tauri::command]
pub async fn workdir_pick(
    app: AppHandle,
    window: WebviewWindow,
    title: Option<String>,
) -> Result<Option<String>, String> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // o título vem da interface ("Pasta do projeto"); sem ele, o da pasta padrão
    let title = title
        .map(|t| t.trim().chars().take(80).collect::<String>())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| "Pasta de trabalho do agente".into());
    app.dialog()
        .file()
        .set_title(title)
        .set_parent(&window)
        .pick_folder(move |picked| {
            let _ = tx.send(picked);
        });
    let picked = rx
        .await
        .map_err(|_| "O seletor de pasta foi fechado sem resposta.".to_owned())?;
    folder_to_string(picked)
}

/// O diagnóstico: o que o app precisa no computador, o que falta e o conserto.
#[tauri::command]
pub async fn diagnostics_run(
    backend: State<'_, SharedBackend>,
) -> Result<Vec<crate::backend::DiagnosticItem>, String> {
    backend.diagnostics().await
}

/// Instala os motores do agente nas versões presas (o diagnóstico chama).
#[tauri::command]
pub async fn engines_install(backend: State<'_, SharedBackend>) -> Result<(), String> {
    backend.engines_install().await
}

/// Como está a abertura com o Windows.
#[tauri::command]
pub async fn startup_get(
    backend: State<'_, SharedBackend>,
) -> Result<crate::system::StartupState, String> {
    backend.startup_get().await
}

/// Liga ou desliga a abertura do app com o Windows.
#[tauri::command]
pub async fn startup_set(
    backend: State<'_, SharedBackend>,
    on: bool,
) -> Result<crate::system::StartupState, String> {
    backend.startup_set(on).await
}

/// Converte a escolha do diálogo no texto que a interface mostra no campo.
fn folder_to_string(picked: Option<FilePath>) -> Result<Option<String>, String> {
    let Some(picked) = picked else {
        return Ok(None);
    };
    let path = picked
        .into_path()
        .map_err(|_| "Não foi possível usar a pasta escolhida.".to_owned())?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn every_conversation_command_is_registered_and_allowed() {
        let capability = include_str!("../capabilities/main.json");
        let manifest = include_str!("../build.rs");
        for name in [
            "conversation_list",
            "project_workdir_get",
            "project_workdir_set",
            "conversation_get",
            "conversation_rename",
            "conversation_delete",
            "model_prefs_get",
            "model_prefs_save",
            "model_prefs_reset",
            "diagnostics_run",
            "engines_install",
            "startup_get",
            "startup_set",
        ] {
            let allow = format!("\"allow-{}\"", name.replace('_', "-"));
            assert!(capability.contains(&allow), "{allow} falta no capability");
            assert!(
                manifest.contains(&format!("\"{name}\"")),
                "{name} falta no build.rs"
            );
        }
    }

    #[test]
    fn cancelled_dialog_gives_no_folder() {
        assert_eq!(folder_to_string(None), Ok(None));
    }

    #[test]
    fn chosen_folder_becomes_text() {
        let dir = PathBuf::from(r"C:\Projetos\teste");
        assert_eq!(
            folder_to_string(Some(FilePath::Path(dir.clone()))),
            Ok(Some(dir.to_string_lossy().into_owned()))
        );
    }

    #[test]
    fn choice_that_is_not_a_path_is_refused() {
        let url = "https://exemplo.com/pasta".parse().unwrap();
        let err = folder_to_string(Some(FilePath::Url(url))).unwrap_err();
        assert!(err.contains("pasta escolhida"), "{err}");
    }
}
