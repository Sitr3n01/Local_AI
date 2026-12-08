//! O banco de memória pessoal.

use std::path::Path;
use std::str::FromStr;
use std::sync::{Mutex, MutexGuard};

use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::Error;
use crate::schema::{MIGRATIONS, VERSION};

/// Máximo de resultados de uma busca.
pub const MAX_LIMIT: usize = 20;
/// Máximo de caracteres do corpo de uma memória na API de leitura.
pub const MAX_BODY_CHARS: usize = 8000;

const DEFAULT_LIMIT: usize = 5;
const SNIPPET_CHARS: usize = 240;
const MAX_QUERY_CHARS: usize = 200;
const MAX_QUERY_TERMS: usize = 16;
const MAX_PROFILE_ENTRIES: usize = 200;
const MAX_PROFILE_VALUE_CHARS: usize = 2000;
const MAX_PROJECTS: usize = 100;
const MAX_SUMMARY_CHARS: usize = 1000;
const MAX_AUDIT_FIELD_CHARS: usize = 500;

/// O que um agente pode pedir para ler.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Quem você é (pares chave/valor).
    Profile,
    /// Lista e resumo dos projetos.
    Projects,
    /// Notas de memória.
    Memories,
}

impl Scope {
    /// Nome estável, usado no protocolo e na auditoria.
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::Profile => "profile",
            Scope::Projects => "projects",
            Scope::Memories => "memories",
        }
    }
}

impl FromStr for Scope {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        match s {
            "profile" => Ok(Scope::Profile),
            "projects" => Ok(Scope::Projects),
            "memories" => Ok(Scope::Memories),
            other => Err(Error::BadScope(other.to_owned())),
        }
    }
}

/// Um fato do perfil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileEntry {
    /// Chave (por exemplo `nome`).
    pub key: String,
    /// Valor.
    pub value: String,
}

/// Um projeto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Identificador.
    pub id: i64,
    /// Nome.
    pub name: String,
    /// Resumo.
    pub summary: String,
    /// Última alteração (UTC, ISO 8601).
    pub updated_at: String,
}

/// Uma nota de memória.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Memory {
    /// Identificador.
    pub id: i64,
    /// Projeto a que pertence, se houver.
    pub project_id: Option<i64>,
    /// Título.
    pub title: String,
    /// Texto.
    pub body: String,
    /// Etiquetas, separadas por espaço.
    pub tags: String,
    /// Criação (UTC, ISO 8601).
    pub created_at: String,
    /// Última alteração (UTC, ISO 8601).
    pub updated_at: String,
}

/// Dados para criar ou substituir uma memória.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewMemory {
    /// Projeto a que pertence, se houver.
    pub project_id: Option<i64>,
    /// Título.
    pub title: String,
    /// Texto.
    pub body: String,
    /// Etiquetas, separadas por espaço.
    pub tags: String,
}

/// Um resultado de busca, sempre curto.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchHit {
    /// De onde veio.
    pub scope: Scope,
    /// Identificador (`None` para o perfil, que usa a chave como título).
    pub id: Option<i64>,
    /// Título, nome do projeto ou chave do perfil.
    pub title: String,
    /// Trecho inicial do texto.
    pub snippet: String,
}

/// Registro de auditoria a gravar.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditEntry {
    /// Sessão do motor.
    pub session_id: String,
    /// Quem pediu (motor/modelo).
    pub subject: String,
    /// Escopo pedido (texto livre, pois pedidos inválidos também são auditados).
    pub scope: String,
    /// Ferramenta ou ação pedida.
    pub action: String,
    /// Consulta ou identificador pedido.
    pub query: String,
    /// Identificadores devolvidos, se conhecidos.
    pub result_ids: String,
    /// Decisão tomada.
    pub decision: String,
}

