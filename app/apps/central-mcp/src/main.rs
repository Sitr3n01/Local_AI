//! Ponte MCP (stdio) da memória pessoal do Local AI. Veja o `README.md` desta pasta.
//!
//! O stdout carrega só quadros MCP; avisos e erros vão para o stderr.

mod config;
mod server;

use std::process::ExitCode;
use std::sync::Arc;

use memory::MemoryStore;
use rmcp::{ServiceExt, transport::stdio};

use config::Config;
use server::Central;

#[tokio::main]
async fn main() -> ExitCode {
    let cfg = match Config::from_env() {
        Ok(c) => Arc::new(c),
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    let store = match MemoryStore::open_read_only(&cfg.db) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            eprintln!("central-mcp: não foi possível abrir o banco de memória: {e}");
            return ExitCode::from(2);
        }
    };
    let service = match Central::new(cfg, store).serve(stdio()).await {
        Ok(s) => s,
        Err(e) => {
            eprintln!("central-mcp: falha ao iniciar o servidor MCP: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = service.waiting().await {
        eprintln!("central-mcp: servidor encerrado com erro: {e}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
