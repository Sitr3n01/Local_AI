//! Controle do servidor local pelo app: as mesmas ações da bandeja do servidor (`cia-tray`).
//!
//! - **Carregar, trocar e descarregar** um modelo vão pelo canal de administração do edge, um
//!   named pipe que o Windows protege pelo usuário (`\\.\pipe\cia-local-ai-admin-<ambiente>`).
//!   Nenhuma credencial trafega. Antes de mandar qualquer coisa, o app confere que do outro lado
//!   está o `cia-edge.exe` da instalação; se não for ele, nada é enviado.
//! - **Iniciar e encerrar** rodam as tarefas agendadas da instalação (roteador e edge), como a
//!   bandeja faz.
//! - **Claude Desktop** (a conta oficial ou o gateway local) abre pelo próprio `cia-tray.exe`, que
//!   já sabe preparar a instância local. O app não escreve nada da configuração do Claude.
//!
//! O edge valida cada mudança de novo; o app só evita pedir o que já se sabe que vai falhar.

use std::path::{Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

/// Prazo de uma operação de modelo: carregar um modelo grande leva minutos. É o da bandeja
/// (`operation_timeout_seconds`), com folga.
pub const MODEL_OPERATION_TIMEOUT: Duration = Duration::from_secs(200);
/// Prazo para iniciar ou encerrar as tarefas agendadas.
const TASK_TIMEOUT: Duration = Duration::from_secs(60);
/// Abrir o Claude Local pode carregar um modelo antes (a checagem do Claude Desktop pede um).
const CLAUDE_TIMEOUT: Duration = Duration::from_secs(240);
/// O retrato da bandeja (`--diagnose`) responde em segundos.
const DIAGNOSE_TIMEOUT: Duration = Duration::from_secs(20);

/// Uma ação pedida pela interface.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ServerAction {
    /// Carrega um modelo com nenhum na memória.
    Load { model: String },
    /// Troca o modelo carregado por outro.
    Switch { model: String },
    /// Tira o modelo da memória.
    Unload { model: String },
    /// Sobe o roteador e o edge.
    Start,
    /// Encerra o edge e o roteador.
    Stop,
    /// Abre o Claude Desktop da conta Anthropic.
    ClaudeOfficial,
    /// Abre o Claude Desktop que usa este servidor (gateway local).
    ClaudeLocal,
}

impl ServerAction {
    /// A ação tira a vaga de inferência de quem estiver usando: não roda com o app respondendo.
    pub fn interrupts_inference(&self) -> bool {
        matches!(
            self,
            Self::Load { .. } | Self::Switch { .. } | Self::Unload { .. } | Self::Stop
        )
    }

    /// A ação mexe no Claude Desktop.
    pub fn is_claude(&self) -> bool {
        matches!(self, Self::ClaudeOfficial | Self::ClaudeLocal)
    }
}

/// O Claude Desktop como a bandeja o vê.
#[derive(Clone, Debug, Default, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeView {
    /// A bandeja respondeu: a instalação tem o `cia-tray.exe`.
    pub known: bool,
    /// O Claude Desktop está instalado.
    pub available: bool,
    /// O gateway local responde e o Claude Local pode abrir.
    pub gateway_ok: bool,
    /// O motivo, quando algo falta.
    pub detail: Option<String>,
}

/// Quem executa as ações. Em produção é [`InstalledControl`]; os testes usam um falso, porque a
/// instalação real mexeria na GPU.
#[async_trait]
pub trait ServerControl: Send + Sync {
    /// Faz a ação e só volta quando ela termina. `control_url` é o plano de controle do edge
    /// nas configurações, que diz qual instalação (canary ou final) está em uso.
    async fn run(&self, control_url: &str, action: &ServerAction) -> Result<(), String>;
    /// O Claude Desktop como a bandeja o vê.
    async fn claude(&self, control_url: &str) -> ClaudeView;
    /// Sobe o monitor da instalação sem janela, se ninguém serve a porta dele, e diz se subiu
    /// agora. Ele fecha junto com o app. Os falsos dos testes não sobem nada.
    async fn ensure_monitor(&self, _control_url: &str) -> Result<bool, String> {
        Ok(false)
    }
}

/// Uma instalação do servidor: a pasta e o ambiente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    root: PathBuf,
    environment: &'static str,
}

impl Installation {
    /// A pasta da instalação ativa (`AGENTS.md`); `IA_SH_SERVER_ROOT` troca.
    pub const DEFAULT_ROOT: &'static str = r"C:\IA\local-ai-v2";

