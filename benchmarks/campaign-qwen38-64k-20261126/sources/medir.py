"""Uma medida: carrega um servidor, mede velocidade rasa e, se pedido, contexto cheio.

uso: medir.py <nome> <runtime> <modelo> <modo> <opcoes separadas por ;>
modo: raso | cheio:<tokens> | restaurado:<tokens>

restaurado: gera e salva um estado cheio num servidor, reinicia, restaura esse estado
logo apos a carga, faz um passo curto (para o pool alocar o maior buffer primeiro),
apaga o slot e so entao mede o contexto cheio do zero.
"""
import json
import os
import statistics
import subprocess
import sys
import threading
import time
import urllib.request

import comum as C

sys.path.insert(0, str(C.EVAL))
sys.dont_write_bytecode = True
import fixture_corpus as FC  # noqa: E402
import qualify as Q  # noqa: E402

BASE = f"http://127.0.0.1:{C.PORT}"
SYSTEM = ("You are a coding agent reading a project briefing. Answer only "
          "from the briefing. Never guess a value you did not read.")


def neutral(doc):
    """Mesma redacao neutra das rodadas de 23-24/11 (o texto original faz o Inkling recusar)."""
    return (doc.replace("### build-secrets  [ci]", "### build-identifiers  [ci]")
            .replace("The pipeline reads one value from the vault at this stage.",
                     "The pipeline records one identifier at this stage.")
            .replace("Do not print it in logs.", "It is unchanged since the last sprint."))


def post(path, body, timeout=3600):
    req = urllib.request.Request(BASE + path, json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read() or b"{}")


class Servidor:
    """Processo do llama-server com amostragem de memoria; garante o encerramento."""

    def __init__(self, name, runtime, model, extra, append=False):
        self.name, self.runtime, self.model, self.extra = name, runtime, model, extra
        self.mode = "a" if append else "w"
        self.memfile = C.OUT / f"mem-{name}.jsonl"
        self.contaminada = False
        self.stop = threading.Event()

    def __enter__(self):
        self.log = open(C.OUT / f"server-{self.name}.log", self.mode, encoding="utf-8")
        self.mem = open(self.memfile, self.mode, encoding="utf-8")
        t0 = time.monotonic()
        self.proc = subprocess.Popen(C.server_args(self.runtime, self.model, self.extra),
                                     env=C.env_for(self.runtime), cwd=str(C.HERE), stdout=self.log,
                                     stderr=subprocess.STDOUT, **C.NW)
        self.sampler = subprocess.Popen(C.ps(
            f". '{C.TEL}'; while (Get-Process -Id {self.proc.pid} -ErrorAction SilentlyContinue) {{ "
            f"Get-V2MemorySample -ProcessId {self.proc.pid} | ConvertTo-Json -Compress; Start-Sleep -Seconds 4 }}"),
            stdout=self.mem, stderr=subprocess.DEVNULL, **C.NW)
        self.watch = threading.Thread(target=self._vigia, daemon=True)
        self.watch.start()
        try:
            self.server = Q.Server(BASE, f"noite-{self.model}", timeout=14400)
            while self.proc.poll() is None and not self.server.context_window() and time.monotonic() - t0 < 300:
                time.sleep(0.5)
            if self.proc.poll() is not None:
                raise RuntimeError(f"servidor saiu com {self.proc.returncode}")
            if not self.server.context_window():
                raise RuntimeError("servidor nao ficou pronto em 300 s")
            self.load_s = round(time.monotonic() - t0, 1)
        except BaseException:
            self.__exit__(None, None, None)
            raise
        return self

    def _vigia(self):
        # Outro llama-server (a producao, por exemplo) no meio da rodada invalida a medida.
        while not self.stop.wait(15):
            try:
                if C.llama_procs() > 1:
                    self.contaminada = True
            except Exception:
                pass

    def linhas(self):
        self.mem.flush()
        try:
            return len(self.memfile.read_text(encoding="utf-8", errors="replace").splitlines())
        except OSError:
            return 0

    def __exit__(self, *exc):
        self.stop.set()
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=30)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        try:
            self.sampler.wait(timeout=20)
        except subprocess.TimeoutExpired:
            self.sampler.terminate()
        self.mem.close()
        self.log.close()
        return False


