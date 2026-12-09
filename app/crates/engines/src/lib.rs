//! Motores de agente do Local AI.
//!
//! Hoje: o executor ACP genérico ([`acp`]) e o lançador do OpenCode ([`opencode`]).
//! Claude (`claude-agent-acp`), e Codex (`codex-acp`) entram pelo mesmo executor.

pub mod acp;
pub mod catalog;
pub mod claude_user;
pub mod codex_catalog;
pub mod launch;
pub mod opencode;
pub mod permission;
pub mod session;

pub use acp::{
    AcpCommand, EngineEvent, EventSink, PermissionPolicy, PermissionRecord, RunReport,
    probe_initialize, run_single_prompt,
};
pub use catalog::{EngineKind, launch_command, missing_engine};
pub use claude_user::{ClaudeUserConfig, ImportReport};
pub use launch::{
    CLIENT_HEADER, CLIENT_LABEL, ModelEndpoint, isolated_command, isolated_command_for,
    isolated_command_with,
};
pub use permission::{PermissionMode, is_edit_kind};
pub use session::{
    AgentSession, McpStdioServer, ModeUnavailable, PermissionChoice, PermissionDecider,
    PermissionOptionInfo, PermissionPrompt, SessionConfig,
};