    /// A instalação do plano de controle: a porta diz o ambiente, como no servidor
    /// (`18091` é o canary, `8091` o final). Outra porta não é uma instalação conhecida.
    pub fn for_control_url(control_url: &str) -> Option<Self> {
        let environment = match port_of(control_url)? {
            18091 => "canary",
            8091 => "final",
            _ => return None,
        };
        let root = std::env::var_os("IA_SH_SERVER_ROOT")
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| PathBuf::from(Self::DEFAULT_ROOT));
        Some(Self { root, environment })
    }

    /// `canary` ou `final`.
    pub fn environment(&self) -> &'static str {
        self.environment
    }

    /// A pasta da instalação.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// O valor da chave `Run` do usuário com que o servidor abre a bandeja dele (`cia-tray`) no
    /// logon (`Install-V2PanelStartup.ps1`).
    pub fn tray_run_value(&self) -> String {
        let title = if self.environment == "final" {
            "Final"
        } else {
            "Canary"
        };
        format!("CIA Local AI v2 {title}")
    }

    /// O executável que o pipe de administração precisa ter do outro lado.
    pub fn edge_exe(&self) -> PathBuf {
        self.root.join("bin").join("cia-edge.exe")
    }

    pub fn tray_exe(&self) -> PathBuf {
        self.root.join("bin").join("cia-tray.exe")
    }

    /// O monitor da instalação (`cia-monitor`), que o painel do app lê.
    pub fn monitor_exe(&self) -> PathBuf {
        self.root.join("bin").join("cia-monitor.exe")
    }

    /// A porta do monitor: `18095` no canary e `8095` no final (`docs/MONITOR.md` do servidor).
    pub fn monitor_port(&self) -> u16 {
        if self.environment == "final" {
            8095
        } else {
            18095
        }
    }

    pub fn panel_config(&self) -> PathBuf {
        self.root
            .join("config")
            .join(format!("panel.{}.json", self.environment))
    }

    /// O pipe de administração do ambiente (`adminpipe.DefaultName` no servidor).
    pub fn admin_pipe(&self) -> String {
        format!(r"\\.\pipe\cia-local-ai-admin-{}", self.environment)
    }

    /// As tarefas agendadas, na ordem de subir: o roteador antes do edge.
    pub fn tasks(&self) -> [String; 2] {
        let title = if self.environment == "final" {
            "Final"
        } else {
            "Canary"
        };
        [
            format!("CIA Local AI v2 {title} Router"),
            format!("CIA Local AI v2 {title} Edge"),
        ]
    }

    /// O comando do PowerShell que inicia (ou encerra, na ordem inversa) as tarefas. Os nomes
    /// são fixos, montados aqui; nada vem da interface.
    pub fn task_script(&self, start: bool) -> String {
        let mut names = self.tasks().to_vec();
        let verb = if start {
            "Start-ScheduledTask"
        } else {
            names.reverse();
            "Stop-ScheduledTask"
        };
        let steps: Vec<String> = names
            .iter()
            .map(|name| format!("{verb} -TaskName '{name}'"))
            .collect();
        format!("$ErrorActionPreference = 'Stop'; {}", steps.join("; "))
    }
}

/// A porta de uma URL `http(s)://host[:porta][/caminho]` (a padrão do esquema quando falta).
fn port_of(url: &str) -> Option<u16> {
    let url = url.trim();
    let (default, rest) = match url.strip_prefix("http://") {
        Some(rest) => (80, rest),
        None => (443, url.strip_prefix("https://")?),
    };
    let authority = rest.split(['/', '?', '#']).next()?;
    let host_end = authority.rfind(']').map_or(0, |i| i + 1);
    match authority[host_end..].rsplit_once(':') {
        Some((_, port)) => port.parse().ok(),
        None => (!authority.is_empty()).then_some(default),
    }
}

/// O canal de administração do edge: uma linha de JSON de ida e uma de volta por conexão.
pub mod admin {
    use std::io::{Read, Write};

    use serde::Deserialize;

    /// Tamanho máximo de uma resposta (o servidor limita a 8 KiB).
    pub const MAX_MESSAGE_BYTES: usize = 8 << 10;

    /// A linha do pedido (`adminpipe.Request`).
    pub fn request_line(operation: &str, model: &str) -> Vec<u8> {
        let mut line = serde_json::to_vec(&serde_json::json!({
            "operation": operation,
            "model_id": model,
        }))
        .unwrap_or_default();
        line.push(b'\n');
        line
    }

    #[derive(Deserialize)]
    struct Response {
        ok: bool,
        result: Option<Outcome>,
        error: Option<WireError>,
    }

    #[derive(Deserialize)]
    struct Outcome {
        operation: String,
        #[serde(default)]
        model: String,
        status: String,
    }

    #[derive(Deserialize)]
    struct WireError {
        #[serde(default)]
        code: String,
        #[serde(default)]
        message: String,
    }