def raso(s):
    doc, _, _ = Q.build_corpus_for(s.server, 4096)
    reps = []
    for i in range(3):
        r = s.server._post("/v1/chat/completions", {
            "model": f"noite-{s.model}", "max_tokens": 192, "temperature": 1.0, "seed": i, "stream": False,
            "cache_prompt": False, "messages": [
                {"role": "system", "content": "Answer from the briefing."},
                {"role": "user", "content": neutral(doc) + FC.QUESTION_BLOCK}]})
        t = r["timings"]
        reps.append((round(t["prompt_per_second"], 1), round(t["predicted_per_second"], 1), t["prompt_n"]))
    return {"reps": reps, "leitura_tps": statistics.median(x[0] for x in reps),
            "geracao_tps": statistics.median(x[1] for x in reps)}


def mensagens(s, alvo):
    big, _, _ = Q.build_corpus_for(s.server, alvo)
    return [{"role": "system", "content": SYSTEM}, {"role": "user", "content": neutral(big) + FC.QUESTION_BLOCK}]


def cheio(s, alvo):
    msgs = mensagens(s, alvo)
    t0 = time.monotonic()
    r = s.server.chat(msgs, max_tokens=8192, temperature=1.0, seed=1)
    obj, _ = Q.parse_json_reply(r["content"])
    notas = [(p["key"], Q.grade_probe(p, (obj or {}).get(p["key"]))) for p in FC.PROBES]
    t = r["timings"]
    out = {"exatas": sum(g == "exact" for _, g in notas), "de": len(notas),
           "erradas": [n for n in notas if n[1] != "exact"], "prompt_n": t["prompt_n"],
           "leitura_tps": round(t["prompt_per_second"], 1), "primeiro_token_s": round(t["prompt_ms"] / 1000),
           "geracao_tps": round(t["predicted_per_second"], 1), "saida": t["predicted_n"],
           "fim": r["finish_reason"], "parede_s": round(time.monotonic() - t0)}
    msgs.append({k: v for k, v in r["parsed_message"].items() if k in ("role", "content", "reasoning_content") and v})
    msgs.append({"role": "user", "content": "Which file must never be edited? Reply with the filename only."})
    r2 = s.server.chat(msgs, max_tokens=1024, temperature=1.0, seed=1)
    t2 = r2["timings"]
    out["segundo_turno"] = {"resposta": r2["content"].strip()[:60], "processados": t2["prompt_n"],
                            "do_cache": t2["cache_n"], "geracao_tps": round(t2["predicted_per_second"], 1)}
    return out


