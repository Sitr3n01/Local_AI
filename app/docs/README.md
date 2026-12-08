# Documentação do IA_SH_2

*These docs are in Portuguese. For an English overview, see the [main README](../README.md) and [SECURITY.md](../SECURITY.md).*

A documentação em quatro grupos: como o app é e como usar, o que foi medido e conferido, os planos e o backlog, e os roteiros internos de operação. As capturas do README ficam em [`images/`](images).

## Referência
| Documento | O que tem |
|---|---|
| [`ARQUITETURA.md`](ARQUITETURA.md) | Requisitos, partes do programa, como conversam e as decisões (desde 27/11) |
| [`CONTRATO-PERFIS.md`](CONTRATO-PERFIS.md) | O contrato com o servidor: perfis de modelo, contexto adaptável e amostragem |
| [`GUIA.md`](GUIA.md) | Uso e solução de problemas |
| [`INSTALACAO.md`](INSTALACAO.md) | Instalar, atualizar, voltar à versão anterior e gerar o instalador |
| [`../design/ahri/README.md`](../design/ahri/README.md) | A interface Ahri: as decisões aprovadas e cada refino com a captura |
| [`../AGENTS.md`](../AGENTS.md) | Regras, mapa do código e comandos, para pessoas e agentes de código |

## Resultados
Em ordem de data.

| Documento | O que tem |
|---|---|
| [`RESULTADOS-SPIKE-01.md`](RESULTADOS-SPIKE-01.md) | Spike 01 (27/11): os motores pelo ACP, sem GPU |
| [`RESULTADOS-SPIKE-02.md`](RESULTADOS-SPIKE-02.md) | Spike 02 (27/11): os quatro motores pelo ACP, sem GPU |
| [`RESULTADOS-FASE-2.md`](RESULTADOS-FASE-2.md) | Fase 2 (28/11): núcleo, memória, chat, sessão de agente e app |
| [`RESULTADOS-INTERFACE-AHRI.md`](RESULTADOS-INTERFACE-AHRI.md) | A revisão da interface Ahri (28/11) |
| [`RESULTADOS-FASE-3.md`](RESULTADOS-FASE-3.md) | Fase 3 (03/12 e 07/12): as rodadas com modelos reais, com os números e os achados |
| [`RESULTADOS-G1-20261203.md`](RESULTADOS-G1-20261203.md) | G1 (03/12): a qualificação dos modelos candidatos na GPU |
| [`ANALISE-LLAMA-CHAT-20261205.md`](ANALISE-LLAMA-CHAT-20261205.md) | Análise do Llama Chat b12973, do backend e da interface (05/12) |
| [`RESULTADOS-LLAMA-CHAT-20261205.md`](RESULTADOS-LLAMA-CHAT-20261205.md) | QA de usabilidade do Llama Chat (05/12) |
| [`RESULTADOS-UX-20261206.md`](RESULTADOS-UX-20261206.md) | Revisão funcional e de UX (06/12) |
| [`RESULTADOS-TIPOGRAFIA-20261207.md`](RESULTADOS-TIPOGRAFIA-20261207.md) | Hierarquia visual e Markdown nas respostas do agente (07/12) |

## Planos e backlog
| Documento | O que tem |
|---|---|
| [`PROXIMOS-PASSOS.md`](PROXIMOS-PASSOS.md) | O backlog, com o estado de cada card e o estado do projeto por data |
| [`PLANO-MIGRACAO-LANCAMENTO.md`](PLANO-MIGRACAO-LANCAMENTO.md) | O plano do lançamento (04/12) e as decisões do dono |
| [`PROPOSTA-MODELOS-MAIORES.md`](PROPOSTA-MODELOS-MAIORES.md) | Como caber modelos maiores sem travar o PC (03/12) |

## Roteiros internos
Para operar os testes com GPU e passar o trabalho adiante. Os testes com o servidor real só rodam com o OK do dono.

| Documento | O que tem |
|---|---|
| [`ROTEIRO-TESTES-LLM.md`](ROTEIRO-TESTES-LLM.md) | O roteiro dos testes com modelos reais |
| [`NOITE-FASE3.md`](NOITE-FASE3.md) | A noite de validação com GPU da fase 3 |
| [`GUIA-OPERADOR-NOITE.md`](GUIA-OPERADOR-NOITE.md) | Guia para o agente que opera a noite de testes |
| [`PASSAGEM-20261203.md`](PASSAGEM-20261203.md) | A passagem de trabalho mais recente: estado, decisões e armadilhas |
| [`PASSAGEM-20261129.md`](PASSAGEM-20261129.md) | A passagem anterior, com o contexto geral (máquina, histórico, regras) |