    /// Lê a resposta do servidor. Um resultado que não é o da operação pedida conta como erro.
    pub fn parse_response(line: &[u8], operation: &str, model: &str) -> Result<(), String> {
        let response: Response = serde_json::from_slice(line)
            .map_err(|_| "O servidor respondeu algo que não é uma resposta de administração.")?;
        if !response.ok {
            let error = response.error.unwrap_or(WireError {
                code: String::new(),
                message: String::new(),
            });
            return Err(friendly(&error.code, &error.message));
        }
        match response.result {
            Some(r) if r.operation == operation && r.model == model && r.status == "completed" => {
                Ok(())
            }
            _ => Err("O servidor devolveu um resultado que não confere com o pedido.".into()),
        }
    }

    /// O erro do servidor numa frase (a mesma tradução da bandeja).
    pub fn friendly(code: &str, message: &str) -> String {
        match code {
            "inference_busy" => {
                "Há uma inferência ativa ou na fila. Tente de novo quando a fila esvaziar.".into()
            }
            // o edge já diz quanto falta e o que fechar: o texto dele vai como veio
            "insufficient_capacity" if !message.trim().is_empty() => message.trim().to_owned(),
            "insufficient_capacity" => {
                "O modelo não cabe com as margens de segurança atuais.".into()
            }
            "model_not_found" => "O modelo não está autorizado neste ambiente.".into(),
            _ => {
                let text = if message.trim().is_empty() {
                    code
                } else {
                    message
                };
                let text: String = text.trim().chars().take(240).collect();
                if text.is_empty() {
                    "O servidor recusou a operação.".into()
                } else {
                    format!("O servidor recusou a operação: {text}")
                }
            }
        }
    }

    /// Manda o pedido e lê a resposta (até a primeira quebra de linha ou o fim).
    pub fn exchange<S: Read + Write>(
        stream: &mut S,
        operation: &str,
        model: &str,
    ) -> Result<(), String> {
        stream
            .write_all(&request_line(operation, model))
            .and_then(|()| stream.flush())
            .map_err(|e| format!("Não foi possível mandar o pedido ao servidor ({e})."))?;
        let mut line = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            let read = stream
                .read(&mut chunk)
                .map_err(|e| format!("A resposta do servidor não chegou ({e})."))?;
            if read == 0 {
                break;
            }
            line.extend_from_slice(&chunk[..read]);
            if let Some(end) = line.iter().position(|b| *b == b'\n') {
                line.truncate(end);
                break;
            }
            if line.len() > MAX_MESSAGE_BYTES {
                return Err("A resposta do servidor passou do tamanho esperado.".into());
            }
        }
        if line.is_empty() {
            return Err("O servidor fechou o canal sem responder.".into());
        }
        parse_response(&line, operation, model)
    }

    /// Abre o pipe e confere quem está do outro lado.
    #[cfg(windows)]
    pub fn dial(
        name: &str,
        expected_server: &std::path::Path,
        wait: std::time::Duration,
    ) -> Result<std::fs::File, String> {
        use std::os::windows::io::FromRawHandle;
        use std::time::Instant;
        use windows_sys::Win32::Foundation::{
            CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, GENERIC_READ,
            GENERIC_WRITE, GetLastError, INVALID_HANDLE_VALUE,
        };
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, OPEN_EXISTING, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
        };
        use windows_sys::Win32::System::Pipes::WaitNamedPipeW;

        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        let deadline = Instant::now() + wait;
        loop {
            // SAFETY: `wide` termina em zero e vive durante a chamada; os outros argumentos são
            // constantes ou nulos, como a API aceita. SECURITY_IDENTIFICATION limita o servidor
            // a identificar o app, sem poder se passar por ele.
            let handle = unsafe {
                CreateFileW(
                    wide.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                    std::ptr::null_mut(),
                )
            };
            if handle != INVALID_HANDLE_VALUE {
                if let Err(e) = server::assert_owner(handle, expected_server) {
                    // SAFETY: o handle acabou de ser aberto e não foi entregue a ninguém.
                    unsafe { CloseHandle(handle) };
                    return Err(e);
                }
                // SAFETY: o handle é válido e passa a ser só do File, que o fecha.
                return Ok(unsafe { std::fs::File::from_raw_handle(handle) });
            }
            // SAFETY: lida logo depois da chamada que falhou, na mesma thread.
            let error = unsafe { GetLastError() };
            match error {
                ERROR_PIPE_BUSY => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return Err("O canal de administração do servidor está ocupado.".into());
                    }
                    let ms = u32::try_from(left.as_millis()).unwrap_or(u32::MAX).max(1);
                    // SAFETY: `wide` termina em zero e vive durante a chamada.
                    unsafe { WaitNamedPipeW(wide.as_ptr(), ms) };
                }
                ERROR_FILE_NOT_FOUND => {
                    return Err("O servidor não está escutando o canal de administração: ele está parado, ou é uma versão sem o canal.".into());
                }
                ERROR_ACCESS_DENIED => {
                    return Err(
                        "O Windows negou o acesso ao canal de administração do servidor.".into(),
                    );
                }
                other => {
                    return Err(format!(
                        "Não foi possível abrir o canal de administração (erro {other} do Windows)."
                    ));
                }
            }
        }
    }

    /// Quem atende o pipe.
    #[cfg(windows)]
    pub mod server {
        use std::path::{Path, PathBuf};

        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
        };

        /// O executável do processo que atende o pipe `handle`.
        pub fn owner(handle: HANDLE) -> Option<PathBuf> {
            let mut pid = 0u32;
            // SAFETY: `handle` é um pipe aberto e `pid` é uma saída válida.
            if unsafe { GetNamedPipeServerProcessId(handle, &mut pid) } == 0 {
                return None;
            }
            // SAFETY: só pede o nome do executável; o handle é fechado logo abaixo.
            let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
            if process.is_null() {
                return None;
            }
            let mut buffer = vec![0u16; 32_768];
            let mut size = buffer.len() as u32;
            // SAFETY: `buffer` tem `size` posições e vive durante a chamada.
            let ok =
                unsafe { QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut size) };
            // SAFETY: o handle do processo foi aberto acima e não é usado depois.
            unsafe { CloseHandle(process) };
            (ok != 0).then(|| PathBuf::from(String::from_utf16_lossy(&buffer[..size as usize])))
        }

        /// Recusa o pipe se quem o atende não for `expected`.
        pub fn assert_owner(handle: HANDLE, expected: &Path) -> Result<(), String> {
            let refused = || {
                "O canal de administração não é do cia-edge.exe da instalação; nada foi enviado."
                    .to_owned()
            };
            let actual = owner(handle).ok_or_else(refused)?;
            if same_file(&actual, expected) {
                Ok(())
            } else {
                Err(refused())
            }
        }

        /// O mesmo arquivo, sem diferença de maiúsculas nem do prefixo `\\?\`.
        pub fn same_file(a: &Path, b: &Path) -> bool {
            let canonical = |p: &Path| {
                let p = std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
                let text = p.to_string_lossy().to_lowercase();
                text.strip_prefix(r"\\?\")
                    .map(str::to_owned)
                    .unwrap_or(text)
            };
            canonical(a) == canonical(b)
        }
    }
}

