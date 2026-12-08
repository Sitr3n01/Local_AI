//! A24.3: o Codex isolado recebe um catálogo com o modelo da sessão. Sem ele, toda resposta
//! começa com "Model metadata for `<id>` not found".
//! Contra o LLM falso, com o adaptador real; sem o `.tools`, o teste é pulado com aviso.

mod common;

use std::path::PathBuf;
use std::sync::Arc;

use common::{AllowAll, RejectAll, Rig, prompt, rig};
use engines::EngineKind;
use mock_llm::{Scenario, Wire};

const WARNING: &str = "Model metadata";

/// A casa isolada do Codex deste rig.
fn codex_home(rig: &Rig) -> PathBuf {
    PathBuf::from(&rig.command.env["CODEX_HOME"])
}

/// O que o agente respondeu: o texto do turno e os trechos de mensagem do evento.
async fn answer(rig: &Rig, text: &str) -> String {
    let session = rig.start(Arc::new(RejectAll), Vec::new()).await;
    let reply = prompt(&session, EngineKind::Codex, text).await;
    session.close().await.unwrap();
    format!("{reply}{}", rig.agent_text())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_config_aponta_para_o_catalogo_do_modelo() {
    let Some(rig) = rig(EngineKind::Codex, Scenario::Text).await else {
        return;
    };
    let home = codex_home(&rig);
    let config = std::fs::read_to_string(home.join("config.toml")).unwrap();
    // a linha é `model_catalog_json = "<caminho com \ escapadas>"`
    let line = config
        .lines()
        .find_map(|l| l.strip_prefix("model_catalog_json = \""))
        .expect("a config aponta para o catálogo");
    let catalog = PathBuf::from(line.trim_end_matches('"').replace("\\\\", "\\"));
    assert!(
        catalog.starts_with(&home),
        "o catálogo fica na casa isolada: {catalog:?}"
    );
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&catalog).unwrap()).unwrap();
    let model = &json["models"][0];
    assert_eq!(model["slug"], mock_llm::MODEL_ID);
    assert_eq!(model["context_window"], 65_536);
    // o modelo da config é o do catálogo
    assert!(config.contains(&format!(
        "model = \"{}\"
",
        mock_llm::MODEL_ID
    )));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resposta_nao_traz_o_aviso_de_metadados() {
    let Some(rig) = rig(EngineKind::Codex, Scenario::Text).await else {
        return;
    };
    let text = answer(&rig, "Responda apenas com a palavra de teste.").await;
    assert!(
        text.contains(mock_llm::TEXT_REPLY),
        "sem a resposta do modelo: {text:?}"
    );
    assert!(!text.contains(WARNING), "o aviso apareceu: {text:?}");
}

/// Controle: sem a linha `model_catalog_json`, o aviso volta. Prova que o teste acima enxerga o
/// problema (e não passa só porque o adaptador deixou de mostrar o aviso).
#[tokio::test(flavor = "multi_thread")]
async fn sem_o_catalogo_o_aviso_aparece() {
    let Some(rig) = rig(EngineKind::Codex, Scenario::Text).await else {
        return;
    };
    let path = codex_home(&rig).join("config.toml");
    let config = std::fs::read_to_string(&path).unwrap();
    let without: String = config
        .lines()
        .filter(|l| !l.starts_with("model_catalog_json"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert_ne!(config, without, "a linha do catálogo deveria existir");
    std::fs::write(&path, without).unwrap();
    let text = answer(&rig, "Responda apenas com a palavra de teste.").await;
    assert!(text.contains(WARNING), "o aviso não apareceu: {text:?}");
}

/// O Codex 0.172 só sabe o `apply_patch` em formato livre (`custom`), que o edge recusa com 400
/// (`unsupported_feature`): o catálogo não o liga. Toda ferramenta tem de ir como `function` e a
/// edição passa pelo shell, com o pedido de permissão de sempre.
#[tokio::test(flavor = "multi_thread")]
async fn as_ferramentas_vao_como_funcao_e_a_escrita_pede_permissao() {
    let Some(rig) = rig(EngineKind::Codex, Scenario::WriteFile).await else {
        return;
    };
    let decider = AllowAll::new();
    let session = rig.start(decider.clone(), Vec::new()).await;
    prompt(&session, EngineKind::Codex, "Crie o arquivo ola.txt.").await;
    session.close().await.unwrap();

    let requests = rig.agent_requests();
    assert!(!requests.is_empty(), "nenhuma requisição de agente");
    for r in &requests {
        let tools = mock_llm::tools_of(r.wire.unwrap_or(Wire::Responses), &r.body);
        assert!(
            tools.iter().all(|t| t.kind == "function"),
            "o edge só aceita `function`: {tools:?}"
        );
    }
    // a permissão continua pedida: o catálogo não aprova nada
    assert!(
        !decider.seen.lock().unwrap().is_empty(),
        "sem pedido de permissão"
    );
    let content = std::fs::read_to_string(rig.workspace.join(mock_llm::FILE_NAME)).unwrap();
    assert_eq!(content, mock_llm::FILE_CONTENT);
}
