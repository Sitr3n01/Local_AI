//! Anexos do modo chat (decisão do dono, 05/12): fotos e vídeos, pelo + do compositor.
//!
//! A interface faz o trabalho pesado: reduz a foto (lado maior de até 1536 px), tira até 8
//! quadros do vídeo (até 768 px) e manda tudo como data URL, com uma miniatura. Aqui só se
//! confere o que chegou, se guarda no `conversas.db` e se monta a mensagem do formato OpenAI.
//!
//! O modelo precisa ler imagens (`capabilities.vision` em `/v1/models`): sem isso, a rodada
//! falha antes de gravar a mensagem. Um vídeo vai como os quadros dele, em ordem, com uma
//! legenda; o servidor não recebe o arquivo de vídeo.

use app_core::conversations::{AttachmentKind as StoredKind, MessageAttachment, StoredImage};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use edge_client::ContentPart;
use serde::{Deserialize, Serialize};

/// Anexos por mensagem.
pub const MAX_ATTACHMENTS: usize = 6;
/// Quadros por vídeo.
pub const MAX_VIDEO_FRAMES: usize = 16;
/// Tamanho de uma imagem enviada ao modelo, depois de decodificada.
const MAX_IMAGE_BYTES: usize = 4 * 1024 * 1024;
/// Tamanho de uma miniatura.
const MAX_THUMB_BYTES: usize = 512 * 1024;
/// Tamanho de todos os anexos de uma mensagem juntos. Em base64 isso dá uns 10,7 MB, abaixo do
/// limite de imagens por pedido ([`MAX_REQUEST_IMAGE_BYTES`]).
const MAX_TOTAL_BYTES: usize = 8 * 1024 * 1024;
/// Imagens (em data URL) que um pedido leva no máximo. O edge aceita 16 MiB por pedido
/// (`DefaultMaxWireBytes`), e o resto fica para o texto: os anexos mais antigos da conversa que
/// passarem disso vão como uma nota.
pub const MAX_REQUEST_IMAGE_BYTES: usize = 11 * 1024 * 1024;
/// Caracteres do nome mostrado.
const MAX_NAME_CHARS: usize = 120;
/// Começo da legenda de um vídeo nas partes da mensagem ([`parts`]).
const VIDEO_CAPTION: &str = "Vídeo \"";

/// Tokens que uma imagem custa ao modelo, para o corte do histórico.
///
/// Medido em 08/12/2026 com as imagens no tamanho que a interface manda
/// (`docs/historico/RESULTADOS-FASE-3.md`, "Visão"). O Qwen 4 cresce com a imagem: 795 tokens numa foto de
/// 1024 px, 1.755 numa de 1536 px e ~352 por quadro de 768 px. O Gemma 4 12B tem orçamento fixo:
/// 292 por foto, de qualquer tamanho, e ~160 por quadro.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageCost {
    /// Uma foto (lado maior de até 1536 px).
    pub photo: u32,
    /// Um quadro de vídeo (até 768 px).
    pub frame: u32,
}

impl ImageCost {
    /// O pior caso medido (o Qwen 4), que vale para um modelo sem medida.
    pub const WORST: Self = Self {
        photo: 1800,
        frame: 360,
    };
    /// Os Gemma 4 12B.
    const GEMMA: Self = Self {
        photo: 300,
        frame: 160,
    };

    /// O custo para o id do modelo no servidor.
    pub fn for_model(model: &str) -> Self {
        if model.to_ascii_lowercase().contains("gemma") {
            Self::GEMMA
        } else {
            Self::WORST
        }
    }

    fn of(self, kind: AttachmentKind) -> u32 {
        match kind {
            AttachmentKind::Image => self.photo,
            AttachmentKind::Video => self.frame,
        }
    }
}

/// Os formatos que a interface manda.
const FORMATS: [&str; 3] = ["image/jpeg", "image/png", "image/webp"];

/// Foto ou vídeo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AttachmentKind {
    Image,
    Video,
}

/// Uma imagem que vai para o modelo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Frame {
    /// Data URL (`data:image/jpeg;base64,...`).
    pub data: String,
    /// Momento do quadro no vídeo, em milissegundos.
    #[serde(default)]
    pub at_ms: Option<u64>,
}