/// Saída de um processo que terminou.
#[derive(Debug, Default)]
pub struct Finished {
    pub success: bool,
    pub stdout: String,
    pub stderr: String,
}

/// Roda `program` sem janela de console, lê a saída e mata o processo no prazo.
pub fn run_process(program: &Path, args: &[&str], timeout: Duration) -> Result<Finished, String> {
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::time::Instant;

    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let name = program
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut child = command
        .spawn()
        .map_err(|e| format!("Não foi possível rodar {name} ({e})."))?;
    let reader = |pipe: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut text = String::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_string(&mut text);
            }
            text
        })
    };
    let out = reader(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let err = reader(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    );
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "{name} não terminou em {} s e foi interrompido.",
                    timeout.as_secs()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(format!("Não foi possível esperar {name} ({e}).")),
        }
    };
    Ok(Finished {
        success: status.success(),
        stdout: out.join().unwrap_or_default(),
        stderr: err.join().unwrap_or_default(),
    })
}

/// A frase de um JSON da bandeja (`{"action", "result", "error"}`) ou da saída de erro.
fn tray_failure(finished: &Finished) -> String {
    let parsed: Option<serde_json::Value> = serde_json::from_str(finished.stdout.trim()).ok();
    let text = parsed
        .as_ref()
        .and_then(|v| v["error"].as_str())
        .map(str::to_owned)
        .unwrap_or_else(|| finished.stderr.trim().to_owned());
    let text: String = text.chars().take(240).collect();
    if text.is_empty() {
        "A bandeja do servidor não conseguiu abrir o Claude Desktop.".into()
    } else {
        text
    }
}

/// O Claude Desktop no retrato da bandeja (`cia-tray --diagnose`).
pub fn claude_from_diagnose(stdout: &str) -> ClaudeView {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(stdout.trim()) else {
        return ClaudeView::default();
    };
    let snapshot = &value["snapshot"];
    if !snapshot.is_object() {
        return ClaudeView::default();
    }
    let detail = snapshot["ClaudeDetail"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(240).collect());
    ClaudeView {
        known: true,
        available: snapshot["ClaudeAvailable"].as_bool().unwrap_or(false),
        gateway_ok: snapshot["ClaudeGatewayOK"].as_bool().unwrap_or(false),
        detail,
    }
}

