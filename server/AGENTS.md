# Guia para agentes: o servidor (`server/`)

Leia antes o [`AGENTS.md` da raiz](../AGENTS.md): as regras valem aqui também, em especial a 1 (GPU, servidor real e deploy são do dono). Este guia tem só o que é do servidor. A documentação dele é em inglês: comece por [`docs/README.md`](docs/README.md) e pelo [`README.md`](README.md).

## O que tem aqui
- **Go** (`cmd/`, `internal/`): o `cia-edge` (dados em `:18090`, controle em `:18091` e o pipe de administração), o `cia-supervisor`, o `cia-monitor` (`:18095`), os MCP, o `cia-credential`, o `cia-manifest`, o `cia-fork-gate` e o `cia-tray`. Desde a ADR 0030, o `cia-tray` não tem janela: `-diagnose`, `-claude-open` e `-claude-local` atendem o app, os atalhos "Claude Local" e os scripts, e sem argumentos ele só sobe o roteador e o edge.
- **O manifesto** (`config/models.yaml`, em JSON, com `config/models.schema.json`): a fonte da verdade dos modelos, degraus de contexto, runtimes e capacidades. Uma mudança nele passa pelo `Test-V2Manifest.ps1` e pelo `Test-V2ConfigGeneration.ps1`, e o catálogo dos clientes se regenera com `New-V2ClientCatalogs.ps1`.
- **PowerShell** (`scripts/v2/`): deploy com prévia primeiro (`-Apply` para mudar), qualificação, medição e as suítes de teste. O `Common.ps1` monta a linha de comando do `llama-server` a partir do manifesto.
- **Python** (`scripts/v2/eval/`): as avaliações e os testes delas.

## Comandos
O `go` não está no PATH. O 1.26.11 que o `go.mod` pede fica no cache de módulos:
```bash
GO11="$(cygpath "$USERPROFILE")/go/pkg/mod/golang.org/toolchain@v0.0.1-go1.26.11.windows-amd64/bin"
PATH="$GO11:$PATH" GOTOOLCHAIN=local go test ./...
```
O `server-ci` roda, nesta pasta: `gofmt`, `go vet`, `go test`, `staticcheck`, o `Test-V2Manifest.ps1` com o `cia-manifest`, a leitura de todos os `.ps1`, as suítes `Test-V2HarnessConfig`, `Test-V2ConfigGeneration`, `Test-V2ScriptEntryPoints`, `Test-V2RequestShaping`, `Test-V2ArtifactStore`, `Test-V2ReleaseTransaction`, `Test-V2Telemetry` e `Test-V2AgenticHarness`, e os testes Python de `eval/`. Rode o mesmo antes de entregar.

## O deploy (do dono)
1. `Build-V2Binaries.ps1 -Apply` compila e põe os binários no staging.
2. `Install-V2Harness.ps1` dá a prévia e o `plan_sha256`.
3. O dono roda o `Complete-V2Deployment.ps1 -Apply` elevado (os scripts `C:\IA\Deploy-*.ps1` embrulham esses passos, cada um com os hashes esperados).

Um agente prepara e confere a prévia; quem aplica é o dono. O `Release.ps1` grava o commit de onde o release saiu e marca `source_dirty` se houver mudança sem commit em `server/` (só nesta pasta).

## Convenções
- Identificadores, comentários, documentação, ADRs e commits em inglês; as mensagens do `cia-tray` ao usuário ficam em português.
- Uma decisão de arquitetura vira ADR em `docs/adr/` (com o índice em `docs/adr/README.md`).
- Ao terminar, atualize o card S* em [`docs/plans/PROXIMOS-PASSOS-20261128.md`](docs/plans/PROXIMOS-PASSOS-20261128.md) e o [`CHANGELOG.md`](CHANGELOG.md), em `Unreleased`.
