"""Draws the README architecture diagram as two SVGs, one per GitHub theme.

    python -I docs/images/architecture.py

Writes architecture-dark.svg and architecture-light.svg next to this file. The README shows
them through <picture>, so GitHub picks the one that matches the reader's theme. Edit the
boxes and edges below, run the script again and commit the three files together.
"""
from pathlib import Path
from xml.sax.saxutils import escape

W, H = 1220, 780
MONO = "ui-monospace, SFMono-Regular, 'SF Mono', Menlo, Consolas, 'Liberation Mono', monospace"

THEMES = {
    "dark": {
        "bg": "#0d1117", "border": "#30363d",
        "node_fill": "#161b22", "node_stroke": "#c9d1d9", "text": "#e6edf3", "muted": "#8b949e",
        "app": "#d2a8ff", "app_fill": "rgba(210,168,255,0.07)",
        "server": "#39c5bb", "server_fill": "rgba(57,197,187,0.07)",
        "edge": "#8b949e", "label_fill": "#21262d", "label_stroke": "#30363d", "label_text": "#c9d1d9",
    },
    "light": {
        "bg": "#ffffff", "border": "#d0d7de",
        "node_fill": "#ffffff", "node_stroke": "#1f2328", "text": "#1f2328", "muted": "#59636e",
        "app": "#8250df", "app_fill": "rgba(130,80,223,0.06)",
        "server": "#0e8a83", "server_fill": "rgba(14,138,131,0.06)",
        "edge": "#59636e", "label_fill": "#f6f8fa", "label_stroke": "#d0d7de", "label_text": "#1f2328",
    },
}

# Frames: x, y, width, height, title, color key.
FRAMES = [
    (30, 150, 290, 600, "Local AI app · one GPU slot, FIFO", "app"),
    (590, 150, 600, 450, "server · 127.0.0.1 only", "server"),
]

# Boxes: id -> (x, y, width, height, title, subtitle lines).
BOXES = {
    "tray": (60, 200, 230, 76, "Tray and server panel", ["load models, start the server"]),
    "chat": (60, 330, 230, 76, "Chat", ["Llama Chat"]),
    "agents": (60, 460, 230, 96, "Agents over ACP", ["OpenCode · Claude Agent", "Codex"]),
    "memory": (60, 640, 230, 90, "Personal memory", ["SQLite + FTS5 + audit"]),
    "clients": (370, 392, 190, 156, "Other clients", ["Codex · OpenCode", "Claude Local", "cloud agent +", "cia-mcp-inference"]),
    "mcp": (615, 196, 180, 68, "cia-mcp", ["read-only"]),
    "control": (860, 186, 200, 88, "cia-edge", ["control :18091", "+ admin pipe"]),
    "monitor": (615, 300, 180, 68, "cia-monitor", [":18095"]),
    "data": (615, 420, 180, 76, "cia-edge", ["data :18090"]),
    "swap": (835, 420, 150, 76, "llama-swap", [":19292"]),
    "llama": (1015, 420, 150, 76, "llama-server", ["ROCm"]),
    "central": (615, 642, 200, 76, "central-mcp", ["read-only bridge"]),
    "unsloth": (370, 34, 190, 68, "Unsloth", ["train / export"]),
    "gate": (760, 42, 170, 52, "Promotion gate", []),
    "gguf": (1010, 42, 160, 52, "Qualified GGUF", []),
}

# Edges: polyline points, label (or None), label position, dashed.
EDGES = [
    ([(290, 224), (334, 224), (334, 122), (1030, 122), (1030, 186)], "load · swap · unload", (585, 122), False),
    ([(290, 254), (352, 254), (352, 334), (615, 334)], "reads", (480, 334), True),
    ([(290, 368), (570, 368), (570, 440), (615, 440)], None, None, False),
    ([(560, 462), (615, 462)], None, None, False),
    ([(290, 492), (362, 492), (362, 572), (580, 572), (580, 482), (615, 482)], None, None, False),
    ([(290, 530), (340, 530), (340, 668), (615, 668)], "MCP over stdio", (478, 668), False),
    ([(615, 700), (290, 700)], "asks you on every read · named pipe", (452, 700), False),
    ([(795, 230), (860, 230)], None, None, False),
    ([(795, 334), (818, 334), (818, 252), (860, 252)], None, None, False),
    ([(795, 458), (835, 458)], None, None, False),
    ([(985, 458), (1015, 458)], None, None, False),
    ([(560, 68), (760, 68)], None, None, False),
    ([(930, 68), (1010, 68)], None, None, False),
    ([(1090, 94), (1090, 420)], "weights", (1090, 330), False),
]

