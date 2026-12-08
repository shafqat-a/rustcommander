"""Inventory named plugin routines in the pinned Far sources, without building them."""

from collections import defaultdict
import json
from pathlib import Path
import re
import subprocess


# Names of bundled dependency directories in the pinned plugin sources.
VENDOR = {"thirdparty", "7z.headers", "luasdk", "lpeg", "zlib"}
SUFFIXES = {".c", ".cc", ".cpp", ".cxx", ".h", ".hh", ".hpp", ".lua", ".pas", ".awk"}
ASM_PROC = re.compile(r"^\s*([\w?$@]+)\s+proc\b", re.I)


def report(root: Path, ctags: str) -> str:
    plugin_root = root / "old/plugins"
    if not (plugin_root / "helloworld/HelloWorld.cpp").is_file():
        raise ValueError("Initialize the pinned old submodule before generating the plugin catalog.")

    files = []
    rows = defaultdict(list)
    listing = subprocess.check_output(
        ["git", "ls-files", "-z", "--", "plugins"], cwd=root / "old"
    ).decode("utf-8")
    for tracked in listing.split("\0"):
        if not tracked:
            continue
        rel = Path("old") / tracked
        source = root / rel
        if any(part.lower() in VENDOR for part in rel.parts):
            continue
        if rel.as_posix() == "old/plugins/luamacro/moonscript.lua":
            continue  # Packaged MoonScript compiler.
        if source.suffix.lower() == ".asm":
            for line, text in enumerate(source.read_bytes().decode("latin-1").splitlines(), 1):
                if match := ASM_PROC.match(text):
                    rows[rel.as_posix()].append((line, match[1]))
        if source.suffix.lower() in SUFFIXES or rel.as_posix() == "old/plugins/ftp/Crypt.inc":
            files.append(rel.as_posix())

    command = [
        ctags, "--options=NONE", "--output-format=json", "--fields=+nKs", "--excmd=number",
        "--extras=-p{anonymous}", "--sort=no", "--kinds-all=",
        "--langmap=C++:+.inc", "--kinds-C=f", "--kinds-C++=f", "--kinds-Lua=f",
        "--kinds-Pascal=fp", "--kinds-Awk=f", "-f", "-", "-L", "-",
    ]
    result = subprocess.run(command, cwd=root, input="\n".join(files) + "\n",
                            stdout=subprocess.PIPE, check=True, encoding="utf-8")
    for line in result.stdout.splitlines():
        tag = json.loads(line)
        if tag.get("_type") != "tag":
            continue
        name = tag["name"]
        if scope := tag.get("scope"):
            sep = "." if tag["path"].endswith(".lua") else "::"
            name = scope + sep + name
        rows[tag["path"]].append((tag["line"], name))

    lines = [
        "# Far plugin function inventory", "",
        "Generate with `python3 tools/far_coverage.py --plugins` and Universal Ctags 6.2.1 "
        "with JSON support. Use `--ctags PATH` to select the executable.", "",
        "Rows identify named C, C++, Lua, Pascal, AWK and MASM routines by source line. "
        "The inventory omits recognized bundled library directories and the packaged MoonScript compiler. "
        "Review parser results against the pinned source before recording behavioral coverage. "
        "Anonymous callbacks, generated entry points and overloaded signatures require source review.", "",
    ]
    count = 0
    for path, names in sorted(rows.items()):
        lines.extend([f"## `{path}`", ""])
        for number, name in sorted(set(names)):
            lines.append(f"- [ ] `{name}` (line {number})")
            count += 1
        lines.append("")
    lines.append(f"<!-- {count} plugin routines -->")
    return "\n".join(lines)
