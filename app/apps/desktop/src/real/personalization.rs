//! O "Sobre você" (Personalização) no chat: o perfil vira um texto no começo da conversa.
//!
//! Só o chat recebe o texto, sem pedir: ele fala com o modelo local e não tem ferramentas. O agente
//! continua lendo a memória só pela ponte, com a permissão de cada leitura.

use serde_json::{Map, Value, json};

use super::Inner;
use crate::backend::ProfileFact;

/// Limite do texto inteiro, em caracteres (valores escalares Unicode). A interface avisa.
pub const PREAMBLE_MAX_CHARS: usize = 4000;

const HEADER: &str = "Sobre a pessoa com quem você conversa (ela escreveu isto em Personalização):";

/// Os fatos fixos, na ordem em que entram, com o rótulo de cada um.
const FIXED: [(&str, &str); 3] = [
    ("nome", "Como chamar"),
    ("trabalho", "O que faz"),
    ("preferencias", "Como prefere as respostas"),
];

/// Tira as pontas e troca cada quebra de linha (com os espaços em volta) por um espaço só.
fn one_line(value: &str) -> String {
    value
        .split(['\r', '\n'])
        .map(str::trim)
        .filter(|piece| !piece.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Monta o texto do "Sobre você" a partir dos fatos do perfil, ou `None` sem nenhum fato com valor.
///
/// Formato (linhas unidas por `\n`; a interface calcula o mesmo texto para mostrar o tamanho):
///
/// ```text
/// Sobre a pessoa com quem você conversa (ela escreveu isto em Personalização):
/// - Como chamar: {nome}
/// - O que faz: {trabalho}
/// - Como prefere as respostas: {preferencias}
/// - {chave}: {valor}
/// ```
///
/// Primeiro `nome`, `trabalho` e `preferencias` (cada um só se tiver valor), depois os outros
/// fatos na ordem recebida. Cada valor sai sem as pontas e numa linha só. O texto inteiro não
/// passa de [`PREAMBLE_MAX_CHARS`] caracteres: as linhas entram em ordem e param antes da primeira
/// que estouraria o limite; se nem a primeira cabe, ela é cortada para caber.
pub fn build_preamble(facts: &[ProfileFact]) -> Option<String> {
    let value_of = |key: &str| {
        facts
            .iter()
            .find(|f| f.key == key)
            .map(|f| one_line(&f.value))
    };
    let fixed = FIXED
        .iter()
        .filter_map(|(key, label)| Some((*label, value_of(key)?)));
    let others = facts
        .iter()
        .filter(|f| !FIXED.iter().any(|(key, _)| *key == f.key))
        .map(|f| (f.key.as_str(), one_line(&f.value)));
    let lines: Vec<String> = fixed
        .chain(others)
        .filter(|(_, value)| !value.is_empty())
        .map(|(label, value)| format!("- {label}: {value}"))
        .collect();

    let mut text = String::from(HEADER);
    let mut used = text.chars().count();
    let mut any = false;
    for line in &lines {
        let cost = 1 + line.chars().count();
        if used + cost <= PREAMBLE_MAX_CHARS {
            text.push('\n');
            text.push_str(line);
            used += cost;
            any = true;
        } else if !any {
            // nem a primeira linha cabe: corta o valor dela
            let room = PREAMBLE_MAX_CHARS.saturating_sub(used + 1);
            let cut: String = line.chars().take(room).collect();
            if !cut.trim().is_empty() {
                text.push('\n');
                text.push_str(cut.trim_end());
                any = true;
            }
            break;
        } else {
            break;
        }
    }
    any.then_some(text)
}

/// Põe o texto no começo da mensagem de sistema de um pedido OpenAI. Sem mensagem de sistema na
/// frente, cria uma. Conteúdo em partes: o texto entra como a primeira parte.
pub fn apply_preamble(body: &mut Map<String, Value>, preamble: &str) {
    let system = Value::Object(Map::from_iter([
        ("role".to_owned(), json!("system")),
        ("content".to_owned(), json!(preamble)),
    ]));
    let Some(Value::Array(messages)) = body.get_mut("messages") else {
        body.insert("messages".into(), Value::Array(vec![system]));
        return;
    };
    let first = messages.first_mut().and_then(Value::as_object_mut);
    let Some(first) = first.filter(|m| m.get("role").and_then(Value::as_str) == Some("system"))
    else {
        messages.insert(0, system);
        return;
    };
    let merged = match first.get_mut("content") {
        Some(Value::String(content)) if !content.trim().is_empty() => {
            Some(json!(format!("{preamble}\n\n{content}")))
        }
        Some(Value::Array(parts)) => {
            parts.insert(
                0,
                json!({"type": "text", "text": format!("{preamble}\n\n")}),
            );
            None
        }
        _ => Some(json!(preamble)),
    };
    if let Some(content) = merged {
        first.insert("content".into(), content);
    }
}

impl Inner {
    /// O texto do "Sobre você" para o chat: `None` com o interruptor desligado, sem memória, sem
    /// fatos ou se o perfil não pôde ser lido (o pedido segue sem ele; o conteúdo nunca vai ao log).
    pub(super) async fn chat_preamble(&self) -> Option<String> {
        if !self.env.settings().personalize_chat {
            return None;
        }
        let facts = self.profile_facts().await.ok()?;
        build_preamble(&facts)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(key: &str, value: &str) -> ProfileFact {
        ProfileFact {
            key: key.into(),
            value: value.into(),
        }
    }

    #[test]
    fn no_facts_or_only_empty_ones_give_nothing() {
        assert_eq!(build_preamble(&[]), None);
        assert_eq!(
            build_preamble(&[fact("nome", "  "), fact("cidade", "\n")]),
            None
        );
    }

    #[test]
    fn fixed_facts_come_first_with_their_labels_then_the_others_in_order() {
        let text = build_preamble(&[
            fact("cidade", "Recife"),
            fact("preferencias", "curtas"),
            fact("animal", "gato"),
            fact("nome", "Ana"),
            fact("trabalho", "enfermeira"),
        ])
        .unwrap();
        assert_eq!(
            text,
            "Sobre a pessoa com quem você conversa (ela escreveu isto em Personalização):\n\
             - Como chamar: Ana\n\
             - O que faz: enfermeira\n\
             - Como prefere as respostas: curtas\n\
             - cidade: Recife\n\
             - animal: gato"
        );
    }

    #[test]
    fn empty_facts_are_skipped() {
        let text =
            build_preamble(&[fact("nome", ""), fact("trabalho", " x "), fact("a", " ")]).unwrap();
        assert!(text.ends_with("\n- O que faz: x"));
        assert!(!text.contains("Como chamar") && !text.contains("- a:"));
    }

    #[test]
    fn line_breaks_collapse_into_one_space() {
        let text =
            build_preamble(&[fact("preferencias", " curtas\r\n  e\n\n diretas \n")]).unwrap();
        assert!(text.ends_with("- Como prefere as respostas: curtas e diretas"));
    }

    #[test]
    fn the_cap_stops_before_the_first_line_that_overflows() {
        let long = "x".repeat(1500);
        let facts = [
            fact("nome", &long),
            fact("trabalho", &long),
            fact("preferencias", &long),
            fact("z", "curto"),
        ];
        let text = build_preamble(&facts).unwrap();
        assert!(text.chars().count() <= PREAMBLE_MAX_CHARS);
        assert!(text.contains("O que faz") && !text.contains("Como prefere"));
        assert!(
            !text.contains("- z:"),
            "as linhas seguintes não pulam o corte"
        );
    }

    #[test]
    fn a_first_line_that_does_not_fit_is_cut() {
        let text = build_preamble(&[fact("nome", &"é".repeat(9000))]).unwrap();
        assert_eq!(text.chars().count(), PREAMBLE_MAX_CHARS);
        assert!(text.contains("\n- Como chamar: éé"));
    }

    #[test]
    fn apply_creates_a_system_message_when_the_first_is_not_one() {
        let mut body = json!({"messages": [{"role": "user", "content": "oi"}]});
        apply_preamble(body.as_object_mut().unwrap(), "P");
        assert_eq!(
            body["messages"],
            json!([{"role": "system", "content": "P"}, {"role": "user", "content": "oi"}])
        );
        let mut empty = json!({});
        apply_preamble(empty.as_object_mut().unwrap(), "P");
        assert_eq!(empty["messages"][0]["content"], "P");
    }

    #[test]
    fn apply_puts_the_text_before_a_string_system_message() {
        let mut body = json!({"messages": [{"role": "system", "content": "Seja breve."}]});
        apply_preamble(body.as_object_mut().unwrap(), "P");
        assert_eq!(body["messages"][0]["content"], "P\n\nSeja breve.");
        let mut blank = json!({"messages": [{"role": "system", "content": "  \n"}]});
        apply_preamble(blank.as_object_mut().unwrap(), "P");
        assert_eq!(blank["messages"][0]["content"], "P");
    }

    #[test]
    fn apply_inserts_a_text_part_in_an_array_system_message() {
        let mut body = json!({"messages": [
            {"role": "system", "content": [{"type": "text", "text": "A"}]}
        ]});
        apply_preamble(body.as_object_mut().unwrap(), "P");
        assert_eq!(
            body["messages"][0]["content"],
            json!([{"type": "text", "text": "P\n\n"}, {"type": "text", "text": "A"}])
        );
    }

    #[test]
    fn apply_replaces_a_null_or_missing_system_content() {
        let mut null = json!({"messages": [{"role": "system", "content": null}]});
        apply_preamble(null.as_object_mut().unwrap(), "P");
        assert_eq!(null["messages"][0]["content"], "P");
        let mut missing = json!({"messages": [{"role": "system"}]});
        apply_preamble(missing.as_object_mut().unwrap(), "P");
        assert_eq!(missing["messages"][0]["content"], "P");
    }
}
