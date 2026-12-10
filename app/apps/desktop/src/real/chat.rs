//! Modo chat: histórico lido do banco das conversas, resposta em streaming pelo edge.

use std::borrow::Cow;
use std::sync::Arc;

use app_core::arbiter::Mode;
use edge_client::{
    ChatEvent as Wire, ChatMessage, ChatRequest as WireRequest, ContentPart, EdgeError,
};
use futures::StreamExt;
use tokio::sync::Notify;

use super::sink::emit;
use super::{Finish, Inner, RunError};
use crate::attachments::{self, Attachment, ImageCost};
use crate::backend::{ChatEvent, ChatRequest, EventSink, HistoryMessage, HistoryRole, RunMode};

/// Estimativa grosseira de tokens (português: cerca de 3 caracteres por token).
fn estimate_tokens(text: &str) -> u32 {
    (text.chars().count() as u32 / 3).saturating_add(4)
}

/// Custo estimado de uma fala guardada: o texto e as imagens dos anexos.
fn history_cost(message: &HistoryMessage, cost: ImageCost) -> u32 {
    estimate_tokens(&message.content)
        .saturating_add(attachments::image_tokens(&message.attachments, cost))
}

/// Custo estimado de uma mensagem já montada.
fn wire_cost(message: &ChatMessage, cost: ImageCost) -> u32 {
    message
        .parts
        .iter()
        .filter_map(|part| match part {
            ContentPart::Text(text) => Some(estimate_tokens(text)),
            ContentPart::Image(_) => None,
        })
        .fold(estimate_tokens(&message.content), u32::saturating_add)
        .saturating_add(attachments::part_image_tokens(&message.parts, cost))
}

/// Troca os anexos da fala por uma nota no fim do texto.
fn into_note(message: &mut HistoryMessage, note: impl FnOnce(&[Attachment]) -> String) {
    let note = note(&message.attachments);
    message.content = if message.content.trim().is_empty() {
        note
    } else {
        format!("{}\n\n{note}", message.content)
    };
    message.attachments.clear();
}

/// Para um modelo que não lê imagens: os anexos antigos da conversa viram uma nota no texto.
fn without_images(history: &[HistoryMessage]) -> Vec<HistoryMessage> {
    let mut out = history.to_vec();
    out.iter_mut()
        .filter(|m| !m.attachments.is_empty())
        .for_each(|m| into_note(m, attachments::unseen_note));
    out
}

/// O pedido leva as imagens mais recentes até o limite do edge; dali para trás, os anexos viram
/// uma nota. Os anexos da mensagem nova contam primeiro.
fn cap_images(history: &[HistoryMessage], fresh: &[Attachment]) -> Vec<HistoryMessage> {
    let mut used = attachments::wire_bytes(fresh);
    let mut full = false;
    let mut out = history.to_vec();
    for message in out.iter_mut().rev().filter(|m| !m.attachments.is_empty()) {
        let size = attachments::wire_bytes(&message.attachments);
        if !full && used.saturating_add(size) <= attachments::MAX_REQUEST_IMAGE_BYTES {
            used += size;
            continue;
        }
        full = true;
        into_note(message, attachments::left_out_note);
    }
    out
}

/// Saída reservada quando o perfil não diz o máximo.
const DEFAULT_OUTPUT: u32 = 1024;

/// Orçamento do prompt (histórico e mensagem nova): 85 % do que sobra da janela depois de
/// reservar a saída.
pub fn prompt_budget(window: u32, output: u32) -> u32 {
    (f64::from(window.saturating_sub(output)) * 0.85) as u32
}

/// Monta as mensagens do pedido: o histórico mais recente que cabe no orçamento (em tokens
/// estimados, mensagem nova incluída) e, sempre, a mensagem nova. Sem orçamento, tudo.
/// Sem anexos na mensagem nova; o envio usa [`fit_history_with`].
#[cfg(test)]
pub fn fit_history(
    history: &[HistoryMessage],
    text: &str,
    budget_tokens: Option<u32>,
) -> Vec<ChatMessage> {
    fit_history_with(history, text, &[], ImageCost::WORST, budget_tokens)
}