FOOTNOTE = ["cia-supervisor: Job Object containment, restart backoff",
            "keys in Windows Credential Manager, never in files or logs"]


def svg(theme: str) -> str:
    t = THEMES[theme]
    out = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{W}" height="{H}" viewBox="0 0 {W} {H}" '
        f'role="img" aria-labelledby="title desc">',
        '<title id="title">Local AI architecture</title>',
        '<desc id="desc">The app (tray, chat, agents and personal memory) and other clients reach the server '
        'only on 127.0.0.1: cia-edge on :18090 hands requests to llama-swap and llama-server on ROCm; the '
        'tray and cia-mcp use the control port and the admin pipe; agents read memory through central-mcp, '
        'which asks on every read; models reach llama-server only through the promotion gate.</desc>',
        '<defs>',
        f'<marker id="arrow" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="8" markerHeight="8" '
        f'orient="auto-start-reverse"><path d="M0,0 L10,5 L0,10 z" fill="{t["edge"]}"/></marker>',
        '</defs>',
        f'<rect x="0.5" y="0.5" width="{W - 1}" height="{H - 1}" rx="14" fill="{t["bg"]}" stroke="{t["border"]}"/>',
        f'<g font-family="{escape(MONO)}">',
    ]
    for x, y, w, h, title, key in FRAMES:
        out.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{t[key + "_fill"]}" '
                   f'stroke="{t[key]}" stroke-width="1.5"/>')
        out.append(f'<text x="{x + w / 2}" y="{y + 24}" text-anchor="middle" font-size="14" '
                   f'fill="{t[key]}">{escape(title)}</text>')
    fx, fy, fw, fh, _, _ = FRAMES[1]
    for i, line in enumerate(FOOTNOTE):
        out.append(f'<text x="{fx + fw / 2}" y="{fy + fh - 34 + i * 18}" text-anchor="middle" font-size="12" '
                   f'fill="{t["muted"]}">{escape(line)}</text>')
    for points, label, at, dashed in EDGES:
        d = " ".join(f"{x},{y}" for x, y in points)
        dash = ' stroke-dasharray="4 4"' if dashed else ""
        out.append(f'<polyline points="{d}" fill="none" stroke="{t["edge"]}" stroke-width="1.5"{dash} '
                   f'marker-end="url(#arrow)"/>')
    for x, y, w, h, title, sub in BOXES.values():
        out.append(f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="6" fill="{t["node_fill"]}" '
                   f'stroke="{t["node_stroke"]}" stroke-width="1.5"/>')
        lines = 1 + len(sub)
        top = y + h / 2 - (lines - 1) * 9.5
        out.append(f'<text x="{x + w / 2}" y="{top + 5}" text-anchor="middle" font-size="15" font-weight="600" '
                   f'fill="{t["text"]}">{escape(title)}</text>')
        for i, line in enumerate(sub):
            out.append(f'<text x="{x + w / 2}" y="{top + 5 + (i + 1) * 19}" text-anchor="middle" font-size="13" '
                       f'fill="{t["muted"]}">{escape(line)}</text>')
    for points, label, at, dashed in EDGES:
        if not label:
            continue
        lx, ly = at
        width = 8 * len(label) + 16
        out.append(f'<rect x="{lx - width / 2}" y="{ly - 11}" width="{width}" height="22" rx="11" '
                   f'fill="{t["label_fill"]}" stroke="{t["label_stroke"]}"/>')
        out.append(f'<text x="{lx}" y="{ly + 4.5}" text-anchor="middle" font-size="12.5" '
                   f'fill="{t["label_text"]}">{escape(label)}</text>')
    out += ["</g>", "</svg>", ""]
    return "\n".join(out)


if __name__ == "__main__":
    here = Path(__file__).resolve().parent
    for name in THEMES:
        (here / f"architecture-{name}.svg").write_text(svg(name), encoding="utf-8", newline="\n")
        print(f"architecture-{name}.svg")