/// Um anexo como a interface manda e como o histórico o guarda.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attachment {
    pub kind: AttachmentKind,
    /// Nome do arquivo.
    pub name: String,
    /// Miniatura para a interface (data URL).
    pub thumb: String,
    /// A foto (um quadro) ou os quadros do vídeo, em ordem.
    pub frames: Vec<Frame>,
}

/// O anexo na conversa guardada: só a miniatura e quantos quadros foram.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AttachmentView {
    pub kind: AttachmentKind,
    pub name: String,
    pub thumb: String,
    pub frames: usize,
}

fn data_url(mime: &str, data: &[u8]) -> String {
    format!("data:{mime};base64,{}", STANDARD.encode(data))
}

/// Lê um data URL de imagem. `None` se o formato não é um dos aceitos ou o conteúdo não decodifica.
fn decode(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let rest = url.strip_prefix("data:")?;
    let (mime, body) = rest.split_once(";base64,")?;
    let mime = FORMATS.into_iter().find(|f| f.eq_ignore_ascii_case(mime))?;
    let data = STANDARD.decode(body.trim()).ok()?;
    (!data.is_empty()).then_some((mime, data))
}

/// Só o nome do arquivo, sem pasta nem caracteres de controle, com um limite de tamanho.
fn clean_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw);
    let flat: String = base.chars().filter(|c| !c.is_control()).collect();
    let name: String = flat.trim().chars().take(MAX_NAME_CHARS).collect();
    if name.is_empty() {
        "anexo".into()
    } else {
        name
    }
}

/// Confere os anexos de uma mensagem e os converte para o banco.
pub fn check(list: &[Attachment]) -> Result<Vec<MessageAttachment>, String> {
    if list.len() > MAX_ATTACHMENTS {
        return Err(format!(
            "Uma mensagem leva até {MAX_ATTACHMENTS} anexos; tire alguns."
        ));
    }
    let mut total = 0usize;
    let mut out = Vec::with_capacity(list.len());
    for attachment in list {
        let name = clean_name(&attachment.name);
        let invalid = || format!("O anexo \"{name}\" não chegou como imagem válida.");
        let frames = attachment.frames.len();
        let (kind, allowed) = match attachment.kind {
            AttachmentKind::Image => (StoredKind::Image, frames == 1),
            AttachmentKind::Video => (StoredKind::Video, (1..=MAX_VIDEO_FRAMES).contains(&frames)),
        };
        if !allowed {
            return Err(invalid());
        }
        let (thumb_mime, thumb) = decode(&attachment.thumb).ok_or_else(invalid)?;
        if thumb.len() > MAX_THUMB_BYTES {
            return Err(invalid());
        }
        let mut images = Vec::with_capacity(frames);
        for frame in &attachment.frames {
            let (mime, data) = decode(&frame.data).ok_or_else(invalid)?;
            if data.len() > MAX_IMAGE_BYTES {
                return Err(format!(
                    "O anexo \"{name}\" é grande demais, mesmo reduzido."
                ));
            }
            total += data.len();
            images.push(StoredImage {
                mime: mime.to_owned(),
                data,
                at_ms: frame
                    .at_ms
                    .filter(|_| kind == StoredKind::Video)
                    .map(|ms| ms.min(i64::MAX as u64) as i64),
            });
        }
        total += thumb.len();
        out.push(MessageAttachment {
            kind,
            name,
            thumb: StoredImage {
                mime: thumb_mime.to_owned(),
                data: thumb,
                at_ms: None,
            },
            frames: images,
        });
    }
    if total > MAX_TOTAL_BYTES {
        return Err("Os anexos desta mensagem passam de 8 MB juntos; tire alguns.".into());
    }
    Ok(out)
}

/// O anexo guardado, de volta ao formato do histórico (para reenviar ao modelo).
pub fn from_stored(stored: &MessageAttachment) -> Attachment {
    Attachment {
        kind: match stored.kind {
            StoredKind::Image => AttachmentKind::Image,
            StoredKind::Video => AttachmentKind::Video,
        },
        name: stored.name.clone(),
        thumb: data_url(&stored.thumb.mime, &stored.thumb.data),
        frames: stored
            .frames
            .iter()
            .map(|f| Frame {
                data: data_url(&f.mime, &f.data),
                at_ms: f.at_ms.map(|ms| ms.max(0) as u64),
            })
            .collect(),
    }
}

