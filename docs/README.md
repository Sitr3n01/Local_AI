# Documentation

Where to find what. Guides and the evidence index come in English and Portuguese; the server's documentation is in English and the app's in Portuguese.

## Guides

| | English | Português |
|---|---|---|
| Install the server and the app | [INSTALL](guide/INSTALL.md) | [Instalar](guide/INSTALL.pt-BR.md) |
| Use chat, agents, memory and models | [USE](guide/USE.md) | [Usar](guide/USE.pt-BR.md) |
| Troubleshooting | [TROUBLESHOOTING](guide/TROUBLESHOOTING.md) | [Problemas comuns](guide/TROUBLESHOOTING.pt-BR.md) |
| Every published figure, its date and its source | [EVIDENCE](EVIDENCE.md) | [Evidências](EVIDENCE.pt-BR.md) |

## Reference, by status

Each part keeps its own documentation in three kinds: **current** documents describe the system as built and deployed; **experimental** ones record what was measured but not deployed; **history** keeps dated reports and superseded procedures, corrected with errata rather than rewritten.

| | Current | Experimental | History |
|---|---|---|---|
| Server | [`server/docs/`](../server/docs/README.md): architecture, threat model, runbook, model promotion, benchmarks, tuning, monitor, Claude Desktop, [ADRs](../server/docs/adr/README.md), [release notes](../server/docs/releases/) | [`server/docs/experimental/`](../server/docs/experimental/) | [`server/docs/history/`](../server/docs/history/): campaign and review reports, the former Qwen3.8 runbook |
| App | [`app/docs/`](../app/docs/README.md): architecture, the profile contract, building from source; the [Ahri design](../app/design/ahri/README.md) | (none) | [`app/docs/historico/`](../app/docs/historico/): the results of each phase; [`app/design/historico/`](../app/design/historico/) |

The repository-wide files are at the root: the [README](../README.md), [SECURITY](../SECURITY.md), [CONTRIBUTING](../CONTRIBUTING.md), the [CHANGELOG](../CHANGELOG.md) and the [code of conduct](../CODE_OF_CONDUCT.md).

## Images

[`images/`](images/) holds the README's cover (`hero.png`) and the repository's social preview (`social-preview.png`). Each is rendered from the HTML page beside it, which composes screenshots from `app/docs/images` and `server/docs/images`. [`gerar.ps1`](images/gerar.ps1) renders one of them per run with a headless Edge (`-Pagina hero -Largura 1760 -Altura 1080` for the cover). The README's architecture diagram, `architecture-light.svg` and `architecture-dark.svg`, is drawn by [`architecture.py`](images/architecture.py) (`python -I docs/images/architecture.py`).
