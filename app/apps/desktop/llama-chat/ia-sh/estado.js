/* Ponte presa ao Llama Chat b12973. Relê os ajustes sem desmontar o editor ou a resposta. */
import { Vt as settings, Wt as server, mt as navigation } from "../_app/immutable/chunks/TtCsTxBZ.js";

export function setSidebar(expanded) {
  navigation.isSidebarExpanded = expanded;
}

export function readSettings() {
  settings.loadConfig();
}

// Grava sempre, mesmo igual ao que está na memória: sem a chave gravada, o b12973 desliga o envio
// com Enter ao iniciar numa página estreita (o Llama Chat carregado escondido), e um aviso do app
// que chegasse antes disso não gravaria nada. Com a chave gravada, essa regra não vale mais.
export function setSendOnEnter(enabled) {
  settings.updateMultipleConfig({ sendOnEnter: enabled });
}

export async function readModel() {
  await server.fetch({ background: true });
}
