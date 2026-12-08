"""Constantes e funcoes comuns dos testes da noite. Nao executa nada sozinho."""
import ctypes
import datetime
import json
import os
import statistics
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
OUT = HERE / "resultados"
REPO = Path(r"C:\IA\IA_local_server")
EVAL = REPO / "scripts" / "v2" / "eval"
TEL = REPO / "scripts" / "v2" / "Telemetry.ps1"
PORT = "19398"
NW = {"creationflags": subprocess.CREATE_NO_WINDOW}

_RT = Path(r"C:\IA\runtimes\llama.cpp")
RUNTIMES = {
    "b10549": _RT / "b10549-rocm-7.14",
    # Runtime de producao do Gemma, na pasta da Unsloth; nao traz llama-perplexity.exe.
    "u10225": Path("C:/Users/Sitr3n/.unsloth/llama.cpp/build/bin/Release"),
    "b12649": _RT / "b12649-mix-c7059d6-rocm-gfx120X",
    "b12676": _RT / "b12676-mix-c32dcc8-rocm-gfx120X",
}
_M = Path(r"C:\IA\models")
MODELS = {
    "inkling": _M / "Inkling-2-Mini-GGUF" / "Mainline_Support" / "Inkling-2-Mini-UD-IQ3_XXS.gguf",
    "gemma": _M / "gemma-4-12B-it-qat-GGUF" / "gemma-4-12B-it-qat-UD-Q4_K_XL.gguf",
    "qwen38-q3": _M / "Qwen3.8-27B-GGUF" / "Qwen3.8-27B-UD-Q3_K_XL.gguf",
    "qwen38-iq4": _M / "Qwen3.8-27B-GGUF" / "Qwen3.8-27B-UD-IQ4_XS.gguf",
    "qwen36": _M / "Qwen3.6-35B-A3B-GGUF" / "Qwen3.6-35B-A3B-UD-Q2_K_XL.gguf",
}

# Guardas. As mesmas reservas que o projeto usa na admissao, mais o limite de VRAM
# ociosa acima do qual as rodadas anteriores transbordaram ja no inicio.
RAM_MIN_GIB = 2.0
COMMIT_MIN_GIB = 3.0
VRAM_IDLE_MAX_MIB = 4700
SHARED_MARGIN_MIB = 700  # calibrado em 25/11 com 24 rodadas: sem vazamento 371-521, vazamento real a partir de 903

BUDGET_MSG = "Thinking budget reached. Stop analysing and write the final answer now."
COMMON = ["--host", "127.0.0.1", "--port", PORT, "--device", "ROCm0", "--split-mode", "none",
          "--gpu-layers", "99", "--flash-attn", "on", "--parallel", "1", "--cont-batching",
          "--no-context-shift", "--threads", "8", "--cache-ram", "0", "--no-cache-idle-slots",
          "--ctx-checkpoints", "32", "--checkpoint-min-step", "8192", "--jinja", "--warmup",
          "--metrics", "--no-webui", "--n-predict", "16384"]
THINK = ["--reasoning-budget", "6144", "--reasoning-budget-message", BUDGET_MSG]
PER_MODEL = {
    "inkling": ["--batch-size", "512", *THINK],
    "gemma": ["--batch-size", "2048", *THINK],
    "qwen38-q3": ["--batch-size", "2048"],
    "qwen38-iq4": ["--batch-size", "2048"],
    "qwen36": ["--batch-size", "2048", *THINK],
}
# Blocos 0-5 e 18-23 na CPU: 6-17 sao o loop e ficam na GPU (llama.cpp #32710).
INKLING_ENDS = r"blk\.([0-5]|1[89]|2[0-3])\.ffn_.*_exps\.=CPU"


def kv(tipo):
    return ["--cache-type-k", tipo, "--cache-type-v", tipo]


def ffn_cpu(n):
    """Ultimos n dos 64 blocos principais do Qwen 3.8 com o FFN na CPU."""
    blocos = "|".join(str(b) for b in range(64 - n, 64))
    return ["-ot", r"blk\.(%s)\.ffn_.*=CPU" % blocos] if n else []


def server_args(runtime, model, extra):
    return [str(RUNTIMES[runtime] / "llama-server.exe"), "--model", str(MODELS[model]),
            "--alias", f"noite-{model}", *COMMON, *PER_MODEL[model], *extra]


def env_for(runtime):
    d = str(RUNTIMES[runtime])
    return {**os.environ, "HIP_VISIBLE_DEVICES": "1", "LLAMA_ARG_FIT": "off",
            "PATH": d + r";C:\Windows\System32\downlevel;" + os.environ["PATH"]}


def ps(command):
    return ["powershell.exe", "-NoProfile", "-NonInteractive", "-Command", command]


def sample(pid):
    return json.loads(subprocess.check_output(
        ps(f". '{TEL}'; Get-V2MemorySample -ProcessId {pid} | ConvertTo-Json -Compress"),
        text=True, timeout=90, **NW))


def llama_procs():
    out = subprocess.check_output(["tasklist"], **NW).lower()
    return out.count(b"llama-server.exe") + out.count(b"llama-perplexit")


class _Mem(ctypes.Structure):
    _fields_ = [("length", ctypes.c_ulong), ("load", ctypes.c_ulong)] + [
        (n, ctypes.c_ulonglong) for n in ("total", "avail", "page_total", "page_avail",
                                          "virt_total", "virt_avail", "ext")]


def memory_free():
    """(RAM fisica livre, commit livre) em GiB."""
    m = _Mem()
    m.length = ctypes.sizeof(m)
    ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(m))
    return m.avail / 2**30, m.page_avail / 2**30


def say(text):
    OUT.mkdir(parents=True, exist_ok=True)
    line = f"{datetime.datetime.now():%d/%m %H:%M:%S} {text}"
    print(line, flush=True)
    with open(OUT / "noite.log", "a", encoding="utf-8") as fh:
        fh.write(line + "\n")


def rows(name="medidas.jsonl"):
    path = OUT / name
    if not path.exists():
        return []
    out = []
    for line in path.read_text(encoding="utf-8").splitlines():
        try:
            out.append(json.loads(line))
        except ValueError:
            pass
    return out


def done(name, file="medidas.jsonl"):
    """Ultima linha valida dessa etapa, ou None."""
    good = [r for r in rows(file) if r.get("name") == name and "error" not in r and not r.get("contaminada")]
    return good[-1] if good else None


def growth(samples, start=0):
    """Quanto a GPU cresceu a partir da amostra `start`, e se cresceu na serie de 5% do pool.

    Soma VRAM do processo e memoria compartilhada do adaptador. Degraus de 70 a 1500 MiB;
    a razao mediana entre degraus consecutivos perto de 1,05 e a assinatura do pool HIP.
    """
    seq = [s for s in samples[start:] if s.get("process_vram_mib") and s.get("vram_shared_mib") is not None]
    if len(seq) < 2:
        return {"amostras": len(seq)}
    s = [x["process_vram_mib"] + x["vram_shared_mib"] for x in seq]
    steps = [b - a for a, b in zip(s, s[1:]) if 70 < b - a < 1500]
    ratios = [b / a for a, b in zip(steps, steps[1:])]
    med = statistics.median(ratios) if len(ratios) >= 5 else None
    return {"amostras": len(seq), "crescimento_gib": round((max(s) - s[0]) / 1024, 2),
            "degraus": len(steps), "razao_mediana": round(med, 4) if med else None,
            "ultimo_degrau_mib": round(steps[-1]) if steps else None,
            "serie_do_pool": bool(med and len(steps) >= 10 and 1.03 <= med <= 1.08)}
