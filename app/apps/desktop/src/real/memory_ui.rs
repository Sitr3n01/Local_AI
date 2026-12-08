//! A tela de memória: o app é o único que escreve no banco (perfil, projetos e memórias) e lê a
//! auditoria. A ponte MCP continua só leitura, por outro caminho.
//!
//! A auditoria só tem leitura aqui: não existe função que a edite ou apague.

use std::sync::Arc;

use memory::{AuditRow, Memory, MemoryStore, NewMemory, Project};

use super::Inner;
use crate::backend::{
    AuditItem, MemoryDraft, MemoryNote, ProfileFact, ProjectDraft, ProjectNote, audit_limit,
    limits, split_result_ids,
};

const UNAVAILABLE: &str = "A memória pessoal não está disponível. Veja o aviso de inicialização.";
const MEMORY_GONE: &str = "Esta memória não existe mais.";
const PROJECT_GONE: &str = "Este projeto não existe mais.";

fn db_error(e: memory::Error) -> String {
    format!("Não foi possível usar a memória pessoal: {e}")
}

fn note(m: Memory) -> MemoryNote {
    MemoryNote {
        id: m.id,
        project_id: m.project_id,
        title: m.title,
        body: m.body,
        tags: m.tags,
        created_at: m.created_at,
        updated_at: m.updated_at,
    }
}

fn project_note(p: Project) -> ProjectNote {
    ProjectNote {
        id: p.id,
        name: p.name,
        summary: p.summary,
        updated_at: p.updated_at,
    }
}

fn audit_item(r: AuditRow) -> AuditItem {
    AuditItem {
        id: r.id,
        at: r.at,
        subject: r.subject,
        scope: r.scope,
        action: r.action,
        query: r.query,
        result_ids: split_result_ids(&r.result_ids),
        decision: r.decision,
    }
}

impl Inner {
    fn memory_store(&self) -> Result<Arc<MemoryStore>, String> {
        self.memory.clone().ok_or_else(|| UNAVAILABLE.to_owned())
    }

    /// Roda o acesso ao banco (síncrono) fora das tarefas assíncronas.
    async fn with_store<T: Send + 'static>(
        &self,
        work: impl FnOnce(&MemoryStore) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let store = self.memory_store()?;
        tokio::task::spawn_blocking(move || work(&store))
            .await
            .map_err(|_| "A consulta à memória foi interrompida.".to_owned())?
    }

    pub(super) async fn memory_notes(&self) -> Result<Vec<MemoryNote>, String> {
        self.with_store(|s| {
            let all = s.list_memories(limits::MEMORIES).map_err(db_error)?;
            Ok(all.into_iter().map(note).collect())
        })
        .await
    }

    pub(super) async fn memory_write(&self, draft: MemoryDraft) -> Result<MemoryNote, String> {
        let draft = draft.checked()?;
        self.with_store(move |s| {
            if let Some(project) = draft.project_id
                && !s
                    .list_projects()
                    .map_err(db_error)?
                    .iter()
                    .any(|p| p.id == project)
            {
                return Err(PROJECT_GONE.to_owned());
            }
            let new = NewMemory {
                project_id: draft.project_id,
                title: draft.title,
                body: draft.body,
                tags: draft.tags,
            };
            let id = match draft.id {
                Some(id) => {
                    if !s.update_memory(id, &new).map_err(db_error)? {
                        return Err(MEMORY_GONE.to_owned());
                    }
                    id
                }
                None => {
                    if s.count_memories().map_err(db_error)? >= limits::MEMORIES {
                        return Err(format!(
                            "Você já guardou {} memórias. Apague alguma antes de criar outra.",
                            limits::MEMORIES
                        ));
                    }
                    s.add_memory(&new).map_err(db_error)?
                }
            };
            s.memory_full(id)
                .map_err(db_error)?
                .map(note)
                .ok_or_else(|| MEMORY_GONE.to_owned())
        })
        .await
    }

    pub(super) async fn memory_remove(&self, id: i64) -> Result<(), String> {
        self.with_store(move |s| s.delete_memory(id).map(|_| ()).map_err(db_error))
            .await
    }

    pub(super) async fn project_notes(&self) -> Result<Vec<ProjectNote>, String> {
        self.with_store(|s| {
            let all = s.list_projects().map_err(db_error)?;
            Ok(all.into_iter().map(project_note).collect())
        })
        .await
    }

    pub(super) async fn project_write(&self, draft: ProjectDraft) -> Result<ProjectNote, String> {
        let draft = draft.checked()?;
        self.with_store(move |s| {
            let id = match draft.id {
                Some(id) => {
                    if !s
                        .update_project(id, &draft.name, &draft.summary)
                        .map_err(db_error)?
                    {
                        return Err(PROJECT_GONE.to_owned());
                    }
                    id
                }
                None => {
                    if s.list_projects().map_err(db_error)?.len() >= limits::PROJECTS {
                        return Err(format!(
                            "Você já tem {} projetos. Apague algum antes de criar outro.",
                            limits::PROJECTS
                        ));
                    }
                    s.add_project(&draft.name, &draft.summary)
                        .map_err(db_error)?
                }
            };
            s.list_projects()
                .map_err(db_error)?
                .into_iter()
                .find(|p| p.id == id)
                .map(project_note)
                .ok_or_else(|| PROJECT_GONE.to_owned())
        })
        .await
    }

    /// Erro "Este projeto não existe mais." se o projeto não está na memória.
    pub(super) async fn project_check(&self, id: i64) -> Result<(), String> {
        self.with_store(move |s| {
            let found = s
                .list_projects()
                .map_err(db_error)?
                .iter()
                .any(|p| p.id == id);
            if found {
                Ok(())
            } else {
                Err(PROJECT_GONE.to_owned())
            }
        })
        .await
    }

    pub(super) async fn project_remove(&self, id: i64) -> Result<(), String> {
        self.with_store(move |s| s.delete_project(id).map(|_| ()).map_err(db_error))
            .await
    }

    pub(super) async fn profile_facts(&self) -> Result<Vec<ProfileFact>, String> {
        self.with_store(|s| {
            let all = s.profile().map_err(db_error)?;
            Ok(all
                .into_iter()
                .map(|e| ProfileFact {
                    key: e.key,
                    value: e.value,
                })
                .collect())
        })
        .await
    }

    pub(super) async fn profile_write(&self, fact: ProfileFact) -> Result<ProfileFact, String> {
        let fact = fact.checked()?;
        self.with_store(move |s| {
            let known = s.profile().map_err(db_error)?;
            if known.len() >= limits::PROFILE_ENTRIES && !known.iter().any(|e| e.key == fact.key) {
                return Err(format!(
                    "O perfil já tem {} fatos. Apague algum antes de criar outro.",
                    limits::PROFILE_ENTRIES
                ));
            }
            s.set_profile(&fact.key, &fact.value).map_err(db_error)?;
            Ok(fact)
        })
        .await
    }

    pub(super) async fn profile_remove(&self, key: String) -> Result<(), String> {
        self.with_store(move |s| s.delete_profile(key.trim()).map(|_| ()).map_err(db_error))
            .await
    }

    pub(super) async fn audit_rows(&self, limit: Option<usize>) -> Result<Vec<AuditItem>, String> {
        let limit = audit_limit(limit);
        self.with_store(move |s| {
            let rows = s.audit_recent(limit).map_err(db_error)?;
            Ok(rows.into_iter().map(audit_item).collect())
        })
        .await
    }
}
