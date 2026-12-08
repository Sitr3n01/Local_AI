"""Gera tokens.css a partir de tokens.json (Pergaminho).

Uso: python -I design/pergaminho/build_tokens.py
Saída: design/pergaminho/tokens.css. Não edite o .css à mão: edite tokens.json e rode de novo.

Tema claro em :root. Aliases preservam os nomes dos componentes e expõem
os tokens da referência. Não há paleta escura inventada.
"""

import json
import pathlib

HERE = pathlib.Path(__file__).resolve().parent
OTHER_FAMILIES = ("spacing", "radius", "layout")


def themed(tokens, theme, first):
    lines = []
    for tok in tokens:
        value = tok["value"]
        if isinstance(value, str):
            if theme == first:
                lines.append(f"  --{tok['name']}: {value};")
        elif theme in value:
            lines.append(f"  --{tok['name']}: {value[theme]};")
    return lines


def main():
    t = json.loads((HERE / "tokens.json").read_text(encoding="utf-8"))
    themes = [th["id"] for th in t["color"]["themes"]]
    first = themes[0]
    colors = t["color"]["tokens"]
    shadows = t.get("shadow", {}).get("tokens", [])

    out = ["/* Pergaminho — generated from tokens.json (build_tokens.py) */", ":root {"]
    out += themed(colors, first, first) + themed(shadows, first, first)
    for name, value in t.get("aliases", {}).items():
        out.append(f"  --{name}: {value};")
    for family in OTHER_FAMILIES:
        for tok in t.get(family, {}).get("tokens", []):
            out.append(f"  --{tok['name']}: {tok['value']};")
    for key, stack in t["type"]["families"].items():
        out.append(f"  --font-{key}: {stack};")
    out.append("}")

    for theme in themes[1:]:
        body = themed(colors, theme, first) + themed(shadows, theme, first)
        body.append(f"  color-scheme: {theme};")
        out.append(f"@media (prefers-color-scheme: {theme}) {{")
        out.append(f'  :root:not([data-theme="{first}"]) {{')
        out += ["  " + line for line in body]
        out.append("  }")
        out.append("}")
        out.append(f':root[data-theme="{theme}"] {{')
        out += body
        out.append("}")
    out.append(f':root[data-theme="{first}"] {{ color-scheme: {first}; }}')

    for group in t["type"]["groups"]:
        family = group["family"]
        for style in group["styles"]:
            decl = [f"font-family: var(--font-{style.get('family', family)})",
                    f"font-size: {style['fontSize']}",
                    f"line-height: {style['lineHeight']}",
                    f"font-weight: {style['fontWeight']}"]
            if "letterSpacing" in style:
                decl.append(f"letter-spacing: {style['letterSpacing']}")
            out.append(f".t-{style['name']} {{ {'; '.join(decl)}; }}")

    (HERE / "tokens.css").write_text("\n".join(out) + "\n", encoding="utf-8")
    print(f"tokens.css: {len(colors)} cores, {len(themes)} temas")


if __name__ == "__main__":
    main()