/// O PowerShell do sistema, pelo caminho absoluto (nada do PATH).
fn powershell() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    root.join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
}

/// A frase de uma falha das tarefas agendadas.
fn task_failure(install: &Installation, finished: &Finished) -> String {
    let text = finished.stderr.trim();
    if text.contains("No MSFT_ScheduledTask") || text.contains("Nenhum objeto MSFT_ScheduledTask") {
        let [router, edge] = install.tasks();
        return format!(
            "As tarefas \"{router}\" e \"{edge}\" não estão instaladas. Registre-as com Install-V2ScheduledTasks.ps1."
        );
    }
    let first = text.lines().next().unwrap_or("").trim();
    let first: String = first.chars().take(240).collect();
    if first.is_empty() {
        "O Windows não conseguiu mexer nas tarefas do servidor.".into()
    } else {
        format!("O Windows não conseguiu mexer nas tarefas do servidor: {first}")
    }
}

/// O controle de verdade: a instalação do servidor neste computador.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstalledControl;

impl InstalledControl {
    fn installation(control_url: &str) -> Result<Installation, String> {
        Installation::for_control_url(control_url).ok_or_else(|| {
            "O plano de controle configurado não é de uma instalação conhecida (porta 18091 ou 8091).".to_owned()
        })
    }

    fn run_blocking(install: &Installation, action: &ServerAction) -> Result<(), String> {
        match action {
            ServerAction::Load { model } => Self::model_operation(install, "load", model),
            ServerAction::Switch { model } => Self::model_operation(install, "switch", model),
            ServerAction::Unload { model } => Self::model_operation(install, "unload", model),
            ServerAction::Start | ServerAction::Stop => {
                let start = matches!(action, ServerAction::Start);
                let script = install.task_script(start);
                let finished = run_process(
                    &powershell(),
                    &[
                        "-NoProfile",
                        "-NonInteractive",
                        "-ExecutionPolicy",
                        "Bypass",
                        "-Command",
                        &script,
                    ],
                    TASK_TIMEOUT,
                )?;
                if finished.success {
                    Ok(())
                } else {
                    Err(task_failure(install, &finished))
                }
            }
            ServerAction::ClaudeOfficial | ServerAction::ClaudeLocal => {
                let tray = install.tray_exe();
                if !tray.is_file() {
                    return Err(format!(
                        "A bandeja do servidor não foi encontrada em {}.",
                        tray.display()
                    ));
                }
                let flag = if matches!(action, ServerAction::ClaudeLocal) {
                    "--claude-local"
                } else {
                    "--claude-open"
                };
                let config = install.panel_config();
                let config = config.to_string_lossy();
                let finished = run_process(&tray, &["--config", &config, flag], CLAUDE_TIMEOUT)?;
                if finished.success {
                    Ok(())
                } else {
                    Err(tray_failure(&finished))
                }
            }
        }
    }

    #[cfg(windows)]
    fn model_operation(install: &Installation, operation: &str, model: &str) -> Result<(), String> {
        let model = model.trim();
        if model.is_empty() || model.len() > 256 {
            return Err("Modelo inválido.".into());
        }
        let mut pipe = admin::dial(
            &install.admin_pipe(),
            &install.edge_exe(),
            Duration::from_secs(5),
        )?;
        admin::exchange(&mut pipe, operation, model)
    }

    #[cfg(not(windows))]
    fn model_operation(_: &Installation, _: &str, _: &str) -> Result<(), String> {
        Err("O controle do servidor só existe no Windows.".into())
    }
}

#[async_trait]
impl ServerControl for InstalledControl {
    async fn run(&self, control_url: &str, action: &ServerAction) -> Result<(), String> {
        let install = Self::installation(control_url)?;
        let action = action.clone();
        let timeout = match action {
            ServerAction::Start | ServerAction::Stop => TASK_TIMEOUT,
            ServerAction::ClaudeOfficial | ServerAction::ClaudeLocal => CLAUDE_TIMEOUT,
            _ => MODEL_OPERATION_TIMEOUT,
        };
        let work = tokio::task::spawn_blocking(move || Self::run_blocking(&install, &action));
        // o prazo de fora cobre o caso de o servidor nunca responder pelo pipe
        match tokio::time::timeout(timeout + Duration::from_secs(5), work).await {
            Ok(Ok(result)) => result,
            Ok(Err(_)) => Err("A ação do servidor parou no meio.".into()),
            Err(_) => Err(format!(
                "O servidor não respondeu em {} s; a operação pode ter continuado lá.",
                timeout.as_secs()
            )),
        }
    }

