"""Sondas da noite 3 (validação do elenco definitivo, 08/12/2026). Usadas por scripts/noite-fase3.ps1.

Uso: python -B sondas-elenco.py <kit> <comandos.json> <modo> <saida.json> [<pasta eval> <manifesto>]

Cada perfil sobe direto no llama-server, com os argumentos que o construtor do servidor gera para o
degrau (o -DryRun do Test-V2ProfileContracts.ps1 grava comandos.json), fora do edge. Os modos:
  json         saída estruturada: response_format json_schema (strict) e json_object, e o json_schema
               sem raciocínio. O que licencia a capacidade structured_output.
  esforco      os níveis de esforço do Qwen 4 (padrão, low, high, xhigh e sem raciocínio) num problema
               de duas contas: quanto raciocina, se acerta, se bate no orçamento.
  ferramentas  o edge_contract.py do servidor contra o llama-server direto: chamadas forçadas,
               argumentos aninhados, chamadas em sequência, stream, cancelamento e raciocínio.
  janela       qual janela o llama-server serve de fato (o corte no contexto de treino do GGUF,
               llama.cpp #17459). Desce o servidor logo depois da leitura e se a memória
               compartilhada passar de 1 GiB acima do repouso.
Um perfil que falha fica registrado com o motivo, e a sonda segue para o próximo.
"""
import json
import os
import re
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request

sys.stdout.reconfigure(encoding="utf-8", errors="replace")
sys.path.insert(0, sys.argv[1])
import comum as C  # noqa: E402

COMANDOS, MODO, SAIDA = sys.argv[2], sys.argv[3], sys.argv[4]
EVAL = sys.argv[5] if len(sys.argv) > 5 else ""
MANIFESTO = sys.argv[6] if len(sys.argv) > 6 else ""
BASE = "http://127.0.0.1:" + C.PORT
NW = C.NW["creationflags"]

# ---- O servidor --------------------------------------------------------------------------------


def fim_do_log(caminho, linhas=4):
    try:
        with open(caminho, encoding="utf-8", errors="replace") as fh:
            return " | ".join(l.strip() for l in fh.read().strip().splitlines()[-linhas:])
    except OSError:
        return ""


def subir(c, log_path):
    env = dict(os.environ)
    env.update({k: str(v) for k, v in (c.get("env") or {}).items()})
    env["PATH"] = os.path.dirname(c["exe"]) + r";C:\Windows\System32\downlevel;" + env.get("PATH", "")
    log = open(log_path, "w", encoding="utf-8")
    proc = subprocess.Popen('"%s" %s' % (c["exe"], c["args"]), stdout=log, stderr=subprocess.STDOUT,
                            env=env, creationflags=NW)
    return proc, log


def get(path, timeout=10):
    with urllib.request.urlopen(BASE + path, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8", "replace") or "null")


def post(path, body, timeout=1800):
    req = urllib.request.Request(BASE + path, data=json.dumps(body).encode("utf-8"),
                                 headers={"Content-Type": "application/json"})
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            return r.status, json.loads(r.read().decode("utf-8", "replace") or "null")
    except urllib.error.HTTPError as e:
        texto = e.read().decode("utf-8", "replace")
        try:
            return e.code, json.loads(texto)
        except ValueError:
            return e.code, {"texto": texto[:500]}


def esperar(proc, log_path, limite=900, parar=None):
    """Espera o /health. Devolve os segundos da carga, ou levanta com o motivo."""
    t0 = time.time()
    while True:
        if proc.poll() is not None:
            raise RuntimeError("o llama-server saiu na carga (rc=%s): %s" % (proc.returncode, fim_do_log(log_path)))
        if parar is not None and parar():
            raise RuntimeError("parado na carga: %s" % parar())
        try:
            if (get("/health", 5) or {}).get("status") == "ok":
                return round(time.time() - t0, 1)
        except Exception:
            pass
        if time.time() - t0 > limite:
            raise RuntimeError("a carga passou de %d s" % limite)
        time.sleep(2)


def descer(proc, log):
    if proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=30)
        except Exception:
            proc.kill()
    log.close()


