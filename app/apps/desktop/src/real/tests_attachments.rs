//! Fotos e vídeos no modo chat (decisão do dono, 05/12): só para um modelo que o servidor diz que
//! lê imagens, guardados no `conversas.db` e reenviados no histórico. Contra o `mock-llm`; nada
//! toca o servidor real.

use mock_llm::{Scenario, Wire};
use serde_json::{Value, json};

use super::tests::{Events, Harness, harness, request};
use crate::attachments::tests::{JPEG, photo};
use crate::attachments::{Attachment, AttachmentKind, Frame};
use crate::backend::{Backend, ChatRequest, DoneReason, RunMode};

const MODEL: &str = "mock-agent";

async fn with_vision(h: &Harness, on: bool) {
    h.mock.set_model_capabilities(
        MODEL,
        on.then(|| json!({ "streaming": true, "vision": true })),
    );
    h.backend.models_list().await.unwrap();
}

async fn send(h: &Harness, req: ChatRequest) -> Events {
    let events = Events::default();
    h.backend.chat_send(req, events.sink()).await.unwrap();
    events
}

fn chat(run: &str, text: &str, attachments: Vec<Attachment>) -> ChatRequest {
    ChatRequest {
        attachments,
        ..request(run, RunMode::Chat, text)
    }
}

/// Os corpos dos pedidos de chat que chegaram ao mock, em ordem.
fn chat_bodies(h: &Harness) -> Vec<Value> {
    h.mock
        .recorded()
        .into_iter()
        .filter(|r| r.wire == Some(Wire::Chat))
        .map(|r| r.body)
        .collect()
}

#[tokio::test]
async fn a_photo_goes_as_an_image_part_and_comes_back_in_the_history() {
    let h = harness(Scenario::Text, None).await;
    with_vision(&h, true).await;
    let models = h.backend.models_list().await.unwrap();
    assert!(models.iter().any(|m| m.id == MODEL && m.vision));

    let first = send(&h, chat("r1", "o que é isto?", vec![photo("gato.jpg")])).await;
    assert_eq!(
        first.done(),
        Some(DoneReason::Completed),
        "{:?}",
        first.all()
    );
    let body = chat_bodies(&h).pop().unwrap();
    let content = &body["messages"].as_array().unwrap().last().unwrap()["content"];
    assert_eq!(
        content,
        &json!([
            { "type": "text", "text": "Imagem \"gato.jpg\":" },
            { "type": "image_url", "image_url": { "url": JPEG } },
            { "type": "text", "text": "o que é isto?" }
        ])
    );

    let saved = h.backend.conversation_get("c1".into()).await.unwrap();
    let shown = &saved.messages[0].attachments;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].name, "gato.jpg");
    assert!(shown[0].thumb.starts_with("data:image/jpeg;base64,"));
    assert!(saved.messages[1].attachments.is_empty());

    // a próxima rodada reenvia a foto no histórico
    let second = send(&h, chat("r2", "e a cor?", Vec::new())).await;
    assert_eq!(second.done(), Some(DoneReason::Completed));
    let body = chat_bodies(&h).pop().unwrap();
    let messages = body["messages"].as_array().unwrap();
    assert_eq!(messages[0]["content"][1]["image_url"]["url"], JPEG);
    assert_eq!(messages.last().unwrap()["content"], "e a cor?");
}

#[tokio::test]
async fn a_video_goes_as_its_frames_and_a_message_can_be_only_attachments() {
    let h = harness(Scenario::Text, None).await;
    with_vision(&h, true).await;
    let video = Attachment {
        kind: AttachmentKind::Video,
        name: "praia.mp4".into(),
        thumb: JPEG.into(),
        frames: (0..3)
            .map(|i| Frame {
                data: JPEG.into(),
                at_ms: Some(i * 10_000),
            })
            .collect(),
    };
    let events = send(&h, chat("r1", "", vec![video])).await;
    assert_eq!(
        events.done(),
        Some(DoneReason::Completed),
        "{:?}",
        events.all()
    );
    let body = chat_bodies(&h).pop().unwrap();
    let content = body["messages"][0]["content"].as_array().unwrap().clone();
    assert_eq!(
        content[0]["text"],
        "Vídeo \"praia.mp4\": 3 quadros em ordem, de 0:00 a 0:20."
    );
    assert_eq!(content.len(), 4, "legenda e três quadros, sem texto vazio");

    let saved = h.backend.conversation_get("c1".into()).await.unwrap();
    assert_eq!(
        saved.conversation.title, "praia.mp4",
        "o título vem do anexo"
    );
    assert_eq!(saved.messages[0].attachments[0].frames, 3);
}

#[tokio::test]
async fn without_vision_or_in_agent_mode_nothing_is_sent_or_saved() {
    let h = harness(Scenario::Text, None).await;
    let refused = send(&h, chat("r1", "e isto?", vec![photo("gato.jpg")])).await;
    let error = refused.error().unwrap();
    assert!(error.contains("não lê imagens"), "{error}");
    assert!(chat_bodies(&h).is_empty());
    assert!(h.backend.conversation_get("c1".into()).await.is_err());

    with_vision(&h, true).await;
    let agent = ChatRequest {
        attachments: vec![photo("gato.jpg")],
        ..request("r2", RunMode::Agent, "olhe a foto")
    };
    let refused = send(&h, agent).await;
    assert!(refused.error().unwrap().contains("só vão no modo chat"));

    // um anexo que não é imagem também para tudo
    let mut fake = photo("pagina.html");
    fake.frames[0].data = "data:text/html;base64,PGI+".into();
    let refused = send(&h, chat("r3", "veja", vec![fake])).await;
    assert!(refused.error().unwrap().contains("pagina.html"));
    assert!(chat_bodies(&h).is_empty());
}

#[tokio::test]
async fn a_model_without_vision_gets_a_note_in_place_of_old_images() {
    let h = harness(Scenario::Text, None).await;
    with_vision(&h, true).await;
    send(&h, chat("r1", "olha", vec![photo("gato.jpg")])).await;
    with_vision(&h, false).await;
    let events = send(&h, chat("r2", "e agora?", Vec::new())).await;
    assert_eq!(
        events.done(),
        Some(DoneReason::Completed),
        "{:?}",
        events.all()
    );
    let body = chat_bodies(&h).pop().unwrap();
    assert_eq!(
        body["messages"][0]["content"],
        "olha\n\n[Anexos que este modelo não vê: gato.jpg]"
    );
    assert!(!body.to_string().contains("image_url"));
}
