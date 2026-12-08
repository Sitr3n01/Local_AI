//! Parser incremental de Server-Sent Events.
//!
//! Aceita fim de linha `\n`, `\r\n` e `\r`, linhas de comentário (`:`), campos `data`
//! em várias linhas (juntados com `\n`) e cortes em qualquer byte entre pedaços.

/// Acumula bytes e devolve o campo `data` de cada evento completo.
#[derive(Debug, Default)]
pub struct SseParser {
    buf: Vec<u8>,
    data: Vec<String>,
}

impl SseParser {
    /// Cria um parser vazio.
    pub fn new() -> Self {
        Self::default()
    }

    /// Alimenta o parser; devolve os eventos que ficaram completos (linha em branco).
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        let mut start = 0;
        while let Some((end, next)) = next_line(&self.buf, start) {
            let line = String::from_utf8_lossy(&self.buf[start..end]).into_owned();
            start = next;
            if let Some(event) = self.line(&line) {
                out.push(event);
            }
        }
        self.buf.drain(..start);
        out
    }

    /// Fim do fluxo: processa o que sobrou e entrega um evento sem linha em branco final.
    pub fn finish(&mut self) -> Option<String> {
        let rest = std::mem::take(&mut self.buf);
        if !rest.is_empty() {
            let line = String::from_utf8_lossy(&rest).into_owned();
            if let Some(event) = self.line(&line) {
                return Some(event);
            }
        }
        self.line("")
    }

    fn line(&mut self, line: &str) -> Option<String> {
        if line.is_empty() {
            return if self.data.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut self.data).join("\n"))
            };
        }
        if line.starts_with(':') {
            return None;
        }
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        if field == "data" {
            self.data
                .push(value.strip_prefix(' ').unwrap_or(value).to_owned());
        }
        None
    }
}

/// Acha o fim da próxima linha: (fim do texto, início da seguinte).
/// Um `\r` no último byte espera o próximo pedaço, pois pode ser o início de `\r\n`.
fn next_line(buf: &[u8], from: usize) -> Option<(usize, usize)> {
    let i = from + buf[from..].iter().position(|&b| b == b'\n' || b == b'\r')?;
    if buf[i] == b'\n' {
        return Some((i, i + 1));
    }
    match buf.get(i + 1) {
        Some(b'\n') => Some((i, i + 2)),
        Some(_) => Some((i, i + 1)),
        None => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(chunks: &[&[u8]]) -> Vec<String> {
        let mut p = SseParser::new();
        let mut out: Vec<String> = chunks.iter().flat_map(|c| p.push(c)).collect();
        out.extend(p.finish());
        out
    }

    #[test]
    fn evento_simples() {
        assert_eq!(all(&[b"data: oi\n\n"]), ["oi"]);
    }

    #[test]
    fn varias_linhas_de_data() {
        assert_eq!(all(&[b"data: a\ndata: b\n\n"]), ["a\nb"]);
    }

    #[test]
    fn crlf_e_cr() {
        assert_eq!(all(&[b"data: a\r\n\r\ndata: b\r\r"]), ["a", "b"]);
    }

    #[test]
    fn cr_no_fim_do_pedaco_espera_o_lf() {
        assert_eq!(all(&[b"data: a\r", b"\n\r", b"\n"]), ["a"]);
    }

    #[test]
    fn comentarios_e_keepalive_sao_ignorados() {
        assert_eq!(all(&[b": keepalive\n\ndata: x\n\n: outro\n\n"]), ["x"]);
    }

    #[test]
    fn corte_no_meio_de_linha_e_de_utf8() {
        let bytes = "data: olá\n\n".as_bytes();
        let (a, b) = bytes.split_at(8); // corta dentro do "á"
        assert_eq!(all(&[a, b]), ["olá"]);
    }

    #[test]
    fn campo_sem_espaco_e_outros_campos() {
        assert_eq!(all(&[b"event: x\nid: 1\ndata:y\n\n"]), ["y"]);
    }

    #[test]
    fn done_literal() {
        assert_eq!(all(&[b"data: [DONE]\n\n"]), ["[DONE]"]);
    }

    #[test]
    fn evento_final_sem_linha_em_branco() {
        assert_eq!(all(&[b"data: fim"]), ["fim"]);
    }

    #[test]
    fn data_vazio_conta_como_evento() {
        assert_eq!(all(&[b"data:\n\n"]), [""]);
    }
}
