"""Roteiro da noite. Retomavel: pula toda etapa que ja tem resultado valido.

  python noite.py --ver                                 mostra as etapas; nao carrega nada
  python noite.py --grupos runtime,inkling --ate 07:30  roda; nao comeca etapa depois das 07:30
  python noite.py --grupos qwen --as 01:00              espera ate 01:00

Guardas: nao comeca com outro llama ativo (espera ate 3 h), com VRAM ociosa acima de
4700 MiB, e encerra a etapa se a RAM livre ficar < 2 GiB ou o commit livre < 3 GiB por 20 s.
Segura a suspensao do Windows so enquanto roda. Nao altera o servidor de producao.
"""
import argparse
import ctypes
import datetime
import os
import subprocess
import sys
import time

import comum as C

SEP = ";"
GRUPOS = ("runtime", "inkling", "qwen", "gemma")


def med(grupo, nome, runtime, modelo, modo, *opcoes, minutos):
    return {"grupo": grupo, "nome": nome, "min": minutos, "arq": "medidas.jsonl",
            "cmd": ["medir.py", nome, runtime, modelo, modo, SEP.join(opcoes)]}


def ppl(nome, runtime, modelo, *opcoes, minutos=4):
    return {"grupo": "runtime", "nome": nome, "min": minutos, "arq": "ppl.jsonl",
            "cmd": ["perplexidade.py", nome, runtime, modelo, SEP.join(opcoes)]}


I64 = ["--ctx-size", "65536", "--ubatch-size", "512", "--n-cpu-moe", "6"]
I128 = ["--ctx-size", "131072", "--ubatch-size", "512", "-ot", C.INKLING_ENDS]
Q64 = ["--ctx-size", "65536", "--ubatch-size", "288"]
G256 = ["--ctx-size", "262144", "--ubatch-size", "512", *C.kv("q4_0")]


def etapas():
    e = []
    # 1. Runtime: o novo carrega os modelos e da o mesmo numero que o antigo?
    for rt in ("b10549", "b12676"):
        e.append(ppl(f"ppl-gemma-{rt}", rt, "gemma"))
        e.append(ppl(f"ppl-qwen38-{rt}", rt, "qwen38-q3", *C.ffn_cpu(4)))
        e.append(ppl(f"ppl-qwen36-cpu8-{rt}", rt, "qwen36", "--n-cpu-moe", "8"))
        e.append(ppl(f"ppl-qwen36-cpu40-{rt}", rt, "qwen36", "--n-cpu-moe", "40", minutos=8))
    for rt in ("b12649", "b12676"):
        e.append(ppl(f"ppl-inkling-{rt}", rt, "inkling", "--n-cpu-moe", "6"))
    # 1b. Contas de verdade na CPU. Sem isto o llama.cpp manda para a GPU todo lote de 32 tokens ou mais,
    #     mesmo com o peso na RAM, e o grupo acima nao exercita a CPU (cpu8 e cpu40 deram valores identicos).
    for rt in ("b10549", "b12649", "b12676"):
        e.append(ppl(f"ppl-qwen36-cpu40-nopo-{rt}", rt, "qwen36", "--n-cpu-moe", "40", "--no-op-offload", minutos=12))
    for rt in ("b10549", "b12676"):
        e.append(ppl(f"ppl-qwen38-cpu10-nopo-{rt}", rt, "qwen38-q3", *C.ffn_cpu(10), "--no-op-offload", minutos=12))
    for rt in ("b12649", "b12676"):
        e.append(ppl(f"ppl-inkling-cpu24-nopo-{rt}", rt, "inkling", "--n-cpu-moe", "24", "--no-op-offload", minutos=12))
    # 1c. Um token por vez, como na geracao real: a CPU usa outras rotinas que no lote. 6 trechos bastam.
    um = ["-ub", "1", "--chunks", "6"]
    for rt in ("b10549", "b12649", "b12676"):
        e.append(ppl(f"ppl-qwen36-cpu40-um-{rt}", rt, "qwen36", "--n-cpu-moe", "40", *um, minutos=10))
    for rt in ("b12649", "b12676"):
        e.append(ppl(f"ppl-inkling-cpu24-um-{rt}", rt, "inkling", "--n-cpu-moe", "24", *um, minutos=10))
    # 2. Inkling: o KV em f16 acaba com o crescimento? E o estado restaurado?
    e.append(med("inkling", "E1-64k-f16", "b12676", "inkling", "cheio:46000", *I64, *C.kv("f16"), minutos=15))
    e.append(med("inkling", "E2-64k-q8", "b12676", "inkling", "cheio:46000", *I64, *C.kv("q8_0"), minutos=15))
    e.append(med("inkling", "E3-128k-f16", "b12676", "inkling", "cheio:112000", *I128, *C.kv("f16"), minutos=40))
    e.append(med("inkling", "E4-128k-q8-restaurado", "b12676", "inkling", "restaurado:112000",
                 *I128, *C.kv("q8_0"), minutos=80))
    # 3. Qwen 3.8 em 64k: varredura rasa de quantos blocos vao para a CPU.
    for m, blocos in (("qwen38-q3", (4, 10, 16, 20)), ("qwen38-iq4", (4, 16, 22, 26))):
        for n in blocos:
            e.append(med("qwen", f"Q-{m}-64k-q4-cpu{n}", "b12676", m, "raso", *Q64, *C.kv("q4_0"), *C.ffn_cpu(n), minutos=4))
    # 4. Gemma em 256k.
    e.append(med("gemma", "G-256k-raso", "b12676", "gemma", "raso", *G256, minutos=3))
    e.append(med("gemma", "G-256k-200k", "b12676", "gemma", "cheio:200000", *G256, minutos=25))
    # Controles: o runtime de producao do Gemma (u10225) e o dos Qwen (b10549), nas mesmas condicoes.
    e.append(med("gemma", "G-256k-200k-u10225", "u10225", "gemma", "cheio:200000", *G256, minutos=25))
    e.append(med("gemma", "G-256k-200k-b10549", "b10549", "gemma", "cheio:200000", *G256, minutos=25))
    return e