    async fn claude(&self, control_url: &str) -> ClaudeView {
        let Ok(install) = Self::installation(control_url) else {
            return ClaudeView::default();
        };
        let tray = install.tray_exe();
        if !tray.is_file() {
            return ClaudeView::default();
        }
        let config = install.panel_config().to_string_lossy().into_owned();
        tokio::task::spawn_blocking(move || {
            run_process(
                &tray,
                &["--config", &config, "--diagnose"],
                DIAGNOSE_TIMEOUT,
            )
            .map(|f| claude_from_diagnose(&f.stdout))
            .unwrap_or_default()
        })
        .await
        .unwrap_or_default()
    }

    async fn ensure_monitor(&self, control_url: &str) -> Result<bool, String> {
        let install = Self::installation(control_url)?;
        tokio::task::spawn_blocking(move || monitor::ensure(&install))
            .await
            .map_err(|_| "A partida do monitor parou no meio.".to_owned())?
    }
}

/// O monitor do servidor (`cia-monitor`), subido pelo app como a bandeja do servidor sobe o dela
/// (`OpenPanel`), mas sem abrir o navegador: o painel do app lê o `/api/snapshot` dele (RAM, commit,
/// "cabe / não cabe"). Ele roda num job do Windows que o app segura; quando o app sai, o job
/// fecha e o monitor cai junto. Se outro já serve a porta (o da bandeja, por exemplo), nada sobe.
mod monitor {
    use super::Installation;

