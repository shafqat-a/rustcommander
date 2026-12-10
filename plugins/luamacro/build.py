#!/usr/bin/env python3
"""Build the Linux LuaMacro module and install Far's original scripts beside it."""
from pathlib import Path
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

def build(destination):
    here = Path(__file__).resolve().parent
    root = here.parents[1]
    target = root / "target" / "bundled-luamacro"
    subprocess.run(["cargo", "build", "--locked", "--release", "--manifest-path",
                    str(here / "Cargo.toml"), "--target-dir", str(target)], check=True)
    destination.mkdir(parents=True, exist_ok=True)
    binary = target / "release/librustcommander_luamacro.so"
    resources = [here / "linux.lua"]
    src = root / "old/plugins/luamacro"
    resources.extend(sorted(src.glob("*.lua")))
    resources.append(src / "lm_eng.lng")
    with TemporaryDirectory(dir=destination) as stage:
        for source in [*resources, binary]:
            name = "luamacro.so" if source == binary else source.name
            staged = Path(stage) / name
            shutil.copy2(source, staged)
            patches = {"utils.lua": "recorded-paths.patch", "mbrowser.lua": "browser-messages.patch"}
            if name in patches:
                subprocess.run(["patch", "--quiet", "--input", str(here / patches[name]),
                                str(staged)], check=True)
            staged.replace(destination / name)

if __name__ == "__main__":
    build(Path(sys.argv[1]))