def qwen_cheio():
    """Depois da varredura: contexto cheio so na melhor distribuicao que nao transborda, por arquivo."""
    e = []
    for m in ("qwen38-q3", "qwen38-iq4"):
        ok = []
        for r in C.rows():
            if r.get("modelo") == m and r.get("modo") == "raso" and "raso" in r and not r.get("contaminada"):
                if (r["pico"].get("margem_compartilhada_mib") or 9999) <= C.SHARED_MARGIN_MIB:
                    ok.append((r["raso"]["geracao_tps"], r))
        if not ok:
            continue
        melhor = max(ok, key=lambda x: x[0])[1]
        e.append(med("qwen", melhor["name"] + "-46k", "b12676", m, "cheio:46000", *melhor["opcoes"], minutos=12))
    return e


def guardado(cmd, log):
    proc = subprocess.Popen(cmd, stdout=log, stderr=subprocess.STDOUT, cwd=str(C.HERE))
    baixo = 0
    while proc.poll() is None:
        time.sleep(5)
        ram, commit = C.memory_free()
        baixo = baixo + 1 if ram < C.RAM_MIN_GIB or commit < C.COMMIT_MIN_GIB else 0
        if baixo >= 4:
            subprocess.run(["taskkill", "/PID", str(proc.pid), "/T", "/F"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            proc.wait(timeout=60)
            return f"MEMORIA_BAIXA (RAM {ram:.1f}, commit {commit:.1f} GiB)"
    return proc.returncode


def horario(texto):
    hh, mm = map(int, texto.split(":"))
    agora = datetime.datetime.now()
    alvo = agora.replace(hour=hh, minute=mm, second=0, microsecond=0)
    return alvo if alvo > agora else alvo + datetime.timedelta(days=1)


def rodar(lista, fim):
    for et in lista:
        if C.done(et["nome"], et["arq"]):
            continue
        if fim and datetime.datetime.now() + datetime.timedelta(minutes=et["min"]) > fim:
            C.say(f"sem tempo ate {fim:%H:%M}: {et['nome']} (~{et['min']} min) fica para depois")
            continue
        esperou = 0
        while C.llama_procs():
            if esperou >= 3 * 3600:
                C.say("outro llama ocupou a GPU por 3 h; desistindo")
                return False
            time.sleep(60)
            esperou += 60
        vram = C.sample(os.getpid())["vram_dedicated_mib"]
        if vram > C.VRAM_IDLE_MAX_MIB:
            C.say(f"VRAM_OCUPADA: {et['nome']} pulada ({vram:.0f} MiB em uso, limite {C.VRAM_IDLE_MAX_MIB})")
            continue
        C.say(f"inicio: {et['nome']} (~{et['min']} min, VRAM ociosa {vram:.0f} MiB)")
        with open(C.OUT / "saida.log", "a", encoding="utf-8") as log:
            rc = guardado([sys.executable, "-B", str(C.HERE / et["cmd"][0]), *et["cmd"][1:]], log)
        C.say(f"fim: {et['nome']} (rc={rc})")
        time.sleep(8)
    return True


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--grupos", default="")
    ap.add_argument("--as", dest="inicio", default="")
    ap.add_argument("--ate", default="")
    ap.add_argument("--ver", action="store_true")
    a = ap.parse_args()
    if a.ver or not a.grupos:
        for g in GRUPOS:
            es = [x for x in etapas() if x["grupo"] == g]
            print(f"{g}: {len(es)} etapas, ~{sum(x['min'] for x in es)} min")
            for x in es:
                print("   ", "feito" if C.done(x["nome"], x["arq"]) else "falta", x["nome"])
        print("llama ativo agora:", C.llama_procs())
        return
    grupos = [g.strip() for g in a.grupos.split(",") if g.strip()]
    ruins = [g for g in grupos if g not in GRUPOS]
    if ruins:
        raise SystemExit(f"grupo desconhecido: {ruins}; use {GRUPOS}")
    fim = horario(a.ate) if a.ate else None
    C.OUT.mkdir(parents=True, exist_ok=True)
    pid = C.OUT / "noite.pid"
    pid.write_text(str(os.getpid()))
    # Sobra de um E4 interrompido: o estado salvo tem varios GiB e nao e reaproveitado.
    for sobra in C.OUT.glob("estado-*"):
        for f in sobra.iterdir():
            f.unlink()
        sobra.rmdir()
    ctypes.windll.kernel32.SetThreadExecutionState(0x80000000 | 0x00000001)
    try:
        if a.inicio:
            alvo = horario(a.inicio)
            C.say(f"esperando ate {alvo:%d/%m %H:%M}")
            while datetime.datetime.now() < alvo:
                time.sleep(20)
            if a.ate:
                fim = horario(a.ate)
        for g in GRUPOS:
            if g not in grupos:
                continue
            C.say(f"grupo {g}")
            if not rodar([x for x in etapas() if x["grupo"] == g], fim):
                return
            if g == "qwen" and not rodar(qwen_cheio(), fim):
                return
        C.say("NOITE_CONCLUIDA")
    finally:
        ctypes.windll.kernel32.SetThreadExecutionState(0x80000000)
        pid.unlink(missing_ok=True)
        subprocess.run([sys.executable, "-B", str(C.HERE / "resumo.py")], cwd=str(C.HERE))


if __name__ == "__main__":
    main()