    /// O monitor responde na porta dele.
    pub fn serving(port: u16) -> bool {
        let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(300))
            .is_ok()
    }

    #[cfg(windows)]
    pub fn ensure(install: &Installation) -> Result<bool, String> {
        use std::os::windows::process::CommandExt;
        use std::process::{Command, Stdio};
        use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

        let port = install.monitor_port();
        if serving(port) {
            return Ok(false);
        }
        let exe = install.monitor_exe();
        if !exe.is_file() {
            return Err(format!(
                "O monitor do servidor não foi encontrado em {}.",
                exe.display()
            ));
        }
        let mut command = Command::new(&exe);
        command
            .args(["--environment", install.environment()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(CREATE_NO_WINDOW);
        if let Some(folder) = exe.parent() {
            command.current_dir(folder);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("O monitor do servidor não pôde subir: {e}"))?;
        job::adopt(child.id());
        // uma porta em uso ou um erro de partida aparecem no primeiro segundo
        std::thread::sleep(std::time::Duration::from_millis(1200));
        match child.try_wait() {
            Ok(Some(status)) => Err(format!(
                "O monitor do servidor saiu logo ao subir ({status}); a porta {port} pode estar em uso."
            )),
            _ => Ok(true),
        }
    }

    #[cfg(not(windows))]
    pub fn ensure(_: &Installation) -> Result<bool, String> {
        Err("O monitor do servidor só existe no Windows.".into())
    }

    /// O job que leva o monitor junto quando o app sai.
    #[cfg(windows)]
    mod job {
        use std::sync::OnceLock;

        use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
        use windows_sys::Win32::System::JobObjects::{
            AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
            JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
            JobObjectExtendedLimitInformation, SetInformationJobObject,
        };
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
        };

        /// O handle do job, aberto uma vez e nunca fechado: quem o fecha é o Windows, quando o app
        /// sai, e é isso que encerra o monitor.
        struct Job(HANDLE);
        // SAFETY: um handle de job é um valor opaco do kernel; as chamadas que o usam são seguras
        // de qualquer thread.
        unsafe impl Send for Job {}
        unsafe impl Sync for Job {}

        static JOB: OnceLock<Option<Job>> = OnceLock::new();

        fn handle() -> Option<HANDLE> {
            JOB.get_or_init(|| {
                // SAFETY: cria um job sem nome e sem atributos de segurança; o handle devolvido é
                // checado antes do uso.
                let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
                if job.is_null() {
                    return None;
                }
                // SAFETY: a estrutura é zerada e só os limites básicos são preenchidos; o tamanho
                // passado é o da própria estrutura.
                let ok = unsafe {
                    let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                    limits.BasicLimitInformation.LimitFlags =
                        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_SILENT_BREAKAWAY_OK;
                    SetInformationJobObject(
                        job,
                        JobObjectExtendedLimitInformation,
                        (&raw const limits).cast(),
                        std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                    )
                };
                if ok == 0 {
                    // SAFETY: o handle veio de CreateJobObjectW e não foi usado em outro lugar.
                    unsafe { CloseHandle(job) };
                    return None;
                }
                Some(Job(job))
            })
            .as_ref()
            .map(|job| job.0)
        }

        /// Põe o processo no job. Sem job, o monitor fica até ser fechado à mão, como antes.
        pub fn adopt(pid: u32) {
            let Some(job) = handle() else {
                return;
            };
            // SAFETY: abre o processo recém-criado só com os direitos que o job pede e fecha o
            // handle logo depois; um processo que já saiu devolve nulo e é ignorado.
            unsafe {
                let process = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, pid);
                if !process.is_null() {
                    AssignProcessToJobObject(job, process);
                    CloseHandle(process);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_port_picks_the_installation() {
        let canary = Installation::for_control_url("http://127.0.0.1:18091").unwrap();
        assert_eq!(canary.environment(), "canary");
        assert_eq!(canary.admin_pipe(), r"\\.\pipe\cia-local-ai-admin-canary");
        assert!(canary.edge_exe().ends_with(r"bin\cia-edge.exe"));
        assert!(canary.panel_config().ends_with(r"config\panel.canary.json"));
        assert_eq!(
            canary.tasks(),
            [
                "CIA Local AI v2 Canary Router".to_owned(),
                "CIA Local AI v2 Canary Edge".to_owned()
            ]
        );
        let last = Installation::for_control_url("http://127.0.0.1:8091/api").unwrap();
        assert_eq!(last.environment(), "final");
        assert!(last.tasks()[1].contains("Final Edge"));
        assert!(Installation::for_control_url("http://127.0.0.1:9999").is_none());
        assert!(Installation::for_control_url("não é url").is_none());
    }

    #[test]
    fn tasks_start_router_first_and_stop_edge_first() {
        let install = Installation::for_control_url("http://127.0.0.1:18091").unwrap();
        let start = install.task_script(true);
        let stop = install.task_script(false);
        assert!(start.starts_with("$ErrorActionPreference = 'Stop';"));
        assert!(start.find("Router").unwrap() < start.find("Edge").unwrap());
        assert!(stop.find("Edge").unwrap() < stop.find("Router").unwrap());
        assert!(start.contains("Start-ScheduledTask -TaskName 'CIA Local AI v2 Canary Router'"));
        assert!(stop.contains("Stop-ScheduledTask"));
    }

    #[test]
    fn actions_come_from_the_interface_json() {
        let load: ServerAction =
            serde_json::from_str(r#"{"kind":"load","model":"qwen-4-35b"}"#).unwrap();
        assert_eq!(
            load,
            ServerAction::Load {
                model: "qwen-4-35b".into()
            }
        );
        let local: ServerAction = serde_json::from_str(r#"{"kind":"claudeLocal"}"#).unwrap();
        assert!(local.is_claude() && !local.interrupts_inference());
        assert!(ServerAction::Stop.interrupts_inference());
        assert!(!ServerAction::Start.interrupts_inference());
    }

    #[test]
    fn the_admin_protocol_is_one_line_each_way() {
        let line = admin::request_line("load", "qwen-4-35b");
        assert_eq!(line.last(), Some(&b'\n'));
        let sent: serde_json::Value = serde_json::from_slice(&line[..line.len() - 1]).unwrap();
        assert_eq!(
            sent,
            serde_json::json!({"operation": "load", "model_id": "qwen-4-35b"})
        );

        let ok = br#"{"ok":true,"result":{"operation":"load","model":"qwen-4-35b","status":"completed","active_model":"qwen-4-35b"}}"#;
        assert_eq!(admin::parse_response(ok, "load", "qwen-4-35b"), Ok(()));
        // um resultado de outra operação ou de outro modelo não vale
        assert!(admin::parse_response(ok, "switch", "qwen-4-35b").is_err());
        assert!(admin::parse_response(ok, "load", "gemma").is_err());
        let busy =
            br#"{"ok":false,"error":{"code":"inference_busy","message":"busy","http_status":409}}"#;
        assert!(
            admin::parse_response(busy, "load", "qwen-4-35b")
                .unwrap_err()
                .contains("inferência ativa")
        );
        let other = br#"{"ok":false,"error":{"code":"x","message":"o perfil sumiu"}}"#;
        assert!(
            admin::parse_response(other, "unload", "m")
                .unwrap_err()
                .contains("o perfil sumiu")
        );
        assert!(admin::parse_response(b"<html>", "load", "m").is_err());
    }

    #[test]
    fn the_exchange_reads_until_the_newline() {
        struct Fake {
            sent: Vec<u8>,
            reply: std::io::Cursor<Vec<u8>>,
        }
        impl std::io::Read for Fake {
            fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
                self.reply.read(buf)
            }
        }
        impl std::io::Write for Fake {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.sent.extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let reply = b"{\"ok\":true,\"result\":{\"operation\":\"unload\",\"model\":\"m\",\"status\":\"completed\",\"active_model\":\"\"}}\nlixo depois".to_vec();
        let mut fake = Fake {
            sent: Vec::new(),
            reply: std::io::Cursor::new(reply),
        };
        assert_eq!(admin::exchange(&mut fake, "unload", "m"), Ok(()));
        assert_eq!(fake.sent, admin::request_line("unload", "m"));

        let mut silent = Fake {
            sent: Vec::new(),
            reply: std::io::Cursor::new(Vec::new()),
        };
        assert!(
            admin::exchange(&mut silent, "load", "m")
                .unwrap_err()
                .contains("sem responder")
        );
    }

    #[test]
    fn the_tray_diagnose_says_what_claude_can_do() {
        let out = r#"{"version":"2.0.0","snapshot":{"ClaudeAvailable":true,"ClaudeGatewayOK":false,"ClaudeDetail":"Gateway Claude indisponível: precheck"}}"#;
        let view = claude_from_diagnose(out);
        assert!(view.known && view.available && !view.gateway_ok);
        assert_eq!(
            view.detail.as_deref(),
            Some("Gateway Claude indisponível: precheck")
        );
        assert_eq!(claude_from_diagnose("não é json"), ClaudeView::default());
        let failed = Finished {
            success: false,
            stdout: r#"{"action":"claude-local","result":"failed","error":"precheck do gateway Claude: 401"}"#.into(),
            stderr: String::new(),
        };
        assert_eq!(tray_failure(&failed), "precheck do gateway Claude: 401");
    }

    /// O pipe de verdade, com um servidor dentro do teste: o app só fala com quem ele espera.
    #[cfg(windows)]
    #[test]
    fn the_pipe_only_talks_to_the_expected_server() {
        use std::io::{Read, Write};
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::Foundation::{GetLastError, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::PIPE_ACCESS_DUPLEX;
        use windows_sys::Win32::System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_TYPE_BYTE, PIPE_WAIT,
        };

        fn serve(name: &str, reply: &'static [u8]) -> std::thread::JoinHandle<Vec<u8>> {
            let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
            // SAFETY: `wide` termina em zero; segurança padrão (só o usuário do teste).
            let handle = unsafe {
                CreateNamedPipeW(
                    wide.as_ptr(),
                    PIPE_ACCESS_DUPLEX,
                    PIPE_TYPE_BYTE | PIPE_WAIT,
                    1,
                    8192,
                    8192,
                    0,
                    std::ptr::null(),
                )
            };
            assert_ne!(handle, INVALID_HANDLE_VALUE, "pipe do teste: {}", unsafe {
                GetLastError()
            });
            let handle = handle as usize;
            std::thread::spawn(move || {
                let handle = handle as windows_sys::Win32::Foundation::HANDLE;
                // SAFETY: espera um cliente no pipe criado acima (síncrono).
                unsafe { ConnectNamedPipe(handle, std::ptr::null_mut()) };
                // SAFETY: o handle é válido e passa a ser só do File.
                let mut file = unsafe { std::fs::File::from_raw_handle(handle) };
                let mut got = Vec::new();
                let mut byte = [0u8; 1];
                while file.read(&mut byte).map(|n| n == 1).unwrap_or(false) {
                    got.push(byte[0]);
                    if byte[0] == b'\n' {
                        break;
                    }
                }
                let _ = file.write_all(reply);
                got
            })
        }

        let me = std::env::current_exe().unwrap();
        let name = format!(r"\\.\pipe\ia-sh-2-admin-teste-{}-a", std::process::id());
        let server = serve(
            &name,
            b"{\"ok\":true,\"result\":{\"operation\":\"load\",\"model\":\"qwen\",\"status\":\"completed\",\"active_model\":\"qwen\"}}\n",
        );
        let mut pipe = admin::dial(&name, &me, Duration::from_secs(5)).unwrap();
        assert_eq!(admin::exchange(&mut pipe, "load", "qwen"), Ok(()));
        assert_eq!(server.join().unwrap(), admin::request_line("load", "qwen"));

        // outro executável esperado: o pipe é recusado antes de qualquer byte
        let name = format!(r"\\.\pipe\ia-sh-2-admin-teste-{}-b", std::process::id());
        let server = serve(&name, b"");
        let error = admin::dial(
            &name,
            Path::new(r"C:\IA\local-ai-v2\bin\cia-edge.exe"),
            Duration::from_secs(5),
        )
        .unwrap_err();
        assert!(error.contains("nada foi enviado"), "{error}");
        assert!(server.join().unwrap().is_empty());

        // ninguém escutando
        let error = admin::dial(
            &format!(r"\\.\pipe\ia-sh-2-admin-teste-{}-nada", std::process::id()),
            &me,
            Duration::from_millis(200),
        )
        .unwrap_err();
        assert!(error.contains("não está escutando"), "{error}");
    }
}
