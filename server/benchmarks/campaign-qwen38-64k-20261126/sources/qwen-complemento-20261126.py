"""Completa os testes de Qwen 64k previstos no plano; nao altera a producao.

--validar: valida as opcoes do complemento com --help, sem carregar modelo.
--ver: lista oito casos rasos de q8_0, quatro de fronteira e as selecoes profundas.
Sem opcoes: executa q8_0 raso e a fronteira Q3 de 12/14 blocos, depois mede 46k nas melhores configuracoes
q4_0/q8_0 que respeitam 12 GiB de VRAM e no maximo 700 MiB adicionais de
compartilhada. Prefere os casos abaixo dos 400 MiB exigidos pelo plano.
Mantem as guardas, a medicao e a retomada do roteiro original.
"""
import argparse
import ctypes
import datetime
import hashlib
import json
import os
import subprocess
import sys

import comum as C
import noite as N


def rasos():
    out = []
    for model, blocks in (("qwen38-q3", (4, 10, 16, 20)), ("qwen38-iq4", (4, 16, 22, 26))):
        for n in blocks:
            out.append(N.med("qwen", f"Q-{model}-64k-q8-cpu{n}", "b12676", model,
                             "raso", *N.Q64, *C.kv("q8_0"), *C.ffn_cpu(n), minutos=4))
    # Q3: 10 blocos mediu 14,1 t/s e 491 MiB adicionais; 16 mediu 12,1 t/s
    # e 143 MiB. Dois pontos intermediarios testam a fronteira sem varrer tudo.
    for kv, tag in (("q4_0", "q4"), ("q8_0", "q8")):
        for n in (12, 14):
            out.append(N.med("qwen", f"Q-qwen38-q3-64k-{tag}-cpu{n}", "b12676", "qwen38-q3",
                             "raso", *N.Q64, *C.kv(kv), *C.ffn_cpu(n), minutos=4))
    return out


def kv_of(row):
    args = row.get("opcoes", [])
    try:
        return args[args.index("--cache-type-k") + 1]
    except (ValueError, IndexError):
        return None


def selecionar():
    chosen, audit = [], []
    latest = {}
    for row in C.rows():
        if row.get("modo") == "raso" and row.get("runtime") == "b12676":
            latest[row["name"]] = row
    for model in ("qwen38-q3", "qwen38-iq4"):
        for kv in ("q4_0", "q8_0"):
            eligible, details = [], []
            for row in latest.values():
                if row.get("modelo") != model or kv_of(row) != kv:
                    continue
                mem = row.get("pico") or {}
                vram, shared, ram = (mem.get(k) for k in
                                    ("process_vram_mib", "margem_compartilhada_mib", "ram_livre_min_gib"))
                speed = (row.get("raso") or {}).get("geracao_tps")
                reasons = []
                if row.get("error") or row.get("contaminada"):
                    reasons.append("erro ou contaminacao")
                if vram is None or shared is None or ram is None or speed is None:
                    reasons.append("telemetria incompleta")
                else:
                    if vram > 12 * 1024:
                        reasons.append("VRAM > 12 GiB")
                    if shared > C.SHARED_MARGIN_MIB:
                        reasons.append("compartilhada > 700 MiB")
                    if ram < C.RAM_MIN_GIB:
                        reasons.append("RAM livre < 2 GiB")
                strict = not reasons and shared < 400
                details.append({"name": row["name"], "vram_mib": vram, "compartilhada_delta_mib": shared,
                                "ram_livre_gib": ram, "geracao_rasa_tps": speed,
                                "memoria_estrita_400_mib": strict, "exclusoes": reasons})
                if not reasons:
                    eligible.append((strict, speed, row))
            best = max(eligible, key=lambda item: (item[0], item[1]))[2] if eligible else None
            audit.append({"modelo": model, "kv": kv, "escolhida": best["name"] if best else None,
                          "candidatas": details})
            if best:
                chosen.append(N.med("qwen", best["name"] + "-46k", "b12676", model,
                                    "cheio:46000", *best["opcoes"], minutos=15))
    return chosen, audit


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--validar", action="store_true")
    parser.add_argument("--ver", action="store_true")
    args = parser.parse_args()
    if args.validar:
        for stage in rasos():
            _, _, runtime, model, _, options = stage["cmd"]
            command = C.server_args(runtime, model, options.split(";")) + ["--help"]
            result = subprocess.run(command, env=C.env_for(runtime), cwd=C.HERE,
                                    capture_output=True, text=True, encoding="utf-8",
                                    errors="replace", timeout=120, **C.NW)
            if result.returncode != 0:
                raise SystemExit(f"Opcao rejeitada em {stage['nome']}: {result.stderr[-400:]}")
            print("opcoes ok:", stage["nome"], flush=True)
        return
    if args.ver:
        for stage in rasos():
            print("feito" if C.done(stage["nome"]) else "falta", stage["nome"])
        for item in selecionar()[1]:
            print(json.dumps(item, ensure_ascii=False))
        return
    if C.llama_procs() or (C.OUT / "noite.pid").exists():
        raise SystemExit("Outro modelo ou roteiro ativo; nada foi carregado.")
    pid = C.OUT / "qwen-complemento.pid"
    with pid.open("x", encoding="utf-8") as f:
        f.write(str(os.getpid()))
    ctypes.windll.kernel32.SetThreadExecutionState(0x80000000 | 0x00000001)
    try:
        C.say("grupo qwen-complemento: KV q8_0 e selecao com teto de VRAM")
        if not N.rodar(rasos(), None):
            return
        stages, audit = selecionar()
        record = {"data": datetime.datetime.now().astimezone().isoformat(),
                  "criterio": "VRAM <= 12 GiB, RAM livre >= 2 GiB, compartilhada adicional <= 700 MiB; "
                              "prioriza < 400 MiB e depois maior mediana de geracao rasa",
                  "script_sha256": hashlib.sha256(open(__file__, "rb").read()).hexdigest(),
                  "selecoes": audit, "casos_profundos": [stage["nome"] for stage in stages]}
        (C.OUT / "selecao-qwen38-64k-20261126.json").write_text(
            json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        for stage in stages:
            C.say("selecao para 46k: " + stage["nome"])
        if N.rodar(stages, None):
            C.say("QWEN_COMPLEMENTO_CONCLUIDO")
    finally:
        ctypes.windll.kernel32.SetThreadExecutionState(0x80000000)
        pid.unlink(missing_ok=True)
        subprocess.run([sys.executable, "-B", str(C.HERE / "resumo.py")], cwd=C.HERE)


if __name__ == "__main__":
    main()
