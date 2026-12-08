"""Gera icons/icon.png e icons/icon.ico a partir de icons/origem.png (o ícone escolhido pelo dono em 07/12).

- De 16 a 48 px (barra de título, bandeja, barra de tarefas): só a cabeça, sem a lâmpada (escolha
  do dono em 07/12). Nesses tamanhos a imagem inteira vira uma mancha e o rosto some.
- De 64 a 256 px (Alt+Tab, instalador, Explorer) e o icon.png: a imagem inteira.

O icon.ico vai no executável (recurso 32512) e no instalador. A janela e a bandeja pedem ao
Windows o tamanho exato (src/icons.rs), então cada lugar usa o quadro certo, sem ampliar o de 16.

Uso: python -I apps/desktop/icons/gen_icon.py   (requer Pillow)
"""
from collections import deque
from pathlib import Path

from PIL import Image

SMALL_SIZES = [16, 20, 24, 32, 40, 48]
LARGE_SIZES = [64, 96, 128, 256]
# A cabeça com a touca e o queixo, em pixels da origem (340 x 340).
HEAD_BOX = (50, 8, 332, 290)


def square(img: Image.Image) -> Image.Image:
    """Centraliza a imagem num quadrado transparente, sem cortar nada."""
    side = max(img.size)
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.paste(img, ((side - img.width) // 2, (side - img.height) // 2), img)
    return out


def only_largest_shape(img: Image.Image) -> Image.Image:
    """Apaga tudo que não toca a maior forma opaca: a lâmpada e os raios são formas soltas."""
    w, h = img.size
    alpha = img.getchannel("A").load()
    seen = bytearray(w * h)
    shapes = []
    for y in range(h):
        for x in range(w):
            if alpha[x, y] <= 8 or seen[y * w + x]:
                continue
            queue, points = deque([(x, y)]), []
            seen[y * w + x] = 1
            while queue:
                cx, cy = queue.popleft()
                points.append((cx, cy))
                for nx, ny in ((cx + 1, cy), (cx - 1, cy), (cx, cy + 1), (cx, cy - 1)):
                    if 0 <= nx < w and 0 <= ny < h and not seen[ny * w + nx] and alpha[nx, ny] > 8:
                        seen[ny * w + nx] = 1
                        queue.append((nx, ny))
            shapes.append(points)
    shapes.sort(key=len, reverse=True)
    out = img.copy()
    px = out.load()
    keep = bytearray(w * h)
    for x, y in shapes[0]:
        keep[y * w + x] = 1
    for y in range(h):
        for x in range(w):
            if not keep[y * w + x]:
                px[x, y] = (0, 0, 0, 0)
    return out


def main() -> None:
    here = Path(__file__).resolve().parent
    full = square(Image.open(here / "origem.png").convert("RGBA"))
    head = square(only_largest_shape(full).crop(HEAD_BOX))
    full.resize((256, 256), Image.LANCZOS).save(here / "icon.png", optimize=True)
    # Cada tamanho sai direto da sua fonte, para os pequenos não perderem nitidez num redimensionamento em cadeia.
    frames = [head.resize((s, s), Image.LANCZOS) for s in SMALL_SIZES]
    frames += [full.resize((s, s), Image.LANCZOS) for s in LARGE_SIZES]
    sizes = SMALL_SIZES + LARGE_SIZES
    frames[-1].save(here / "icon.ico", sizes=[(s, s) for s in sizes], append_images=frames[:-1])


if __name__ == "__main__":
    main()
