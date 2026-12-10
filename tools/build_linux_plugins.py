#!/usr/bin/env python3
"""Build bundled native plugins into a RustCommander plugin discovery root."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[1]
FAR = ROOT / "old" / "plugins"
PLUGINS = ("helloworld", "tmppanel", "proclist", "arclite", "multiarc", "luamacro")

def build(name, output):
    output.mkdir(parents=True, exist_ok=True)
    if name == "luamacro":
        subprocess.run([sys.executable, str(ROOT / "plugins" / name / "build.py"), str(output)], check=True)
        return
    source = FAR / name / "HelloWorld.cpp" if name == "helloworld" else ROOT / "plugins" / name / (name + ".cpp")
    args = [os.environ.get("CXX", "c++"), "-std=c++17", "-O2", "-fPIC", "-shared",
            "-I", str(ROOT / "plugins/include"), "-I", str(FAR / "common/unicode"),
            "-I", str(FAR / "common"), "-I", str(FAR / name), str(source)]
    if name in ("arclite", "multiarc"):
        args.append("-Wl,-l:libarchive.so.13")
    if name == "arclite":
        args.append("-lzip")
    # Never truncate a shared object that a running manager has mapped.
    with tempfile.TemporaryDirectory(dir=output) as tmp:
        binary = Path(tmp) / (name + ".part")
        subprocess.run([*args, "-o", str(binary)], check=True)
        catalog = {"helloworld": "HelloWorld_en.lng", "tmppanel": "TmpEng.lng", "proclist": "ProcEng.lng"}.get(name)
        if catalog:
            copy = Path(tmp) / catalog
            shutil.copyfile(FAR / name / catalog, copy)
            copy.replace(output / catalog)
        for help_file in sorted((FAR / name).glob("*.hlf")):
            copy = Path(tmp) / help_file.name
            shutil.copyfile(help_file, copy)
            copy.replace(output / copy.name)
        binary.replace(output / (name + ".so"))

if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True, help="Plugin discovery directory")
    parser.add_argument("--plugin", choices=PLUGINS, action="append", help="Build this plugin; repeat to select several")
    args = parser.parse_args()
    for name in dict.fromkeys(args.plugin or PLUGINS):
        build(name, args.output.resolve() / name)
