# ModeSwitch

Chat e Agente em um grupo de opções. Trilho com borda Warm Mist e raio de pílula; rótulos de 14px com padding de 8px × 12px.

- Selecionado: Deep Teal com Parchment; demais em Graphite.
- Em grupos de radio, mantenha `aria-checked` e navegação por teclado na implementação.
- Indisponível: `aria-disabled="true"`, sem executar ação e com motivo em texto de 12px.
- Nos compositores da home e das conversas, Chat e Agente ficam sempre visíveis em um slider de 40px de altura e duas opções. O preenchimento desliza entre as seleções e respeita a preferência de movimento reduzido. Setas, Home e End alternam o modo no grupo em foco.