/// Como [`fit_history`], com os anexos da mensagem nova (que vão sempre, como ela) e o custo das
/// imagens no modelo.
pub fn fit_history_with(
    history: &[HistoryMessage],
    text: &str,
    attached: &[Attachment],
    images: ImageCost,
    budget_tokens: Option<u32>,
) -> Vec<ChatMessage> {
    let mut kept: Vec<&HistoryMessage> = Vec::new();
    if let Some(total) = budget_tokens {
        let new_cost =
            estimate_tokens(text).saturating_add(attachments::image_tokens(attached, images));
        let mut budget = total.saturating_sub(new_cost);
        for message in history.iter().rev() {
            let cost = history_cost(message, images);
            if cost > budget {
                break;
            }
            budget -= cost;
            kept.push(message);
        }
        kept.reverse();
    } else {
        kept.extend(history);
    }
    // Os modelos esperam começar por uma fala do usuário.
    while kept.first().is_some_and(|m| m.role != HistoryRole::User) {
        kept.remove(0);
    }
    let mut messages: Vec<ChatMessage> = kept
        .into_iter()
        .map(|m| ChatMessage {
            role: match m.role {
                HistoryRole::User => "user",
                HistoryRole::Assistant => "assistant",
            }
            .into(),
            content: m.content.clone(),
            parts: attachments::parts(&m.attachments),
        })
        .collect();
    messages.push(ChatMessage {
        role: "user".into(),
        content: text.to_owned(),
        parts: attachments::parts(attached),
    });
    messages
}

/// Refaz as mensagens com um orçamento menor, na proporção que o servidor mediu: o prompt
/// tinha `n_prompt` tokens para uma janela de `n_ctx`.
fn trim_for_overflow(
    prior: &[HistoryMessage],
    text: &str,
    attached: &[Attachment],
    images: ImageCost,
    sent: &[ChatMessage],
    (n_prompt, n_ctx): (u64, u64),
    output: u32,
) -> Vec<ChatMessage> {
    let estimated: u64 = sent.iter().map(|m| u64::from(wire_cost(m, images))).sum();
    let target = n_ctx.saturating_sub(u64::from(output)) as f64 * 0.85;
    let scale = if n_prompt == 0 {
        0.5
    } else {
        (target / n_prompt as f64).min(0.95)
    };
    let budget = ((estimated as f64 * scale) as u32).min(estimated.saturating_sub(1) as u32);
    // O "Sobre você" (a primeira de `sent`) fica na frente e sai do orçamento do histórico.
    let system = sent.first().filter(|m| m.role == "system");
    let reserved = system.map_or(0, |m| wire_cost(m, images));
    let mut messages = fit_history_with(
        prior,
        text,
        attached,
        images,
        Some(budget.saturating_sub(reserved)),
    );
    messages.splice(0..0, system.cloned());
    messages
}

fn overflow_message(n_prompt: u64, n_ctx: u64) -> String {
    format!(
        "A conversa é grande demais para o contexto do modelo ({n_prompt} tokens para uma janela de {n_ctx}). Comece uma conversa nova ou escolha um contexto maior nas configurações do modelo."
    )
}