def mensagem(resp):
    try:
        return resp["choices"][0]["message"] or {}, resp["choices"][0].get("finish_reason")
    except (KeyError, IndexError, TypeError):
        return {}, None


# ---- json: saída estruturada -------------------------------------------------------------------

SCHEMA = {"type": "object", "properties": {
    "cidade": {"type": "string"},
    "dias": {"type": "integer"},
    "itens": {"type": "array", "items": {"type": "string"}, "minItems": 2}},
    "required": ["cidade", "dias", "itens"], "additionalProperties": False}
PEDIDO_JSON = ("Planeje uma viagem curta para Lisboa, de 3 dias. Responda com um objeto JSON com as chaves "
               "cidade (texto), dias (número inteiro) e itens (lista com pelo menos dois itens para levar na "
               "mala, em texto). Devolva só o objeto JSON.")


def valida_viagem(obj):
    """Lista de problemas do objeto (vazia se ele está certo)."""
    if not isinstance(obj, dict):
        return ["não é um objeto"]
    erros = []
    if set(obj) != {"cidade", "dias", "itens"}:
        erros.append("chaves %s" % sorted(obj))
    if not (isinstance(obj.get("cidade"), str) and "lisboa" in obj["cidade"].lower()):
        erros.append("cidade %r" % obj.get("cidade"))
    if not (isinstance(obj.get("dias"), int) and not isinstance(obj.get("dias"), bool) and obj["dias"] == 3):
        erros.append("dias %r" % obj.get("dias"))
    itens = obj.get("itens")
    if not (isinstance(itens, list) and len(itens) >= 2 and all(isinstance(i, str) and i.strip() for i in itens)):
        erros.append("itens %r" % (itens,))
    return erros


def sem_raciocinio(model_id):
    # O gpt-oss não desliga o raciocínio (harmony); o mais curto é o esforço baixo.
    if model_id.startswith("gptoss"):
        return {"chat_template_kwargs": {"reasoning_effort": "low"}}
    return {"chat_template_kwargs": {"enable_thinking": False}}


def sonda_json(c):
    schema = {"type": "json_schema", "json_schema": {"name": "viagem", "strict": True, "schema": SCHEMA}}
    variantes = [("json_schema", {"response_format": schema}),
                 ("json_object", {"response_format": {"type": "json_object"}}),
                 ("json_schema_sem_raciocinio", {"response_format": schema, **sem_raciocinio(c["id"])})]
    out = {}
    for nome, extra in variantes:
        t0 = time.time()
        status, resp = post("/v1/chat/completions", {
            "model": c["id"], "messages": [{"role": "user", "content": PEDIDO_JSON}],
            "max_tokens": 4096, "temperature": 0, "seed": 0, **extra})
        msg, fim = mensagem(resp)
        conteudo = msg.get("content") or ""
        r = {"status": status, "segundos": round(time.time() - t0, 1), "fim": fim,
             "raciocinio_chars": len(msg.get("reasoning_content") or ""), "conteudo": conteudo[:400]}
        if status != 200:
            r["erro"] = json.dumps(resp, ensure_ascii=False)[:400]
            r["passou"] = False
        else:
            try:
                obj = json.loads(conteudo.strip())
                r["problemas"] = valida_viagem(obj)
            except ValueError as e:
                r["problemas"] = ["não é JSON puro: %s" % e]
            r["passou"] = not r["problemas"]
        out[nome] = r
    # A capacidade pede o json_schema e o json_object; a variante sem raciocínio é informativa.
    return {"variantes": out, "passou": out["json_schema"]["passou"] and out["json_object"]["passou"]}


# ---- esforco: os níveis de raciocínio ------------------------------------------------------------

PROBLEMA = ("Um trem sai da estação A às 9h00 rumo à estação B, a 80 km/h. Às 10h00 ele para 20 minutos "
            "numa estação no caminho e depois segue à mesma velocidade. Outro trem sai de B às 9h20 rumo a A, "
            "a 100 km/h, sem paradas. A distância entre A e B é de 270 km. A que horas os trens se cruzam, e a "
            "quantos km de A? Termine com uma linha 'Resposta: HHhMM, N km'.")