def main():
    name, runtime, model, modo, raw = sys.argv[1:6]
    extra = [a for a in raw.split(";") if a]
    C.OUT.mkdir(parents=True, exist_ok=True)
    if C.llama_procs():
        raise SystemExit("ja ha um llama-server ativo; nada foi carregado")
    idle = C.sample(os.getpid())
    row = {"name": name, "runtime": runtime, "modelo": model, "modo": modo, "opcoes": extra,
           "repouso": {k: idle[k] for k in ("vram_dedicated_mib", "vram_shared_mib", "commit_gib", "physical_used_gib")}}
    estado = C.OUT / f"estado-{name}"
    marca = 0
    tipo, _, n = modo.partition(":")
    alvo = int(n) if n else 0
    try:
        if tipo == "restaurado":
            estado.mkdir(exist_ok=True)
            ext = [*extra, "--slot-save-path", str(estado) + os.sep]
            # Tokens crus e continuacao exata: um modelo com estado recorrente nao volta atras, entao
            # qualquer divergencia (modelo de chat, resposta cortada) faria reler tudo e invalidaria o teste.
            with Servidor(name + "-fonte", runtime, model, ext) as s:
                big, _, _ = Q.build_corpus_for(s.server, alvo)
                toks = s.server._post("/tokenize", {"content": neutral(big)}, timeout=600)["tokens"]
                extra_toks = s.server._post("/tokenize", {"content": "\n" + " ".join(["Continue the briefing."] * 24)})["tokens"][:64]
                r = s.server._post("/completion", {"prompt": toks, "n_predict": 0, "cache_prompt": True, "id_slot": 0})
                row["fonte"] = {"tokens": len(toks), "processados": (r.get("timings") or {}).get("prompt_n")}
                row["salvo"] = post("/slots/0?action=save", {"filename": "cheio.bin"})
                row["contaminada"] = s.contaminada
            time.sleep(6)
            with Servidor(name, runtime, model, ext) as s:
                row["carga_s"] = s.load_s
                row["restaurado"] = post("/slots/0?action=restore", {"filename": "cheio.bin"})
                # 64 tokens (mais de 32) sobre o estado cheio: o pool aloca no tamanho maximo
                r = s.server._post("/completion", {"prompt": toks + extra_toks, "n_predict": 1, "cache_prompt": True, "id_slot": 0})
                t = r["timings"]
                row["passo_curto"] = {"processados": t["prompt_n"], "do_cache": t.get("cache_n")}
                if (t.get("cache_n") or 0) < 0.9 * len(toks):
                    raise RuntimeError(f"estado nao reaproveitado: {row['passo_curto']}")
                post("/slots/0?action=erase", {})
                marca = s.linhas()
                row["raso"] = raso(s)
                row["cheio"] = cheio(s, alvo)
                row["contaminada"] = row["contaminada"] or s.contaminada
        else:
            with Servidor(name, runtime, model, extra) as s:
                row["carga_s"] = s.load_s
                row["raso"] = raso(s)
                marca = s.linhas()
                if tipo == "cheio":
                    row["cheio"] = cheio(s, alvo)
                row["contaminada"] = s.contaminada
    except Exception as exc:  # a etapa falha, a noite continua
        row["error"] = f"{type(exc).__name__}: {exc}"[:400]
    finally:
        if estado.exists():
            for f in estado.iterdir():
                f.unlink()
            estado.rmdir()
    amostras = []
    mem = C.OUT / f"mem-{name}.jsonl"
    if mem.exists():
        for line in mem.read_text(encoding="utf-8", errors="replace").splitlines():
            try:
                amostras.append(json.loads(line))
            except ValueError:
                pass

    def pico(k):
        v = [a[k] for a in amostras if a.get(k) is not None]
        return max(v) if v else None

    p = {k: pico(k) for k in ("vram_dedicated_mib", "vram_shared_mib", "process_vram_mib", "process_ws_gib",
                              "process_private_gib", "commit_gib", "physical_used_gib")}
    livre = [a["physical_free_gib"] for a in amostras if a.get("physical_free_gib") is not None]
    p["ram_livre_min_gib"] = round(min(livre), 2) if livre else None
    if p["commit_gib"] is not None:
        p["commit_delta_gib"] = round(p["commit_gib"] - row["repouso"]["commit_gib"], 2)
    if p["vram_shared_mib"] is not None:
        p["margem_compartilhada_mib"] = round(p["vram_shared_mib"] - row["repouso"]["vram_shared_mib"])
    row["pico"], row["crescimento"] = p, C.growth(amostras, marca)
    with open(C.OUT / "medidas.jsonl", "a", encoding="utf-8") as fh:
        fh.write(json.dumps(row) + "\n")
    print(json.dumps({k: v for k, v in row.items() if k != "opcoes"}), flush=True)
    raise SystemExit(1 if "error" in row else 0)


if __name__ == "__main__":
    main()
