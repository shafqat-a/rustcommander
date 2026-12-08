#!/usr/bin/env python3
"""Build a function checklist from the Far sources in old/far.

Reads function definitions. Does not copy their bodies. Skips thirdparty.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from itertools import zip_longest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
FAR = ROOT / "old" / "far"

SKIP_NAMES = {
    "if",
    "for",
    "while",
    "switch",
    "catch",
    "else",
    "do",
    "return",
    "case",
    "try",
    "sizeof",
    "TEST_CASE",
    "REQUIRE",
    "CHECK",
    "SECTION",
    "static_assert",
    "assert",
}

NAME_RE = re.compile(
    r"(?P<name>(?:[A-Za-z_][A-Za-z0-9_]*::)*~?[A-Za-z_][A-Za-z0-9_]*)\s*\("
)


def _is_string_prefix(text: str, i: int) -> int:
    for prefix in ("u8", "u", "U", "L"):
        if text.startswith(prefix, i) and i + len(prefix) < len(text) and text[i + len(prefix)] in "\"'":
            return len(prefix)
    return 0


def strip_comments(text: str) -> str:
    """Drop comments and replace quoted strings so braces inside them do not count."""
    out = []
    i = 0
    n = len(text)
    while i < n:
        if text.startswith("//", i):
            i = text.find("\n", i)
            if i < 0:
                break
            continue
        if text.startswith("/*", i):
            end = text.find("*/", i + 2)
            if end < 0:
                break
            chunk = text[i:end]
            out.append("\n" * chunk.count("\n"))
            i = end + 2
            continue
        prefix = _is_string_prefix(text, i)
        if prefix or text[i] in "\"'":
            if prefix:
                i += prefix
            quote = text[i]
            i += 1
            out.append(quote)
            out.append(quote)
            while i < n and text[i] != quote:
                if text[i] == "\\":
                    i += 2
                    continue
                if text[i] == "\n":
                    out.append("\n")
                i += 1
            if i < n:
                i += 1
            continue
        out.append(text[i])
        i += 1
    return "".join(out)


def qualify(name: str, namespaces: list[str]) -> str:
    if "::" in name or not namespaces:
        return name
    return "::".join(namespaces + [name])


def _is_barrier(line: str) -> bool:
    """Lines that must not be glued onto the previous signature.

    A run of closing braces has neither `;` nor `{`, so joining forward used to
    swallow the next `namespace` and its opening brace. Brace depth stayed
    numerically plausible and the namespace was never pushed.
    """
    stripped = line.strip()
    if not stripped or stripped.startswith("}") or stripped.startswith("#"):
        return True
    head = stripped.split(None, 1)[0]
    return head in {
        "namespace",
        "public:",
        "private:",
        "protected:",
        "public",
        "private",
        "protected",
    }


def functions_in(path: Path) -> list[str]:
    text = strip_comments(path.read_text(encoding="utf-8", errors="replace"))
    lines = text.splitlines()
    found: list[str] = []
    namespaces: list[tuple[str, int]] = []
    depth = 0
    i = 0
    while i < len(lines):
        raw = lines[i]
        stripped = raw.strip()
        ns = re.match(r"namespace\s+([A-Za-z_][A-Za-z0-9_:]*)\s*(\{)?\s*$", stripped) or re.match(
            r"namespace\s*(\{)\s*$", stripped
        )
        if ns:
            if ns.lastindex == 1 and ns.group(1) == "{":
                names: list[str] = []
                brace_here = True
            else:
                names = [part for part in (ns.group(1) or "").split("::") if part and part != "{"]
                brace_here = ns.lastindex >= 2 and ns.group(ns.lastindex) == "{"
            if not brace_here and i + 1 < len(lines) and lines[i + 1].strip() == "{":
                depth += lines[i + 1].count("{") - lines[i + 1].count("}")
                i += 1
                brace_here = True
            if brace_here:
                depth += stripped.count("{") - stripped.count("}")
                for part in names:
                    namespaces.append((part, depth))
                i += 1
                continue
        chunk = raw
        j = i
        if not _is_barrier(raw):
            while j + 1 < len(lines) and "{" not in chunk and ";" not in chunk and (j - i) < 12:
                if _is_barrier(lines[j + 1]):
                    break
                j += 1
                chunk += "\n" + lines[j]
        head = chunk.split("{", 1)[0]
        first = re.match(r"([A-Za-z_~][A-Za-z0-9_~:]*)", head.strip())
        starts_control = first is not None and first.group(1) in SKIP_NAMES
        if "{" in chunk and "(" in head and not starts_control and not head.strip().startswith("["):
            match = None
            for candidate in NAME_RE.finditer(head):
                match = candidate
            if match:
                name = match.group("name")
                if name not in SKIP_NAMES:
                    active = [item[0] for item in namespaces]
                    found.append(qualify(name, active))
        delta = chunk.count("{") - chunk.count("}")
        depth += delta
        while namespaces and namespaces[-1][1] > depth:
            namespaces.pop()
        i = j + 1
    # Unique, keep first-seen order.
    seen: set[str] = set()
    unique = []
    for name in found:
        if name not in seen:
            seen.add(name)
            unique.append(name)
    return unique


def core_report() -> str:
    files = sorted(
        p for p in FAR.rglob("*") if p.suffix in {".cpp", ".hpp"} and "thirdparty" not in p.parts
    )
    lines = [
        "# Far function coverage", "",
        "Generated by `tools/far_coverage.py` from `old/far`. Each box is one Far function.",
        "Check it only after a Rust test locks that function's behavior.",
        "`Panel` has no `ProcessKey`. The panel key function is `FilePanels::ProcessKey`.", "",
    ]
    total = 0
    for path in files:
        names = functions_in(path)
        if names:
            lines.extend([f"## `{path.relative_to(ROOT).as_posix()}`", ""])
            lines.extend(f"- [ ] `{name}`" for name in names)
            lines.append("")
            total += len(names)
    lines.append(f"<!-- {total} functions -->")
    return "\n".join(lines)


def ledger_rows(text: str, plugins: bool):
    """Compare source identities independently of notes and completion marks."""
    section = None
    row_pattern = r"- \[[ xX]\] (`[^`]+`)"
    if plugins:
        row_pattern += r" (\(line [1-9][0-9]*\))"
    for number, line in enumerate(text.splitlines(), 1):
        if line.startswith("## "):
            header = re.fullmatch(r"## `(old/[^`]+)`", line)
            section = header[1] if header else None
        if line.startswith("- ["):
            row = re.match(row_pattern + r"(?=\s|$)", line)
            if not section or not row:
                raise ValueError(f"invalid inventory row at line {number}: {line}")
            yield (section, *row.groups())


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--plugins", action="store_true", help="generate the separate plugin inventory")
    parser.add_argument("--ctags", default="ctags", help="Universal Ctags executable for --plugins")
    parser.add_argument("--check", nargs="?", const="", metavar="LEDGER",
                        help="verify the tracked inventory or a specified ledger without writing it")
    args = parser.parse_args()
    try:
        if args.plugins:
            from plugin_coverage import report
            generated = report(ROOT, args.ctags)
        else:
            generated = core_report()
        if args.check is None:
            print(generated)
            return 0
        default = "far-plugin-coverage.md" if args.plugins else "far-coverage.md"
        ledger = Path(args.check) if args.check else ROOT / "docs" / default
        expected = list(ledger_rows(generated, args.plugins))
        if not expected:
            raise ValueError("no source rows generated; check the pinned old submodule")
        actual = ledger_rows(ledger.read_text(encoding="utf-8"), args.plugins)
        for index, (source, tracked) in enumerate(zip_longest(expected, actual), 1):
            if source != tracked:
                raise ValueError(f"{ledger}, row {index}: expected {source!r}, found {tracked!r}")
        print(f"{ledger.name}: {len(expected)} inventory rows match the source")
    except (OSError, ValueError, subprocess.CalledProcessError) as err:
        parser.exit(1, f"Coverage inventory failed: {err}\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