/// O anexo guardado, como a conversa o mostra.
pub fn view_stored(stored: &MessageAttachment) -> AttachmentView {
    AttachmentView {
        kind: match stored.kind {
            StoredKind::Image => AttachmentKind::Image,
            StoredKind::Video => AttachmentKind::Video,
        },
        name: stored.name.clone(),
        thumb: data_url(&stored.thumb.mime, &stored.thumb.data),
        frames: stored.frames.len(),
    }
}

/// O anexo enviado agora, como a conversa o mostra.
pub fn view(attachment: &Attachment) -> AttachmentView {
    AttachmentView {
        kind: attachment.kind,
        name: clean_name(&attachment.name),
        thumb: attachment.thumb.clone(),
        frames: attachment.frames.len(),
    }
}

/// `m:ss` de um momento em milissegundos.
fn clock(ms: u64) -> String {
    let seconds = ms / 1000;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// As partes da mensagem para o modelo: para cada anexo, uma legenda e as imagens dele.
pub fn parts(list: &[Attachment]) -> Vec<ContentPart> {
    let mut out = Vec::new();
    for attachment in list {
        let name = clean_name(&attachment.name);
        let caption = match attachment.kind {
            AttachmentKind::Image => format!("Imagem \"{name}\":"),
            AttachmentKind::Video => {
                let times: Vec<u64> = attachment.frames.iter().filter_map(|f| f.at_ms).collect();
                let span = match (times.first(), times.last()) {
                    (Some(first), Some(last)) if times.len() == attachment.frames.len() => {
                        format!(", de {} a {}", clock(*first), clock(*last))
                    }
                    _ => String::new(),
                };
                format!(
                    "{VIDEO_CAPTION}{name}\": {} quadros em ordem{span}.",
                    attachment.frames.len()
                )
            }
        };
        out.push(ContentPart::Text(caption));
        out.extend(
            attachment
                .frames
                .iter()
                .map(|f| ContentPart::Image(f.data.clone())),
        );
    }
    out
}

/// Tokens estimados das imagens dos anexos.
pub fn image_tokens(list: &[Attachment], cost: ImageCost) -> u32 {
    list.iter()
        .map(|a| (a.frames.len() as u32).saturating_mul(cost.of(a.kind)))
        .fold(0, u32::saturating_add)
}

/// Tokens estimados das imagens de partes montadas por [`parts`]: os quadros de um vídeo vêm
/// depois da legenda dele.
pub fn part_image_tokens(list: &[ContentPart], cost: ImageCost) -> u32 {
    let mut kind = AttachmentKind::Image;
    let mut total = 0u32;
    for part in list {
        match part {
            ContentPart::Text(caption) => {
                kind = if caption.starts_with(VIDEO_CAPTION) {
                    AttachmentKind::Video
                } else {
                    AttachmentKind::Image
                };
            }
            ContentPart::Image(_) => total = total.saturating_add(cost.of(kind)),
        }
    }
    total
}

/// Bytes das imagens dos anexos como vão no pedido (data URL).
pub fn wire_bytes(list: &[Attachment]) -> usize {
    list.iter()
        .flat_map(|a| &a.frames)
        .map(|f| f.data.len())
        .sum()
}

fn names(list: &[Attachment]) -> String {
    let names: Vec<String> = list.iter().map(|a| clean_name(&a.name)).collect();
    names.join(", ")
}

/// O que o modelo sem visão recebe no lugar de um anexo antigo da conversa.
pub fn unseen_note(list: &[Attachment]) -> String {
    format!("[Anexos que este modelo não vê: {}]", names(list))
}

/// O que vai no lugar de um anexo antigo que não coube no pedido.
pub fn left_out_note(list: &[Attachment]) -> String {
    format!(
        "[Anexos antigos que ficaram fora deste pedido: {}]",
        names(list)
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const JPEG: &str = "data:image/jpeg;base64,/9j/4AAQ";

    pub(crate) fn photo(name: &str) -> Attachment {
        Attachment {
            kind: AttachmentKind::Image,
            name: name.into(),
            thumb: JPEG.into(),
            frames: vec![Frame {
                data: JPEG.into(),
                at_ms: None,
            }],
        }
    }

    #[test]
    fn a_photo_is_checked_stored_and_sent_back_the_same() {
        let stored = check(&[photo(r"C:\fotos\gato.jpg")]).unwrap();
        assert_eq!(stored[0].name, "gato.jpg", "sem a pasta");
        assert_eq!(stored[0].frames[0].mime, "image/jpeg");
        let back = from_stored(&stored[0]);
        assert_eq!(back.frames[0].data, JPEG);
        assert_eq!(back.name, "gato.jpg");
        assert_eq!(view_stored(&stored[0]).frames, 1);
    }

    #[test]
    fn anything_that_is_not_an_image_is_refused() {
        let mut bad = photo("x.jpg");
        bad.frames[0].data = "data:text/html;base64,PGI+".into();
        assert!(check(&[bad]).unwrap_err().contains("x.jpg"));

        let mut bad = photo("x.jpg");
        bad.frames[0].data = "data:image/png;base64,!!!".into();
        assert!(check(&[bad]).is_err());

        let mut bad = photo("x.jpg");
        bad.thumb = "https://exemplo.com/x.jpg".into();
        assert!(check(&[bad]).is_err());

        // uma foto tem um quadro só
        let mut two = photo("x.jpg");
        two.frames.push(two.frames[0].clone());
        assert!(check(&[two]).is_err());

        let many: Vec<_> = (0..=MAX_ATTACHMENTS)
            .map(|i| photo(&format!("{i}.jpg")))
            .collect();
        assert!(check(&many).unwrap_err().contains("até"));
    }

    #[test]
    fn a_video_goes_as_a_caption_and_its_frames() {
        let video = Attachment {
            kind: AttachmentKind::Video,
            name: "praia.mp4".into(),
            thumb: JPEG.into(),
            frames: [2_500, 65_000]
                .into_iter()
                .map(|ms| Frame {
                    data: JPEG.into(),
                    at_ms: Some(ms),
                })
                .collect(),
        };
        assert_eq!(
            check(std::slice::from_ref(&video)).unwrap()[0].frames[1].at_ms,
            Some(65_000)
        );
        let sent = parts(&[photo("gato.jpg"), video]);
        assert_eq!(sent[0], ContentPart::Text("Imagem \"gato.jpg\":".into()));
        assert_eq!(sent[1], ContentPart::Image(JPEG.into()));
        assert_eq!(
            sent[2],
            ContentPart::Text("Vídeo \"praia.mp4\": 2 quadros em ordem, de 0:02 a 1:05.".into())
        );
        assert_eq!(sent.len(), 5);
    }

    #[test]
    fn an_image_costs_what_the_model_measured() {
        let video = Attachment {
            kind: AttachmentKind::Video,
            name: "praia.mp4".into(),
            thumb: JPEG.into(),
            frames: vec![
                Frame {
                    data: JPEG.into(),
                    at_ms: Some(0),
                };
                4
            ],
        };
        let list = [photo("gato.jpg"), video];
        let qwen = ImageCost::for_model("qwen4-35b-a3b-iq3xxs-512k");
        let gemma = ImageCost::for_model("gemma4-12b-qat-ud-q4xl-256k");
        assert_eq!(qwen, ImageCost::WORST);
        assert_eq!(image_tokens(&list, qwen), 1800 + 4 * 360);
        assert_eq!(image_tokens(&list, gemma), 300 + 4 * 160);
        // um modelo sem medida fica com o pior caso
        assert_eq!(ImageCost::for_model("outro-modelo"), ImageCost::WORST);
        // as partes montadas custam o mesmo que os anexos
        let sent = parts(&list);
        assert_eq!(part_image_tokens(&sent, qwen), image_tokens(&list, qwen));
        assert_eq!(part_image_tokens(&sent, gemma), image_tokens(&list, gemma));
    }

    #[test]
    fn names_lose_folders_and_control_characters() {
        assert_eq!(clean_name("pasta/sub\\foto\u{0007}.png"), "foto.png");
        assert_eq!(clean_name("  "), "anexo");
        assert_eq!(clean_name(&"a".repeat(500)).chars().count(), MAX_NAME_CHARS);
    }
}
