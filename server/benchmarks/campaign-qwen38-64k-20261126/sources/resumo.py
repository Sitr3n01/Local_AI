"""Le os resultados e escreve resultados/RESUMO.md com as contas e os criterios do plano."""
import comum as C

TOTAL_GIB, CACHE_GIB = 24.0, 4.0


def ultimo(linhas):
    d = {}
    for r in linhas:
        if "error" in r or r.get("contaminada"):
            d.setdefault(r["name"], r)
        else:
            d[r["name"]] = r
    return d


def par_ppl(p, base, a, b):
    x, y = p.get(f"{base}-{a}"), p.get(f"{base}-{b}")
    if not x or not y or "ppl" not in x or "ppl" not in y:
        return None
    folga = x["erro"] + y["erro"]
    return f"| {base} | {a}: {x['ppl']:.3f} | {b}: {y['ppl']:.3f} | {y['ppl'] - x['ppl']:+.3f} | " \
           f"{'ok' if y['ppl'] - x['ppl'] <= folga else 'PIOR QUE O ERRO'} |"


def linha(r):
    if "error" in r:
        return f"| {r['name']} | ERRO: {r['error'][:90]} | | | | | | |"
    p, g, c = r["pico"], r["crescimento"], r.get("cheio")
    raso = r.get("raso", {})
    problemas = []
    if (p.get("margem_compartilhada_mib") or 0) > C.SHARED_MARGIN_MIB:
        problemas.append("vazou VRAM")
    if p.get("ram_livre_min_gib") is not None and p["ram_livre_min_gib"] < C.RAM_MIN_GIB:
        problemas.append("RAM < 2")
    if p.get("commit_delta_gib") and p["commit_delta_gib"] + CACHE_GIB > TOTAL_GIB:
        problemas.append("passa de 24 GiB")
    if g.get("serie_do_pool"):
        problemas.append("serie de 5%")
    if c and c["exatas"] < c["de"]:
        problemas.append(f"retencao {c['exatas']}/{c['de']}")
    if r.get("contaminada"):
        problemas.append("CONTAMINADA")
    fundo = f"{c['leitura_tps']}/{c['geracao_tps']}, {c['primeiro_token_s'] // 60} min" if c else "-"
    return (f"| {r['name']} | {raso.get('leitura_tps', '-')}/{raso.get('geracao_tps', '-')} | {fundo} | "
            f"{(p.get('process_vram_mib') or 0) / 1024:.1f} | {p.get('margem_compartilhada_mib')} | "
            f"{p.get('commit_delta_gib')} | {g.get('crescimento_gib')} | {', '.join(problemas) or 'ok'} |")


def main():
    m, p = ultimo(C.rows()), ultimo(C.rows("ppl.jsonl"))
    out = ["# Resumo dos testes da noite", ""]
    pares = [par_ppl(p, b, "b10549", "b12676") for b in
             ("ppl-gemma", "ppl-qwen38", "ppl-qwen36-cpu8", "ppl-qwen36-cpu40")]
    pares.append(par_ppl(p, "ppl-inkling", "b12649", "b12676"))
    pares = [x for x in pares if x]
    if pares:
        out += ["## Perplexidade (menor e melhor)", "", "| Caso | Antes | Depois | Diferenca | Veredito |",
                "|---|---|---|---:|---|", *pares, ""]
    falhas = [r for r in p.values() if "error" in r]
    out += [f"- falhou: {r['name']}: {r['error'][:160]}" for r in falhas] + ([""] if falhas else [])
    if m:
        out += ["## Medidas", "", "Velocidade em t/s (leitura/geracao). Commit = pico menos repouso, sem cache de prompt.", "",
                "| Etapa | Raso | Cheio e 1o token | VRAM proc. GiB | Compart. MiB | Commit GiB | Cresceu GiB | Veredito |",
                "|---|---|---|---:|---:|---:|---:|---|", *(linha(r) for r in m.values()), ""]
    if not m and not p:
        out += ["Nenhum resultado ainda."]
    C.OUT.mkdir(parents=True, exist_ok=True)
    (C.OUT / "RESUMO.md").write_text("\n".join(out) + "\n", encoding="utf-8")
    print("\n".join(out))


if __name__ == "__main__":
    main()
