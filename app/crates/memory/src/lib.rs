//! Memória pessoal do Local AI: banco SQLite com busca FTS5, auditoria e o corretor de concessões.
//!
//! - [`MemoryStore`]: o banco. O app é o único que escreve; a ponte MCP abre só para leitura.
//! - [`broker`] (só Windows): pipe nomeado, só do usuário atual, em que a ponte pede ao app cada leitura.

#[cfg(windows)]
pub mod broker;
mod error;
#[cfg(windows)]
mod pipe_security;
mod schema;
mod store;

pub use error::Error;
pub use store::{
    AuditEntry, AuditRow, MAX_BODY_CHARS, MAX_LIMIT, Memory, MemoryStore, NewMemory, ProfileEntry,
    Project, Scope, SearchHit,
};
