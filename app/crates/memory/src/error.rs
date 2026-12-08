/// Erros da memória pessoal.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Falha do SQLite.
    #[error("erro no banco de memória: {0}")]
    Db(#[from] rusqlite::Error),
    /// O banco foi criado por uma versão mais nova do app.
    #[error("o banco de memória é de uma versão mais nova (v{found}, suportada até v{supported})")]
    TooNew {
        /// Versão encontrada no arquivo.
        found: u32,
        /// Maior versão que este programa entende.
        supported: u32,
    },
    /// Leitura aberta sobre um banco que o app ainda não preparou.
    #[error("o banco de memória ainda não foi preparado pelo app (v{found}, esperada v{expected})")]
    NotReady {
        /// Versão encontrada no arquivo.
        found: u32,
        /// Versão esperada.
        expected: u32,
    },
    /// Escopo desconhecido.
    #[error("escopo desconhecido: {0}")]
    BadScope(String),
}
