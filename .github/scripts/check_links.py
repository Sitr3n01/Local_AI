"""Checks that every relative link in the repository's Markdown resolves.

It reads the tracked .md files (git ls-files), takes each Markdown link and
each <img src>/<a href> in them, skips absolute URLs and pure anchors, and
reports any relative target that is not a tracked file or folder. With
--anchors it also checks #fragments that point into Markdown files, by the
GitHub heading slug rules.

Exit status 1 lists the broken links; 0 means every link resolves.
"""

import re
import subprocess
import sys
from pathlib import Path, PurePosixPath

LINK = re.compile(r"(?<!\!)\[[^\]]*\]\(\s*<?([^)\s>]+)>?(?:\s+\"[^\"]*\")?\s*\)|!\[[^\]]*\]\(\s*<?([^)\s>]+)>?\s*\)")
HTML = re.compile(r"""<(?:img|a|source)\b[^>]*?\b(?:src|href|srcset)\s*=\s*["']([^"']+)["']""", re.I)
FENCE = re.compile(r"^(```|~~~)")
SKIP = ("http://", "https://", "mailto:", "data:", "tel:", "#")


def tracked(root: Path) -> list[str]:
    out = subprocess.run(["git", "ls-files", "-z"], cwd=root, capture_output=True, check=True).stdout
    return [p for p in out.decode("utf-8").split("\0") if p]


def slug(heading: str) -> str:
    # GitHub: link text only, lower case, drop punctuation but keep letters,
    # digits, underscores, hyphens and spaces, then spaces become hyphens.
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", heading.strip())
    text = re.sub(r"<[^>]+>", "", text).lower()
    text = re.sub(r"[^\w\- ]", "", text, flags=re.UNICODE)
    return text.replace(" ", "-")


def anchors(path: Path) -> set[str]:
    found, seen, fenced = set(), {}, False
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        if FENCE.match(line.strip()):
            fenced = not fenced
            continue
        if fenced:
            continue
        match = re.match(r"^#{1,6}\s+(.*?)\s*#*\s*$", line)
        if match:
            base = slug(match.group(1))
            count = seen.get(base, 0)
            seen[base] = count + 1
            found.add(base if count == 0 else f"{base}-{count}")
        for explicit in re.findall(r"""<a\s+(?:id|name)=["']([^"']+)["']""", line):
            found.add(explicit)
    return found


def main() -> int:
    root = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip())
    files = tracked(root)
    known = set(files)
    folders = {str(PurePosixPath(f).parent) for f in files}
    for f in list(folders):
        parts = PurePosixPath(f).parts
        for i in range(1, len(parts)):
            folders.add(str(PurePosixPath(*parts[:i])))
    check_anchors = "--anchors" in sys.argv
    cache: dict[str, set[str]] = {}
    broken = []
    for name in files:
        if not name.endswith(".md"):
            continue
        fenced = False
        for number, line in enumerate((root / name).read_text(encoding="utf-8", errors="replace").splitlines(), 1):
            if FENCE.match(line.strip()):
                fenced = not fenced
                continue
            if fenced:
                continue
            targets = [a or b for a, b in LINK.findall(line)] + HTML.findall(line)
            for target in targets:
                if not target or target.startswith(SKIP) or "://" in target:
                    continue
                target = target.split(" ")[0]
                path_part, _, fragment = target.partition("#")
                path_part = path_part.split("?")[0]
                resolved = PurePosixPath(name).parent / path_part
                normal = str(PurePosixPath(*[p for p in resolved.parts if p != "."]))
                stack = []
                for part in PurePosixPath(normal).parts:
                    if part == "..":
                        if stack:
                            stack.pop()
                    else:
                        stack.append(part)
                normal = "/".join(stack).rstrip("/")
                if normal not in known and normal not in folders and normal != "":
                    broken.append(f"{name}:{number}: {target}")
                    continue
                if check_anchors and fragment and normal.endswith(".md"):
                    if normal not in cache:
                        cache[normal] = anchors(root / normal)
                    if fragment.lower() not in cache[normal]:
                        broken.append(f"{name}:{number}: {target} (no such heading)")
    for item in broken:
        print(item)
    print(f"{len(broken)} broken link(s) in {sum(1 for f in files if f.endswith('.md'))} Markdown files")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
