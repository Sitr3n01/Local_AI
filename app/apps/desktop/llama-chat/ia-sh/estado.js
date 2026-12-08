/* Ponte presa ao Llama Chat b12973. Relê os ajustes sem desmontar o editor ou a resposta. */
import { Vt as settings, Wt as server, mt as navigation } from "../_app/immutable/chunks/TtCsTxBZ.js";

export function setSidebar(expanded) {
  navigation.isSidebarExpanded = expanded;
}

export function readSettings() {
  settings.loadConfig();
}

export function setSendOnEnter(enabled) {
  if (settings.config.sendOnEnter !== enabled) settings.updateMultipleConfig({ sendOnEnter: enabled });
}

export async function readModel() {
  await server.fetch({ background: true });
}