# 9h00-10h00: o 1o anda 80 km; 10h00-10h20 parado. O 2o anda 100 km até 10h20. Faltam 90 km a 180 km/h:
# meia hora. Cruzam às 10h50, a 80 + 40 = 120 km de A.
HORA, KM = re.compile(r"10\s*[h:]\s*50"), re.compile(r"\b120\s*km", re.I)
NIVEIS = [("padrao", {}), ("low", {"reasoning_effort": "low"}), ("high", {"reasoning_effort": "high"}),
          ("xhigh", {"reasoning_effort": "xhigh"}),
          ("sem_raciocinio", {"chat_template_kwargs": {"enable_thinking": False}})]


def sonda_esforco(c):
    out = {}
    for nome, extra in NIVEIS:
        t0 = time.time()
        status, resp = post("/v1/chat/completions", {
            "model": c["id"], "messages": [{"role": "user", "content": PROBLEMA}],
            "max_tokens": 16384, "temperature": 0, "seed": 0, **extra}, timeout=3600)
        msg, fim = mensagem(resp)
        conteudo, raciocinio = msg.get("content") or "", msg.get("reasoning_content") or ""
        uso, tempos = (resp or {}).get("usage") or {}, (resp or {}).get("timings") or {}
        out[nome] = {"status": status, "segundos": round(time.time() - t0, 1), "fim": fim,
                     "raciocinio_chars": len(raciocinio), "tokens_gerados": uso.get("completion_tokens"),
                     "geracao_tps": round(tempos.get("predicted_per_second") or 0, 1),
                     "acertou_hora": bool(HORA.search(conteudo)), "acertou_km": bool(KM.search(conteudo)),
                     "bateu_no_orcamento": "budget reached" in (raciocinio + conteudo),
                     "fim_da_resposta": conteudo.strip()[-200:]}
        if status != 200:
            out[nome]["erro"] = json.dumps(resp, ensure_ascii=False)[:400]
    return {"niveis": out, "passou": all(v["status"] == 200 for v in out.values())}


# ---- ferramentas: o edge_contract.py do servidor, direto no llama-server -----------------------


def sonda_ferramentas(c):
    rel = SAIDA + "." + c["id"] + ".edge-contract.json"
    cmd = [sys.executable, "-B", os.path.join(EVAL, "edge_contract.py"), "--base-url", BASE, "--alias", c["id"],
           "--label", "noite3-" + c["id"], "--context-tier", c["tier"], "--out", rel, "--timeout", "900"]
    if MANIFESTO:
        cmd += ["--manifest", MANIFESTO]
    with open(SAIDA + "." + c["id"] + ".edge-contract.out", "w", encoding="utf-8") as fh:
        rc = subprocess.run(cmd, stdout=fh, stderr=subprocess.STDOUT, creationflags=NW, timeout=3000).returncode
    try:
        with open(rel, encoding="utf-8") as fh:
            rep = json.load(fh)
    except (OSError, ValueError) as e:
        return {"rc": rc, "erro": "sem relatório: %s" % e, "passou": False}
    sondas = rep.get("probes") or {}
    return {"rc": rc, "veredito": rep.get("verdict"), "acertos": rep.get("passed"), "de": rep.get("graded"),
            "falharam": sorted(n for n, p in sondas.items() if not p.get("informational") and not p.get("passed")),
            "informativas": {n: p.get("passed") for n, p in sondas.items() if p.get("informational")},
            "relatorio": rel, "passou": rep.get("verdict") == "PASS"}


# ---- janela: o que o llama-server serve de fato --------------------------------------------------

CORTE = re.compile(r"exceeds the training context|capping|n_ctx_slot|n_ctx_train|n_ctx_per_seq", re.I)


