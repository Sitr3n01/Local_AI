# Documentação do app Local AI

*These docs are in Portuguese. For an English overview, see the [main README](../../README.md) and [SECURITY.md](../../SECURITY.md).*

A documentação em dois grupos: a **atual**, que descreve o app como ele é, e a **histórica**, com o que foi medido e conferido em cada fase (as datas são de 2026; corrigida com notas, nunca reescrita). As capturas do README ficam em [`images/`](images).

## Atual
| Documento | O que tem |
|---|---|
| [`ARQUITETURA.md`](ARQUITETURA.md) | Requisitos, partes do programa, como conversam e as decisões (desde 27/11) |
| [`CONTRATO-PERFIS.md`](CONTRATO-PERFIS.md) | O contrato com o servidor: perfis de modelo, contexto adaptável e amostragem |
| [`GUIA.md`](GUIA.md) | Uso e solução de problemas |
| [`INSTALACAO.md`](INSTALACAO.md) | Instalar, atualizar, voltar à versão anterior e gerar o instalador |
| [`TESTE-ANTES-DO-LANCAMENTO.md`](TESTE-ANTES-DO-LANCAMENTO.md) | O teste do dono antes de cada tag: o app à mão e o teste ao vivo pelo edge, com o servidor e a GPU |
| [`../design/ahri/README.md`](../design/ahri/README.md) | A interface Ahri: as decisões aprovadas e cada refino com a captura |

## Histórico
Em [`historico/`](historico/), em ordem de data. Descrevem o app e o elenco de modelos de cada momento; o que mudou depois está na documentação atual e no [CHANGELOG](../CHANGELOG.md).

| Documento | O que tem |
|---|---|
| [`RESULTADOS-SPIKE-01.md`](historico/RESULTADOS-SPIKE-01.md) | Spike 01 (27/11): os motores pelo ACP, sem GPU |
| [`RESULTADOS-SPIKE-02.md`](historico/RESULTADOS-SPIKE-02.md) | Spike 02 (27/11): os quatro motores pelo ACP, sem GPU |
| [`RESULTADOS-FASE-2.md`](historico/RESULTADOS-FASE-2.md) | Fase 2 (28/11): núcleo, memória, chat, sessão de agente e app |
| [`RESULTADOS-INTERFACE-AHRI.md`](historico/RESULTADOS-INTERFACE-AHRI.md) | A revisão da interface Ahri (28/11) |
| [`RESULTADOS-FASE-3.md`](historico/RESULTADOS-FASE-3.md) | Fase 3 (03/12 e 07/12): as rodadas com modelos reais, com os números e os achados |
| [`RESULTADOS-G1-20261203.md`](historico/RESULTADOS-G1-20261203.md) | G1 (03/12): a qualificação dos modelos candidatos na GPU |
| [`ANALISE-LLAMA-CHAT-20261205.md`](historico/ANALISE-LLAMA-CHAT-20261205.md) | Análise do Llama Chat b12973, do backend e da interface (05/12) |
| [`RESULTADOS-LLAMA-CHAT-20261205.md`](historico/RESULTADOS-LLAMA-CHAT-20261205.md) | QA de usabilidade do Llama Chat (05/12) |
| [`RESULTADOS-UX-20261206.md`](historico/RESULTADOS-UX-20261206.md) | Revisão funcional e de UX (06/12) |
| [`RESULTADOS-TIPOGRAFIA-20261207.md`](historico/RESULTADOS-TIPOGRAFIA-20261207.md) | Hierarquia visual e Markdown nas respostas do agente (07/12) |
| [`RESULTADOS-CONFIGURACOES-20261210.md`](historico/RESULTADOS-CONFIGURACOES-20261210.md) | As configurações reorganizadas, com nota por ponto (10/12) |
| [`RESULTADOS-CHAT-AGENTE-20261210.md`](historico/RESULTADOS-CHAT-AGENTE-20261210.md) | O chat, o agente e as barras laterais (10/12) |
| [`RESULTADOS-RESTO-20261210.md`](historico/RESULTADOS-RESTO-20261210.md) | O servidor, a bandeja, a conversa e os menus (10/12) |
| [`RESULTADOS-LANCAMENTO-20261210.md`](historico/RESULTADOS-LANCAMENTO-20261210.md) | A verificação de lançamento e a estabilização da 1.2.0, com a validação no app nativo (10/12) |

