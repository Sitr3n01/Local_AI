"""Repete duas vezes a melhor candidata profunda que passa os indicadores medidos.

--ver apenas lista a candidata e os casos. Nao altera configuracao de producao.
As repeticoes usam as mesmas opcoes e funcoes do primeiro caso, em servidores novos.
"""
import argparse
import ctypes
import datetime
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys

import comum as C
import noite as N


def candidata():
    valid = []
    for r in C.rows():
        if r.get("modelo") not in ("qwen38-q3", "qwen38-iq4") or "-rep" in r["name"]:
            continue
        if r.get("modo") != "cheio:46000" or r.get("error") or r.get("contaminada"):
            continue
        q, p = r.get("cheio") or {}, r.get("pico") or {}
        if (q.get("exatas") == q.get("de") == 12 and q.get("geracao_tps", 0) >= 12
                and p.get("process_vram_mib") is not None and p["process_vram_mib"] <= 12288
                and p.get("margem_compartilhada_mib") is not None and p["margem_compartilhada_mib"] < 400
                and p.get("ram_livre_min_gib", 0) >= 2):
            valid.append(r)
    if not valid:
        raise SystemExit("Nenhuma candidata atende aos indicadores medidos; nada foi carregado.")
    return max(valid, key=lambda r: r["cheio"]["geracao_tps"])


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--ver", action="store_true")
    args = ap.parse_args()
    chosen = candidata()
    stages = [N.med("qwen", chosen["name"] + f"-rep{n}", chosen["runtime"], chosen["modelo"],
                    "cheio:46000", *chosen["opcoes"], minutos=15) for n in (2, 3)]
    if args.ver:
        print("Candidata:", chosen["name"])
        for stage in stages:
            print("feito" if C.done(stage["nome"]) else "falta", stage["nome"])
        return
    if C.llama_procs() or any((C.OUT / p).exists() for p in ("noite.pid", "qwen-complemento.pid")):
        raise SystemExit("Outro modelo ou roteiro ativo; nada foi carregado.")
    pid = C.OUT / "qwen-repeticoes.pid"
    with pid.open("x", encoding="utf-8") as f:
        f.write(str(os.getpid()))
    record = {"inicio": datetime.datetime.now().astimezone().isoformat(),
              "script_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              "motivo": "n=3 no ponto que decide a viabilidade de desempenho/memoria, conforme o plano",
              "candidata": chosen, "casos": [stage["nome"] for stage in stages],
              "limite": "nao certifica o total de 24 GiB com cache ativo nem a suite de codigo"}
    (C.OUT / "proveniencia-qwen-repeticoes-20261126.json").write_text(
        json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    ctypes.windll.kernel32.SetThreadExecutionState(0x80000000 | 0x00000001)
    try:
        C.say("grupo qwen-repeticoes: " + chosen["name"])
        if N.rodar(stages, None):
            C.say("QWEN_REPETICOES_CONCLUIDAS")
    finally:
        ctypes.windll.kernel32.SetThreadExecutionState(0x80000000)
        pid.unlink(missing_ok=True)
        subprocess.run([sys.executable, "-B", str(C.HERE / "resumo.py")], cwd=C.HERE)


if __name__ == "__main__":
    main()