class Vigia:
    """Desce o llama-server com a memória compartilhada > 1 GiB acima do repouso em duas leituras."""

    def __init__(self, proc):
        self.proc, self.motivo, self.parar = proc, None, threading.Event()
        try:
            self.base = C.sample(os.getpid()).get("vram_shared_mib") or 0
        except Exception:
            self.base = 0
        threading.Thread(target=self._rodar, daemon=True).start()

    def _rodar(self):
        seguidas = 0
        while not self.parar.wait(5):
            try:
                acima = (C.sample(self.proc.pid).get("vram_shared_mib") or 0) - self.base
            except Exception:
                continue
            seguidas = seguidas + 1 if acima > C.SHARED_LIMIT_MIB else 0
            if seguidas >= 2 and self.proc.poll() is None:
                self.motivo = "transbordou: %d MiB de memória compartilhada acima do repouso" % acima
                self.proc.terminate()
                return


def sonda_janela(c, log_path):
    declarada = int(re.search(r"--ctx-size\s+(\d+)", c["args"]).group(1))
    r = {"declarada": declarada}
    try:
        with open(log_path, encoding="utf-8", errors="replace") as fh:
            r["linhas_do_log"] = [l.strip() for l in fh if CORTE.search(l)][:8]
    except OSError:
        r["linhas_do_log"] = []
    try:
        props = get("/props", 30) or {}
        r["n_ctx_props"] = (props.get("default_generation_settings") or {}).get("n_ctx")
    except Exception as e:
        r["n_ctx_props"] = "erro: %s" % e
    try:
        slots = get("/slots", 30) or []
        r["n_ctx_slot"] = slots[0].get("n_ctx") if isinstance(slots, list) and slots else None
    except Exception as e:
        r["n_ctx_slot"] = "erro: %s" % e
    servida = r["n_ctx_slot"] if isinstance(r["n_ctx_slot"], int) else r["n_ctx_props"]
    r["servida"] = servida if isinstance(servida, int) else None
    r["cortada"] = r["servida"] is not None and r["servida"] < declarada - 64
    r["passou"] = r["servida"] is not None and not r["cortada"]
    return r


# ---- O laço ------------------------------------------------------------------------------------

SONDAS = {"json": sonda_json, "esforco": sonda_esforco, "ferramentas": sonda_ferramentas}


def main():
    if MODO not in (*SONDAS, "janela"):
        raise SystemExit("modo desconhecido: %s" % MODO)
    with open(COMANDOS, encoding="utf-8-sig") as fh:
        comandos = json.load(fh)
    if isinstance(comandos, dict):
        comandos = [comandos]
    out = {"modo": MODO, "quando": time.strftime("%Y-%m-%d %H:%M:%S"), "perfis": {}}

    def gravar():
        with open(SAIDA, "w", encoding="utf-8") as fh:
            json.dump(out, fh, ensure_ascii=False, indent=1)

    for c in comandos:
        chave = "%s@%s" % (c["id"], c["tier"])
        r = out["perfis"][chave] = {"runtime": c.get("runtime"), "args": c["args"]}
        log_path = SAIDA + "." + c["id"] + "." + c["tier"] + ".llama.log"
        proc = log = vigia = None
        try:
            proc, log = subir(c, log_path)
            vigia = Vigia(proc) if MODO == "janela" else None
            r["carga_s"] = esperar(proc, log_path, parar=(lambda: vigia.motivo) if vigia else None)
            if MODO == "janela":
                r.update(sonda_janela(c, log_path))
            else:
                r.update(SONDAS[MODO](c))
        except Exception as e:
            r["erro"] = "%s: %s" % (type(e).__name__, e)
            r["passou"] = False
            if MODO == "janela":
                try:
                    with open(log_path, encoding="utf-8", errors="replace") as fh:
                        r["linhas_do_log"] = [l.strip() for l in fh if CORTE.search(l)][:8]
                except OSError:
                    pass
        finally:
            if vigia is not None:
                vigia.parar.set()
                if vigia.motivo:
                    r["transbordou"] = vigia.motivo
            if proc is not None:
                descer(proc, log)
            gravar()
            time.sleep(5)

    for chave, r in out["perfis"].items():
        if "erro" in r:
            print(chave, "ERRO:", r["erro"])
        else:
            print(chave, "passou" if r.get("passou") else "NÃO PASSOU")
    rodaram = [r for r in out["perfis"].values() if "erro" not in r]
    sys.exit(0 if rodaram else 1)


if __name__ == "__main__":
    main()