pub(super) async fn run(
    inner: &Arc<Inner>,
    req: &ChatRequest,
    prior: &[HistoryMessage],
    sink: &EventSink,
    cancel: &Notify,
) -> Result<Finish, RunError> {
    debug_assert_eq!(req.mode, RunMode::Chat);
    if req.model.trim().is_empty() {
        return Err("Escolha um modelo antes de enviar.".into());
    }
    if !inner.roles.role_of(&req.model).allows_chat() {
        return Err(format!(
            "O modelo \"{}\" é só para o modo agente; escolha outro para o chat.",
            req.model
        )
        .into());
    }
    inner.ensure_online().await?;
    let client = inner.env.client().map_err(|e| e.to_string())?;
    let known = inner.model_info(&req.model);
    let profile = inner.resolve_profile(&req.model, Mode::Chat, req.context.as_deref());
    let output = profile
        .max_tokens
        .or(profile.max_output)
        .unwrap_or(DEFAULT_OUTPUT);
    // O "Sobre você" vai na frente de tudo e sai do orçamento do histórico.
    let system = inner
        .chat_preamble()
        .await
        .map(|text| ChatMessage::text("system", text));
    let reserved = system.as_ref().map_or(0, |m| estimate_tokens(&m.content));
    let budget = (profile.window_tokens > 0)
        .then(|| prompt_budget(profile.window_tokens, output).saturating_sub(reserved));
    // um modelo sem visão não recebe as imagens antigas da conversa, só uma nota no lugar delas
    let reads_images = known.as_ref().is_some_and(|m| m.capabilities.vision);
    let seen: Cow<'_, [HistoryMessage]> = if !reads_images {
        Cow::Owned(without_images(prior))
    } else if prior.iter().any(|m| !m.attachments.is_empty()) {
        Cow::Owned(cap_images(prior, &req.attachments))
    } else {
        Cow::Borrowed(prior)
    };
    let images = ImageCost::for_model(&req.model);
    let mut messages = fit_history_with(&seen, &req.text, &req.attachments, images, budget);
    messages.splice(0..0, system.clone());
    let base = WireRequest {
        model: req.model.clone(),
        // Modelo sem `cia` (servidor antigo): o esforço global de antes, no corpo. Com `cia`,
        // o esforço vai em `X-CIA-Sampling`.
        reasoning_effort: (profile.fixed
            && known.as_ref().is_some_and(|m| m.capabilities.reasoning))
        .then(|| inner.legacy_effort(&req.model, Mode::Chat).to_owned()),
        context: Some(profile.context_header().to_owned()),
        sampling_header: Some(profile.sampling_header.clone()),
        ..Default::default()
    };

    let label = format!("chat {}", req.conversation_id);
    let Some(lease) = inner.lease(Mode::Chat, &label, sink, cancel).await? else {
        return Ok(Finish::Cancelled);
    };
    emit(sink, ChatEvent::Started)?;
    inner.announce(sink, &req.model, Mode::Chat, &profile.warnings)?;

    let mut trimmed = false;
    let outcome = 'attempts: loop {
        let mut stream = client.chat_stream(WireRequest {
            messages: messages.clone(),
            ..base.clone()
        });
        // Depois do primeiro texto já não dá para refazer o pedido sem repetir a resposta.
        let mut produced = false;
        let overflow = loop {
            let next = tokio::select! {
                biased;
                _ = cancel.notified() => break 'attempts Finish::Cancelled,
                next = stream.next() => next,
            };
            match next {
                Some(Ok(Wire::Context {
                    tier,
                    window,
                    event,
                })) => emit(
                    sink,
                    ChatEvent::Context {
                        tier,
                        window,
                        event,
                    },
                )?,
                Some(Ok(Wire::Content(text))) => {
                    produced = true;
                    emit(sink, ChatEvent::Delta { text })?;
                }
                Some(Ok(Wire::Reasoning(text))) => {
                    produced = true;
                    emit(sink, ChatEvent::Reasoning { text })?;
                }
                Some(Ok(Wire::Usage {
                    prompt_tokens,
                    completion_tokens,
                })) => emit(
                    sink,
                    ChatEvent::Usage {
                        prompt_tokens,
                        completion_tokens,
                    },
                )?,
                Some(Ok(Wire::Done { finish_reason })) => {
                    if finish_reason.as_deref() == Some("length") {
                        emit(
                            sink,
                            ChatEvent::Notice {
                                message: "A resposta foi cortada pelo limite de tamanho.".into(),
                            },
                        )?;
                    }
                    break 'attempts Finish::Completed;
                }
                Some(Err(EdgeError::ContextOverflow {
                    n_prompt, n_ctx, ..
                })) if !produced => break (n_prompt, n_ctx),
                Some(Err(EdgeError::Capacity { message })) => {
                    return Err(RunError::Capacity {
                        message,
                        model: req.model.clone(),
                        tier: profile.tier.clone(),
                    });
                }
                Some(Err(e)) => return Err(e.to_string().into()),
                None => break 'attempts Finish::Completed,
            }
        };
        // Soltar o stream cancela a requisição no servidor.
        drop(stream);

        // Estouro: apara o histórico pelos números do servidor e tenta mais uma vez.
        if trimmed {
            return Err(overflow_message(overflow.0, overflow.1).into());
        }
        let shorter = trim_for_overflow(
            &seen,
            &req.text,
            &req.attachments,
            images,
            &messages,
            overflow,
            output,
        );
        if shorter.len() >= messages.len() {
            return Err(overflow_message(overflow.0, overflow.1).into());
        }
        trimmed = true;
        messages = shorter;
        emit(
            sink,
            ChatEvent::Notice {
                message: "O histórico foi encurtado para caber no contexto do modelo.".into(),
            },
        )?;
    };
    drop(lease);
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: HistoryRole, content: &str) -> HistoryMessage {
        HistoryMessage {
            role,
            content: content.into(),
            attachments: Vec::new(),
        }
    }

    #[test]
    fn keeps_everything_without_a_known_window() {
        let history = vec![
            msg(HistoryRole::User, "a"),
            msg(HistoryRole::Assistant, "b"),
        ];
        let out = fit_history(&history, "c", None);
        let roles: Vec<_> = out.iter().map(|m| m.role.as_str()).collect();
        assert_eq!(roles, ["user", "assistant", "user"]);
        assert_eq!(out.last().unwrap().content, "c");
    }

    #[test]
    fn the_budget_is_85_percent_of_the_window_minus_the_output() {
        assert_eq!(prompt_budget(32768, 8192), 20889);
        assert_eq!(prompt_budget(1000, 1024), 0);
    }

    /// Uma conversa longa: `n` falas de 6 000 caracteres (~2 004 tokens estimados), começando e
    /// terminando em pontas diferentes (usuário, assistente, usuário…).
    fn long_history(n: usize) -> Vec<HistoryMessage> {
        let body = "x".repeat(6000);
        (0..n)
            .map(|i| {
                msg(
                    if i % 2 == 0 {
                        HistoryRole::User
                    } else {
                        HistoryRole::Assistant
                    },
                    &body,
                )
            })
            .collect()
    }

    /// O Qwen 4: janelas de 512k e 1M (com saída de 16384) cabem em `u32` e cortam o histórico
    /// pela conta de sempre.
    #[test]
    fn the_budget_and_the_cut_hold_for_512k_and_1m_windows() {
        assert_eq!(prompt_budget(524_288, 16_384), 431_718);
        assert_eq!(prompt_budget(1_048_576, 16_384), 877_363);
        assert!(
            prompt_budget(u32::MAX, 0) > 3_000_000_000,
            "sem estouro de u32"
        );

        let history = long_history(600); // ~1,2 milhão de tokens
        // a mensagem nova custa 5 tokens; cada fala, 2 004
        let at_512k = fit_history(&history, "agora", Some(prompt_budget(524_288, 16_384)));
        // 215 falas cabem (índices 385 a 599); a primeira é do assistente e sai
        assert_eq!(at_512k.len(), 214 + 1);
        let at_1m = fit_history(&history, "agora", Some(prompt_budget(1_048_576, 16_384)));
        assert_eq!(at_1m.len(), 436 + 1);
        for kept in [&at_512k, &at_1m] {
            assert_eq!(kept.first().unwrap().role, "user");
            assert_eq!(kept.last().unwrap().content, "agora");
        }
        // o 1M mantém o que o 512k já cortou
        assert!(at_1m.len() > at_512k.len());
    }

    #[test]
    fn an_overflow_at_512k_and_1m_trims_in_the_servers_proportion() {
        let history = long_history(600);
        let sent = fit_history(&history, "agora", None);
        for (n_prompt, n_ctx) in [(700_000, 524_288), (1_200_000, 1_048_576)] {
            let shorter = trim_for_overflow(
                &history,
                "agora",
                &[],
                ImageCost::WORST,
                &sent,
                (n_prompt, n_ctx),
                16_384,
            );
            assert!(shorter.len() < sent.len(), "{n_ctx}");
            assert!(shorter.len() > 1, "{n_ctx}");
            assert_eq!(shorter.last().unwrap().content, "agora");
            assert_eq!(shorter.first().unwrap().role, "user");
        }
    }

    #[test]
    fn drops_the_oldest_messages_and_starts_on_a_user_turn() {
        let big = "x".repeat(3000); // ~1000 tokens
        let history = vec![
            msg(HistoryRole::User, &big),
            msg(HistoryRole::Assistant, &big),
            msg(HistoryRole::User, "recente"),
            msg(HistoryRole::Assistant, "resposta recente"),
        ];
        // orçamento de 820 tokens: a mensagem nova custa 5; sobram ~815 para o histórico
        let out = fit_history(&history, "agora", Some(820));
        let contents: Vec<_> = out.iter().map(|m| m.content.as_str()).collect();
        assert_eq!(contents, ["recente", "resposta recente", "agora"]);
        // se o corte deixar uma fala do assistente na frente, ela também sai
        let history = vec![
            msg(HistoryRole::User, &big),
            msg(HistoryRole::Assistant, "curta"),
        ];
        let out = fit_history(&history, "agora", Some(1010));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn images_count_in_the_budget_and_go_before_the_text() {
        use crate::attachments::tests::photo;
        let mut old = msg(HistoryRole::User, "olha esta");
        old.attachments = vec![photo("velha.jpg")];
        let history = vec![old, msg(HistoryRole::Assistant, "um gato")];
        let qwen = ImageCost::for_model("qwen4-35b-a3b-iq1m-512k");
        let gemma = ImageCost::for_model("gemma4-12b-qat-ud-q4xl-256k");
        let all = fit_history_with(&history, "e esta?", &[photo("nova.jpg")], qwen, None);
        assert_eq!(all[0].parts.len(), 2, "legenda e imagem");
        assert_eq!(
            all[2].parts[0],
            ContentPart::Text("Imagem \"nova.jpg\":".into())
        );
        // no Qwen 4, cada foto custa 1.800 tokens estimados: com 2.500, a nova cabe e a antiga sai
        let tight = fit_history_with(&history, "e esta?", &[photo("nova.jpg")], qwen, Some(2500));
        assert_eq!(tight.len(), 1);
        // no Gemma, 300: as duas cabem
        let roomy = fit_history_with(&history, "e esta?", &[photo("nova.jpg")], gemma, Some(2500));
        assert_eq!(roomy.len(), 3);
        assert_eq!(
            tight[0].parts.len(),
            2,
            "a mensagem nova vai sempre, com o anexo"
        );

        // um modelo sem visão recebe só a nota no lugar da imagem antiga
        let blind = without_images(&history);
        assert!(blind[0].attachments.is_empty());
        assert_eq!(
            blind[0].content,
            "olha esta\n\n[Anexos que este modelo não vê: velha.jpg]"
        );
    }

    #[test]
    fn old_images_past_the_edge_limit_become_a_note() {
        use crate::attachments::tests::photo;
        use crate::attachments::{Frame, MAX_REQUEST_IMAGE_BYTES};
        // cada foto antiga ocupa 40 % do limite: cabem as duas mais recentes
        let big = |name: &str| {
            let mut p = photo(name);
            p.frames = vec![Frame {
                data: "x".repeat(MAX_REQUEST_IMAGE_BYTES * 2 / 5),
                at_ms: None,
            }];
            p
        };
        let history: Vec<_> = ["a.jpg", "b.jpg", "c.jpg"]
            .iter()
            .flat_map(|name| {
                let mut asked = msg(HistoryRole::User, "olha");
                asked.attachments = vec![big(name)];
                [asked, msg(HistoryRole::Assistant, "visto")]
            })
            .collect();
        let capped = cap_images(&history, &[]);
        assert_eq!(
            capped[0].content,
            "olha\n\n[Anexos antigos que ficaram fora deste pedido: a.jpg]"
        );
        assert!(capped[0].attachments.is_empty());
        assert_eq!(capped[2].attachments.len(), 1);
        assert_eq!(capped[4].attachments.len(), 1);
        // com uma foto nova grande, só a mais recente das antigas cabe
        let capped = cap_images(&history, &[big("nova.jpg")]);
        assert!(capped[2].attachments.is_empty());
        assert_eq!(capped[4].attachments.len(), 1);
    }

    #[test]
    fn the_new_message_always_goes() {
        let out = fit_history(&[], &"y".repeat(100_000), Some(100));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn an_overflow_shrinks_the_budget_in_the_servers_proportion() {
        let history: Vec<_> = (0..20)
            .flat_map(|i| {
                [
                    msg(
                        HistoryRole::User,
                        &format!("pergunta {i} {}", "p".repeat(290)),
                    ),
                    msg(
                        HistoryRole::Assistant,
                        &format!("resposta {i} {}", "r".repeat(290)),
                    ),
                ]
            })
            .collect();
        let sent = fit_history(&history, "agora", None);
        let shorter = trim_for_overflow(
            &history,
            "agora",
            &[],
            ImageCost::WORST,
            &sent,
            (9000, 6000),
            1024,
        );
        assert!(
            shorter.len() < sent.len(),
            "{} >= {}",
            shorter.len(),
            sent.len()
        );
        assert_eq!(shorter.last().unwrap().content, "agora");
        assert_eq!(shorter.first().unwrap().role, "user");
        // sem nada para cortar, o resultado não encolhe e quem chama desiste
        let only = fit_history(&[], "agora", None);
        assert_eq!(
            trim_for_overflow(
                &[],
                "agora",
                &[],
                ImageCost::WORST,
                &only,
                (9000, 6000),
                1024
            )
            .len(),
            1
        );
    }

    #[test]
    fn an_overflow_keeps_the_system_message_first_and_pays_for_it() {
        let history: Vec<_> = (0..20)
            .flat_map(|i| {
                [
                    msg(HistoryRole::User, &format!("p{i} {}", "p".repeat(290))),
                    msg(HistoryRole::Assistant, &format!("r{i} {}", "r".repeat(290))),
                ]
            })
            .collect();
        let system = ChatMessage::text("system", "s".repeat(1500));
        let mut sent = fit_history(&history, "agora", None);
        sent.insert(0, system.clone());
        let overflow = (9000, 6000);
        let with = trim_for_overflow(
            &history,
            "agora",
            &[],
            ImageCost::WORST,
            &sent,
            overflow,
            1024,
        );
        let without = trim_for_overflow(
            &history,
            "agora",
            &[],
            ImageCost::WORST,
            &sent[1..],
            overflow,
            1024,
        );
        assert_eq!(with[0], system);
        assert_eq!(with.last().unwrap().content, "agora");
        assert!(with.len() < sent.len());
        assert!(
            with.len() <= without.len() + 1,
            "o sistema ocupa lugar no orçamento"
        );
    }
}