/// Registro de auditoria lido do banco.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditRow {
    /// Identificador.
    pub id: i64,
    /// Momento (UTC, ISO 8601).
    pub at: String,
    /// Sessão do motor.
    pub session_id: String,
    /// Quem pediu.
    pub subject: String,
    /// Escopo.
    pub scope: String,
    /// Ação.
    pub action: String,
    /// Consulta.
    pub query: String,
    /// Identificadores devolvidos.
    pub result_ids: String,
    /// Decisão.
    pub decision: String,
}

/// O banco de memória pessoal (SQLite + FTS5).
///
/// O app abre com [`MemoryStore::open`] e é o único que escreve. A ponte usa
/// [`MemoryStore::open_read_only`]. Pode ser compartilhado entre tarefas (`Arc`).
#[derive(Debug)]
pub struct MemoryStore {
    conn: Mutex<Connection>,
}

impl MemoryStore {
    /// Abre (criando se preciso) para leitura e escrita, aplica as migrações e liga o modo WAL.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let conn = Connection::open(path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepare(conn)
    }

    /// Abre um banco só em memória (testes).
    pub fn open_in_memory() -> Result<Self, Error> {
        Self::prepare(Connection::open_in_memory()?)
    }

    /// Abre somente para leitura. Falha se o app ainda não preparou o banco.
    pub fn open_read_only(path: impl AsRef<Path>) -> Result<Self, Error> {
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.pragma_update(None, "query_only", true)?;
        let found = user_version(&conn)?;
        if found != VERSION {
            return Err(Error::NotReady {
                found,
                expected: VERSION,
            });
        }
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn prepare(mut conn: Connection) -> Result<Self, Error> {
        conn.pragma_update(None, "foreign_keys", true)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        migrate(&mut conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Versão do esquema gravada no banco.
    pub fn schema_version(&self) -> Result<u32, Error> {
        user_version(&self.conn())
    }

    // ---- escrita (só o app) ----

    /// Cria ou substitui um fato do perfil.
    pub fn set_profile(&self, key: &str, value: &str) -> Result<(), Error> {
        self.conn().execute(
            "INSERT INTO profile(key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value = ?2,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now')",
            params![key, value],
        )?;
        Ok(())
    }

    /// Remove um fato do perfil. Devolve se existia.
    pub fn delete_profile(&self, key: &str) -> Result<bool, Error> {
        let n = self
            .conn()
            .execute("DELETE FROM profile WHERE key = ?1", [key])?;
        Ok(n > 0)
    }

    /// Cria um projeto e devolve o id.
    pub fn add_project(&self, name: &str, summary: &str) -> Result<i64, Error> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO projects(name, summary) VALUES (?1, ?2)",
            params![name, summary],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Altera um projeto. Devolve se existia.
    pub fn update_project(&self, id: i64, name: &str, summary: &str) -> Result<bool, Error> {
        let n = self.conn().execute(
            "UPDATE projects SET name = ?2, summary = ?3,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            params![id, name, summary],
        )?;
        Ok(n > 0)
    }

    /// Remove um projeto (as memórias dele ficam sem projeto). Devolve se existia.
    pub fn delete_project(&self, id: i64) -> Result<bool, Error> {
        let n = self
            .conn()
            .execute("DELETE FROM projects WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    /// Cria uma memória e devolve o id.
    pub fn add_memory(&self, m: &NewMemory) -> Result<i64, Error> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO memories(project_id, title, body, tags) VALUES (?1, ?2, ?3, ?4)",
            params![m.project_id, m.title, m.body, m.tags],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Substitui o conteúdo de uma memória. Devolve se existia.
    pub fn update_memory(&self, id: i64, m: &NewMemory) -> Result<bool, Error> {
        let n = self.conn().execute(
            "UPDATE memories SET project_id = ?2, title = ?3, body = ?4, tags = ?5,
             updated_at = strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id = ?1",
            params![id, m.project_id, m.title, m.body, m.tags],
        )?;
        Ok(n > 0)
    }

    /// Remove uma memória. Devolve se existia.
    pub fn delete_memory(&self, id: i64) -> Result<bool, Error> {
        let n = self
            .conn()
            .execute("DELETE FROM memories WHERE id = ?1", [id])?;
        Ok(n > 0)
    }

    /// Lê uma memória inteira, sem o limite de tamanho (para o editor do app).
    pub fn memory_full(&self, id: i64) -> Result<Option<Memory>, Error> {
        read_memory(&self.conn(), id, usize::MAX)
    }

    /// As memórias mais recentes primeiro, com o corpo inteiro (para a lista do app; a ponte
    /// usa a busca e [`MemoryStore::get_memory`], que cortam o texto). `limit` máximo 1000.
    pub fn list_memories(&self, limit: usize) -> Result<Vec<Memory>, Error> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, title, body, tags, created_at, updated_at
             FROM memories ORDER BY updated_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([limit.min(1000) as i64], |r| {
                Ok(Memory {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    title: r.get(2)?,
                    body: r.get(3)?,
                    tags: r.get(4)?,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Quantas memórias existem.
    pub fn count_memories(&self) -> Result<usize, Error> {
        let n: i64 = self
            .conn()
            .query_row("SELECT COUNT(*) FROM memories", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    /// Grava um registro de auditoria e devolve o id. Campos longos são cortados.
    pub fn audit_log(&self, e: &AuditEntry) -> Result<i64, Error> {
        let cut = |s: &str| truncate(s, MAX_AUDIT_FIELD_CHARS);
        let conn = self.conn();
        conn.execute(
            "INSERT INTO audit(session_id, subject, scope, action, query, result_ids, decision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                cut(&e.session_id),
                cut(&e.subject),
                cut(&e.scope),
                cut(&e.action),
                cut(&e.query),
                cut(&e.result_ids),
                cut(&e.decision)
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Grava os ids entregues na linha de uma leitura permitida. Só o corretor chama (é
    /// `pub(crate)`: a auditoria não tem edição por fora). Escreve uma vez só: devolve `false`
    /// se a linha não existe, não é uma permissão ou já tem ids. Não mexe na decisão.
    pub(crate) fn audit_set_result_ids(&self, id: i64, result_ids: &str) -> Result<bool, Error> {
        let n = self.conn().execute(
            "UPDATE audit SET result_ids = ?2
             WHERE id = ?1 AND result_ids = '' AND decision LIKE 'allow%'",
            params![id, truncate(result_ids, MAX_AUDIT_FIELD_CHARS)],
        )?;
        Ok(n > 0)
    }

    /// Os registros de auditoria mais recentes, do mais novo para o mais antigo.
    pub fn audit_recent(&self, limit: usize) -> Result<Vec<AuditRow>, Error> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, at, session_id, subject, scope, action, query, result_ids, decision
             FROM audit ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([limit as i64], |r| {
                Ok(AuditRow {
                    id: r.get(0)?,
                    at: r.get(1)?,
                    session_id: r.get(2)?,
                    subject: r.get(3)?,
                    scope: r.get(4)?,
                    action: r.get(5)?,
                    query: r.get(6)?,
                    result_ids: r.get(7)?,
                    decision: r.get(8)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // ---- leitura (usada pela ponte; tamanhos limitados) ----

    /// O perfil inteiro (até 200 fatos; valores longos são cortados).
    pub fn profile(&self) -> Result<Vec<ProfileEntry>, Error> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT key, value FROM profile ORDER BY key LIMIT ?1")?;
        let rows = stmt
            .query_map([MAX_PROFILE_ENTRIES as i64], |r| {
                Ok(ProfileEntry {
                    key: r.get(0)?,
                    value: truncate(&r.get::<_, String>(1)?, MAX_PROFILE_VALUE_CHARS),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Os projetos mais recentes primeiro (até 100; resumos longos são cortados).
    pub fn list_projects(&self) -> Result<Vec<Project>, Error> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, summary, updated_at FROM projects
             ORDER BY updated_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map([MAX_PROJECTS as i64], |r| {
                Ok(Project {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    summary: truncate(&r.get::<_, String>(2)?, MAX_SUMMARY_CHARS),
                    updated_at: r.get(3)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    /// Uma memória, com o corpo cortado em [`MAX_BODY_CHARS`].
    pub fn get_memory(&self, id: i64) -> Result<Option<Memory>, Error> {
        read_memory(&self.conn(), id, MAX_BODY_CHARS)
    }

    /// Busca em um escopo. A consulta é escapada (nunca causa erro de sintaxe do FTS),
    /// os termos casam por prefixo e sem diferenciar acentos. `limit` 0 vale 5 e o máximo
    /// é [`MAX_LIMIT`]; consulta sem nenhum termo útil devolve lista vazia.
    pub fn search(&self, scope: Scope, query: &str, limit: usize) -> Result<Vec<SearchHit>, Error> {
        let limit = if limit == 0 {
            DEFAULT_LIMIT
        } else {
            limit.min(MAX_LIMIT)
        };
        match scope {
            Scope::Profile => self.search_profile(query, limit),
            Scope::Projects => self.search_fts(
                "SELECT p.id, p.name, p.summary FROM projects_fts f
                 JOIN projects p ON p.id = f.rowid
                 WHERE projects_fts MATCH ?1 ORDER BY bm25(projects_fts) LIMIT ?2",
                Scope::Projects,
                query,
                limit,
            ),
            Scope::Memories => self.search_fts(
                "SELECT m.id, m.title, m.body FROM memories_fts f
                 JOIN memories m ON m.id = f.rowid
                 WHERE memories_fts MATCH ?1 ORDER BY bm25(memories_fts) LIMIT ?2",
                Scope::Memories,
                query,
                limit,
            ),
        }
    }

    fn search_fts(
        &self,
        sql: &str,
        scope: Scope,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SearchHit>, Error> {
        let Some(fts) = fts_query(query) else {
            return Ok(Vec::new());
        };
        let conn = self.conn();
        let mut stmt = conn.prepare(sql)?;
        let rows = stmt
            .query_map(params![fts, limit as i64], |r| {
                Ok(SearchHit {
                    scope,
                    id: Some(r.get(0)?),
                    title: r.get(1)?,
                    snippet: truncate(&r.get::<_, String>(2)?, SNIPPET_CHARS),
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    fn search_profile(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>, Error> {
        let terms = terms(query);
        if terms.is_empty() {
            return Ok(Vec::new());
        }
        Ok(self
            .profile()?
            .into_iter()
            .filter(|e| {
                let text = format!("{} {}", e.key, e.value).to_lowercase();
                terms.iter().all(|t| text.contains(&t.to_lowercase()))
            })
            .take(limit)
            .map(|e| SearchHit {
                scope: Scope::Profile,
                id: None,
                title: e.key,
                snippet: truncate(&e.value, SNIPPET_CHARS),
            })
            .collect())
    }
}

fn user_version(conn: &Connection) -> Result<u32, Error> {
    Ok(conn.pragma_query_value(None, "user_version", |r| r.get(0))?)
}

/// Aplica as migrações pendentes, cada uma numa transação. É idempotente.
fn migrate(conn: &mut Connection) -> Result<(), Error> {
    let found = user_version(conn)?;
    if found > VERSION {
        return Err(Error::TooNew {
            found,
            supported: VERSION,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as u32 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

fn read_memory(conn: &Connection, id: i64, max_body: usize) -> Result<Option<Memory>, Error> {
    Ok(conn
        .query_row(
            "SELECT id, project_id, title, body, tags, created_at, updated_at
             FROM memories WHERE id = ?1",
            [id],
            |r| {
                Ok(Memory {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    title: r.get(2)?,
                    body: truncate(&r.get::<_, String>(3)?, max_body),
                    tags: r.get(4)?,
                    created_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            },
        )
        .optional()?)
}

/// Termos úteis da consulta: sem aspas nem caracteres de controle (o NUL quebra o FTS), só os que têm letra ou dígito, no máximo 16.
fn terms(query: &str) -> Vec<String> {
    query
        .chars()
        .take(MAX_QUERY_CHARS)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| t.chars().any(char::is_alphanumeric))
        .take(MAX_QUERY_TERMS)
        .collect()
}

/// Monta a consulta FTS5: cada termo entre aspas (literal) com prefixo, todos obrigatórios.
fn fts_query(query: &str) -> Option<String> {
    let terms = terms(query);
    if terms.is_empty() {
        return None;
    }
    Some(
        terms
            .iter()
            .map(|t| format!("\"{t}\"*"))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Corta em `max` caracteres, marcando o corte.
fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        None => s.to_owned(),
        Some((i, _)) => format!("{}… [cortado]", &s[..i]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> MemoryStore {
        MemoryStore::open_in_memory().unwrap()
    }

    fn mem(title: &str, body: &str, tags: &str) -> NewMemory {
        NewMemory {
            project_id: None,
            title: title.into(),
            body: body.into(),
            tags: tags.into(),
        }
    }

    #[test]
    fn migrations_are_idempotent() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        let a = MemoryStore::open(&path).unwrap();
        assert_eq!(a.schema_version().unwrap(), VERSION);
        a.set_profile("nome", "Ana").unwrap();
        drop(a);
        let b = MemoryStore::open(&path).unwrap();
        assert_eq!(b.schema_version().unwrap(), VERSION);
        assert_eq!(b.profile().unwrap().len(), 1);
    }

    #[test]
    fn newer_database_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        let c = Connection::open(&path).unwrap();
        c.pragma_update(None, "user_version", VERSION + 1).unwrap();
        drop(c);
        assert!(matches!(
            MemoryStore::open(&path),
            Err(Error::TooNew { .. })
        ));
    }

    #[test]
    fn wal_mode_is_on() {
        let dir = tempfile::tempdir().unwrap();
        let s = MemoryStore::open(dir.path().join("m.db")).unwrap();
        let mode: String = s
            .conn()
            .pragma_query_value(None, "journal_mode", |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn fts5_finds_memories_and_follows_updates() {
        let s = store();
        let id = s
            .add_memory(&mem("Receita de bolo", "farinha e ovos", "cozinha"))
            .unwrap();
        s.add_memory(&mem("Outra", "nada a ver", "")).unwrap();
        let hits = s.search(Scope::Memories, "farinha", 5).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].id, Some(id));
        assert_eq!(hits[0].title, "Receita de bolo");

        s.update_memory(id, &mem("Receita de bolo", "açúcar", "cozinha"))
            .unwrap();
        assert!(s.search(Scope::Memories, "farinha", 5).unwrap().is_empty());
        assert_eq!(s.search(Scope::Memories, "acucar", 5).unwrap().len(), 1);

        s.delete_memory(id).unwrap();
        assert!(s.search(Scope::Memories, "acucar", 5).unwrap().is_empty());
    }

    #[test]
    fn search_ignores_accents_and_matches_prefix_and_tags() {
        let s = store();
        s.add_memory(&mem(
            "Reunião de planejamento",
            "Decisões sobre ação",
            "trabalho",
        ))
        .unwrap();
        for q in [
            "reuniao", "REUNIÃO", "decisoes", "acao", "plane", "trabalho",
        ] {
            assert_eq!(s.search(Scope::Memories, q, 5).unwrap().len(), 1, "{q}");
        }
        assert!(
            s.search(Scope::Memories, "reuniao inexistente", 5)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn odd_queries_never_fail() {
        let s = store();
        s.add_memory(&mem("C++ e AND OR NOT", "a \"citação\" (x) -y *", ""))
            .unwrap();
        let queries = [
            "\"",
            "\"\"",
            "(",
            ")",
            "*",
            "-",
            "AND",
            "OR",
            "NOT",
            "NEAR(",
            "a OR",
            "title:x",
            "x AND (",
            "'; DROP TABLE memories; --",
            "\\",
            "^",
            "{",
            "...",
            "   ",
            "",
            "ç\u{0}ã",
            "😀",
            "a\"b",
            "col:",
            "- -",
            "NEAR/2",
        ];
        for q in queries {
            for scope in [Scope::Profile, Scope::Projects, Scope::Memories] {
                s.search(scope, q, 5)
                    .unwrap_or_else(|e| panic!("{q:?}: {e}"));
            }
        }
        // operadores viram texto literal
        assert_eq!(s.search(Scope::Memories, "AND", 5).unwrap().len(), 1);
        assert_eq!(s.search(Scope::Memories, "citação", 5).unwrap().len(), 1);
        // a tabela continua lá
        assert!(s.get_memory(1).unwrap().is_some());
    }

    #[test]
    fn search_caps_limit_and_snippet() {
        let s = store();
        for i in 0..30 {
            s.add_memory(&mem(&format!("nota {i}"), &"palavra ".repeat(200), ""))
                .unwrap();
        }
        let hits = s.search(Scope::Memories, "palavra", 1000).unwrap();
        assert_eq!(hits.len(), MAX_LIMIT);
        assert!(hits[0].snippet.chars().count() < SNIPPET_CHARS + 20);
        assert_eq!(
            s.search(Scope::Memories, "palavra", 0).unwrap().len(),
            DEFAULT_LIMIT
        );
        assert_eq!(s.search(Scope::Memories, "palavra", 3).unwrap().len(), 3);
    }

    #[test]
    fn get_memory_caps_body_but_full_does_not() {
        let s = store();
        let id = s
            .add_memory(&mem("grande", &"é".repeat(MAX_BODY_CHARS + 50), ""))
            .unwrap();
        let capped = s.get_memory(id).unwrap().unwrap();
        assert!(capped.body.ends_with("[cortado]"));
        assert_eq!(
            s.memory_full(id).unwrap().unwrap().body.chars().count(),
            MAX_BODY_CHARS + 50
        );
        assert!(s.get_memory(9999).unwrap().is_none());
    }

    #[test]
    fn projects_and_profile_work() {
        let s = store();
        s.set_profile("nome", "Ana Lúcia").unwrap();
        s.set_profile("nome", "Ana").unwrap();
        s.set_profile("cidade", "Recife").unwrap();
        let profile = s.profile().unwrap();
        assert_eq!(profile.len(), 2);
        assert_eq!(profile[0].key, "cidade");
        assert_eq!(profile[1].value, "Ana");
        assert_eq!(
            s.search(Scope::Profile, "recife", 5).unwrap()[0].title,
            "cidade"
        );
        assert!(s.delete_profile("cidade").unwrap());
        assert!(!s.delete_profile("cidade").unwrap());

        let p = s.add_project("Casa nova", "reforma da cozinha").unwrap();
        assert_eq!(
            s.search(Scope::Projects, "cozinha", 5).unwrap()[0].id,
            Some(p)
        );
        s.update_project(p, "Casa nova", "pintura").unwrap();
        assert!(s.search(Scope::Projects, "cozinha", 5).unwrap().is_empty());
        let m = s
            .add_memory(&NewMemory {
                project_id: Some(p),
                ..mem("t", "b", "")
            })
            .unwrap();
        assert_eq!(s.list_projects().unwrap().len(), 1);
        s.delete_project(p).unwrap();
        assert_eq!(s.get_memory(m).unwrap().unwrap().project_id, None);
        assert!(s.list_projects().unwrap().is_empty());
    }

    #[test]
    fn list_memories_is_newest_first_whole_and_counted() {
        let s = store();
        assert!(s.list_memories(10).unwrap().is_empty());
        assert_eq!(s.count_memories().unwrap(), 0);
        let long = "é".repeat(MAX_BODY_CHARS + 10);
        let a = s.add_memory(&mem("a", &long, "x")).unwrap();
        let b = s.add_memory(&mem("b", "corpo", "")).unwrap();
        let all = s.list_memories(10).unwrap();
        assert_eq!(all.iter().map(|m| m.id).collect::<Vec<_>>(), [b, a]);
        assert_eq!(
            all[1].body.chars().count(),
            MAX_BODY_CHARS + 10,
            "sem corte"
        );
        assert_eq!(s.list_memories(1).unwrap().len(), 1);
        assert_eq!(s.count_memories().unwrap(), 2);
    }

    #[test]
    fn foreign_key_is_enforced() {
        let s = store();
        let bad = NewMemory {
            project_id: Some(42),
            ..mem("t", "b", "")
        };
        assert!(s.add_memory(&bad).is_err());
    }

    #[test]
    fn read_only_handle_cannot_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        let rw = MemoryStore::open(&path).unwrap();
        rw.set_profile("nome", "Ana").unwrap();
        let id = rw.add_memory(&mem("t", "corpo", "")).unwrap();

        let ro = MemoryStore::open_read_only(&path).unwrap();
        assert_eq!(ro.profile().unwrap().len(), 1);
        assert_eq!(ro.search(Scope::Memories, "corpo", 5).unwrap().len(), 1);
        assert!(ro.set_profile("x", "y").is_err());
        assert!(ro.add_memory(&mem("a", "b", "")).is_err());
        assert!(ro.delete_memory(id).is_err());
        assert!(ro.audit_log(&AuditEntry::default()).is_err());
        // o que o escritor grava depois aparece para o leitor
        rw.set_profile("cidade", "Recife").unwrap();
        assert_eq!(ro.profile().unwrap().len(), 2);
    }

    #[test]
    fn read_only_open_works_after_writer_closed_and_rejects_unprepared() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("m.db");
        drop(MemoryStore::open(&path).unwrap());
        assert!(MemoryStore::open_read_only(&path).is_ok());

        let empty = dir.path().join("vazio.db");
        drop(Connection::open(&empty).unwrap());
        assert!(matches!(
            MemoryStore::open_read_only(&empty),
            Err(Error::NotReady { .. })
        ));
        assert!(MemoryStore::open_read_only(dir.path().join("nao-existe.db")).is_err());
    }

    #[test]
    fn audit_roundtrip_and_truncation() {
        let s = store();
        let id = s
            .audit_log(&AuditEntry {
                session_id: "s1".into(),
                subject: "opencode/qwen".into(),
                scope: "memories".into(),
                action: "memoria_buscar".into(),
                query: "x".repeat(2000),
                result_ids: String::new(),
                decision: "allow_once".into(),
            })
            .unwrap();
        let rows = s.audit_recent(10).unwrap();
        assert_eq!(rows[0].id, id);
        assert_eq!(rows[0].session_id, "s1");
        assert!(rows[0].query.chars().count() < 600);
        assert!(rows[0].at.ends_with('Z'));
    }

    #[test]
    fn audit_result_ids_are_written_once_and_only_for_allowed_rows() {
        let s = store();
        let log = |decision: &str| {
            s.audit_log(&AuditEntry {
                session_id: "s1".into(),
                decision: decision.into(),
                ..AuditEntry::default()
            })
            .unwrap()
        };
        let allowed = log("allow_once");
        let denied = log("deny");
        assert!(s.audit_set_result_ids(allowed, "1,2").unwrap());
        assert!(!s.audit_set_result_ids(allowed, "3").unwrap(), "só uma vez");
        assert!(
            !s.audit_set_result_ids(denied, "1").unwrap(),
            "negada não recebe"
        );
        assert!(!s.audit_set_result_ids(9999, "1").unwrap());
        let rows = s.audit_recent(10).unwrap();
        assert_eq!(rows[1].result_ids, "1,2");
        assert_eq!(rows[1].decision, "allow_once");
        assert_eq!(rows[0].result_ids, "");
    }

    #[test]
    fn scope_roundtrip() {
        for s in [Scope::Profile, Scope::Projects, Scope::Memories] {
            assert_eq!(s.as_str().parse::<Scope>().unwrap(), s);
        }
        assert!("outro".parse::<Scope>().is_err());
    }
}
