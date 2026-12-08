# PermissionRequest

Pedido explícito de ação, em Soft Paper, borda Warm Mist de 1px, raio de 16px e padding de 16px.

- Título de 14px, peso 500, ícone do tipo de ação; motor, modelo e pasta em 12px Graphite.
- Exibir o comando ou diff completo em área Parchment de 14px monospace, sem truncar o conteúdo.
- Riscos são explicados em palavras com ícone e contorno neutro, sem acrescentar cores.
- Escolhas principais: Permitir uma vez (Ink) e Negar. Opções de autorização ficam em uma expansão secundária, com comando, projeto, motor e duração explícitos. A prévia oferece somente uma regra ilustrativa até fechar a aba, com revogação; não persiste autorização.
- Sem foco automático em Permitir. Enter fora de um controle de autorização não aprova a ação.
- O app deve devolver o identificador da opção fornecida pelo motor, não sua posição.
- Na prévia, escolhas alteram apenas a apresentação. Não executam comandos nem concedem autorização real.
