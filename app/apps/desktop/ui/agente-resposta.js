"use strict";
/* O lexer só reconhece Markdown. O texto do agente entra em elementos criados pelo app. */
const AgentAnswer = (() => {
  const answers = new WeakMap();
  const pending = new Set();
  let frame = 0;

  function inline(parent, tokens) {
    for (const token of tokens) {
      switch (token.type) {
        case "strong":
        case "em": {
          const emphasis = document.createElement(token.type);
          inline(emphasis, token.tokens);
          parent.append(emphasis);
          break;
        }
        case "codespan": {
          const code = document.createElement("code");
          code.textContent = token.text;
          parent.append(code);
          break;
        }
        case "br":
          parent.append(document.createElement("br"));
          break;
        case "link": {
          // sem âncora e sem navegação: o texto e, entre parênteses, o endereço
          const label = String(token.text ?? "");
          if (token.tokens?.length) inline(parent, token.tokens); else parent.append(label);
          if (token.href && token.href !== label) parent.append(" (" + token.href + ")");
          break;
        }
        case "text":
        case "escape":
          parent.append(token.text);
          break;
        default:
          parent.append(token.raw);
      }
    }
  }

  function block(token) {
    switch (token.type) {
      case "code": {
        const pre = document.createElement("pre");
        const code = document.createElement("code");
        code.textContent = token.text;
        pre.append(code);
        return pre;
      }
      case "list": {
        const list = document.createElement(token.ordered ? "ol" : "ul");
        if (token.ordered) list.start = token.start;
        for (const item of token.items) {
          const line = document.createElement("li");
          for (const child of item.tokens) {
            if (child.type !== "space") line.append(block(child));
          }
          list.append(line);
        }
        return list;
      }
      case "blockquote": {
        const quote = document.createElement("blockquote");
        for (const child of token.tokens || []) {
          if (child.type !== "space") quote.append(block(child));
        }
        return quote;
      }
      case "heading":
      case "paragraph":
      case "text": {
        const element = document.createElement(token.type === "heading" ? "h" + Math.min(6, token.depth + 1) : "p");
        inline(element, token.tokens || [token]);
        return element;
      }
      default: {
        const element = document.createElement("p");
        element.textContent = token.raw;
        return element;
      }
    }
  }

  function lex(source) {
    try {
      const tokenizer = new window.marked.Tokenizer();
      // Referências de links ficam como texto e não mudam blocos anteriores do stream.
      tokenizer.def = () => undefined;
      const tokens = window.marked.lexer(source, { gfm: false, tokenizer }).filter(token => token.type !== "space");
      const last = tokens.at(-1);
      if (last?.type === "code" && last.lang !== undefined && !last.raw.trimEnd().includes("\n")) {
        tokens[tokens.length - 1] = { type: "literal", raw: last.raw };
      }
      return tokens;
    } catch {
      return [{ type: "literal", raw: source }];
    }
  }

  function remember(target, source) {
    const state = answers.get(target) || { blocks: [] };
    state.source = source;
    answers.set(target, state);
    return state;
  }

  function paint(target, state) {
    const tokens = lex(state.source);
    const keys = tokens.map(token => token.type + "\0" + token.raw);
    let start = 0;
    while (start < keys.length && keys[start] === state.blocks[start]) start++;
    const removed = [...target.children].slice(start);
    const selection = document.getSelection();
    if (selection?.rangeCount && !selection.isCollapsed && removed.some(node => selection.getRangeAt(0).intersectsNode(node))) {
      return false;
    }
    const fragment = document.createDocumentFragment();
    for (const token of tokens.slice(start)) fragment.append(block(token));
    removed.forEach(node => node.remove());
    target.append(fragment);
    state.blocks = keys;
    return true;
  }

  function schedule() {
    if (!frame && pending.size) frame = requestAnimationFrame(flush);
  }

  function flush() {
    frame = 0;
    for (const target of pending) {
      const area = target.closest("#scroll-area");
      const following = area && area.scrollHeight - area.scrollTop - area.clientHeight < 160;
      if (!paint(target, answers.get(target))) continue;
      pending.delete(target);
      if (following) area.scrollTop = area.scrollHeight;
    }
  }

  // Se a seleção alcança um bloco que ainda muda, ele se atualiza quando o usuário a solta.
  document.addEventListener("selectionchange", schedule);

  return {
    render(target, source) { paint(target, remember(target, source)); },
    stream(target, source) {
      remember(target, source);
      pending.add(target);
      schedule();
    },
    literal(target, text) {
      pending.delete(target);
      answers.delete(target);
      target.textContent = text;
    },
    source(target) { return answers.get(target)?.source ?? target.textContent; },
  };
})();
