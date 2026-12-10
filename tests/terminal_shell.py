"""Exercise Linux terminal handoff. Run with python3 tests/terminal_shell.py PATH_TO_BINARY."""

import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import shutil
import struct
import subprocess
import sys
import tempfile
import termios
import time


def verify(binary, root):
    slave_size = struct.pack("HHHH", 30, 100, 0, 0)
    left, right = root / "left", root / "right"
    left.mkdir()
    right.mkdir()
    plugins = root / "data" / "rustcommander" / "plugins" / "message"
    plugins.mkdir(parents=True)
    fixture = Path(__file__).resolve().parent / "fixtures" / "plugin_message.c"
    subprocess.run(["cc", "-shared", "-fPIC", str(fixture), "-o", str(plugins / "message.so")], check=True)
    (plugins / "message.lng").write_text('.Language=English,English\n"Native question"\n"Continue viewing?"\n')
    # Build the unchanged upstream plugin against its own public SDK header.
    # The test shim supplies just the Windows scalar and struct declarations.
    repo = fixture.parents[2]
    source = repo / "old" / "plugins" / "helloworld"
    common = source.parent / "common"
    hello = plugins.parent / "hello"
    hello.mkdir()
    subprocess.run(["c++", "-std=c++17", "-shared", "-fPIC", "-I", str(repo / "plugins" / "include"),
                    "-I", str(common / "unicode"), "-I", str(common), str(source / "HelloWorld.cpp"),
                    "-o", str(hello / "hello.so")], check=True)
    shutil.copyfile(source / "HelloWorld_en.lng", hello / "HelloWorld_en.lng")
    dialog = plugins.parent / "dialog"
    dialog.mkdir()
    subprocess.run(["cc", "-shared", "-fPIC", str(fixture.parent / "native_dialog.c"),
                    "-o", str(dialog / "dialog.so")], check=True)
    subprocess.run([sys.executable, str(repo / "tools/build_linux_plugins.py"), "--plugin",
                    "luamacro", "--output", str(plugins.parent)], check=True)
    scripts = root / "config/rustcommander/Macros/scripts"
    scripts.mkdir(parents=True, exist_ok=True)
    (scripts / "terminal.lua").write_text(
        'Macro {area="Shell"; key="CtrlT"; description="PTY browser action"; action=function() print("MacroTerminal" .. (6 * 7)) end}')
    child, master = pty.fork()
    if child == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, slave_size)
        os.chdir(left)
        os.environ.update(HOME=str(right), XDG_CONFIG_HOME=str(root / "config"),
                          XDG_CACHE_HOME=str(root / "cache"), XDG_DATA_HOME=str(root / "data"),
                          XDG_DATA_DIRS=str(root / "system-data"),
                          TERM="xterm-256color", SHELL="/bin/sh", RC_DIALOG_RESULT=str(root / "dialog-result"), RC_MESSAGE_RESULT=str(root / "answer"))
        os.execv(binary, [binary])

    def until(marker):
        data = bytearray()
        deadline = time.monotonic() + 10
        while marker not in data:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not select.select([master], [], [], remaining)[0]:
                raise AssertionError(f"timed out waiting for {marker!r}: {data[-500:]!r}")
            data.extend(os.read(master, 65536))
        return data

    try:
        until(b"rustcommander - ")
        os.write(master, b"\x1bOP")
        until(b"File and archive manager")
        os.write(master, b"\r")
        until(b"256 Color Picker")
        os.write(master, b"\x1b[21~")
        until(b"rustcommander - ")
        for mode in (b"\x1b[9;1t", b"\x1b[9;0t"):
            os.write(master, b"\x1b[20;3~")
            until(mode)
        os.write(master, b"\x14")
        until(b"MacroTerminal42")
        os.write(master, b"\x19")
        until(b"rustcommander - ")
        os.write(master, b"\x1b[23~")
        until(b"Hello, World!")
        os.write(master, b"\r")
        until(b"compiling...")
        os.write(master, b"\r")
        until(b"rustcommander - ")
        os.write(master, b"\x1b[23~")
        until(b"Macro Browser")
        os.write(master, b"\x1b[B\r")
        until(b"PTY browser action")
        os.write(master, b"\x1bOR")
        until(b"filemask")
        os.write(master, b"\r")
        until(b"PTY browser action")
        os.write(master, b"\r")
        until(b"MacroTerminal42")
        os.write(master, b"\x19")
        until(b"rustcommander - ")
        os.write(master, b"macro:browser\r")
        until(b"PTY browser action")
        os.write(master, b"\x1bOS")
        until(b"Col 1")
        os.write(master, b"\x1b[21~")
        until(b"rustcommander - ")
        os.write(master, b"\x1b[46;5u\x1bOP")
        until(b"File and archive manager")
        os.write(master, b"\x1b[46;5u")
        until(b"Assign macro key")
        os.write(master, b"\x02")
        until(b"CtrlB")
        os.write(master, b"\r\x1b[21~")
        until(b"rustcommander - ")
        os.write(master, b"\x02")
        until(b"File and archive manager")
        os.write(master, b"\x1b[21~")
        until(b"rustcommander - ")
        os.write(master, b"\x1b[46;6u\x1bOP")
        until(b"File and archive manager")
        os.write(master, b"\x1b[46;6u")
        until(b"Assign macro key")
        os.write(master, b"\x0c")
        until(b"CtrlL")
        os.write(master, b"\r")
        until(b"Macro settings for 'CtrlL'")
        os.write(master, b"\tPTY special macro\r\x1b[21~")
        until(b"rustcommander - ")
        os.write(master, b"\x0c")
        until(b"File and archive manager")
        os.write(master, b"\x1b[21~")
        until(b"rustcommander - ")
        os.write(master, b"testdlg:\r")
        until(b"Plugin edit field")
        os.write(master, b"\x1b[200~dialog entry\x1b[201~\t\t\x1b[C \t\x1b[B\t\r\r")
        until(b"rustcommander - ")
        assert (root / "dialog-result").read_text() == "1 2 dialog entry 1 3 1"
        for cycle in range(2):
            active_file = f"added-left-{cycle}".encode()
            passive_file = f"added-right-{cycle}".encode()
            os.write(master, b"\x1b[200~touch " + active_file + b" ../right/" + passive_file +
                     b" && printf '@%s@\\n' SHELL_OK\x1b[201~\r")
            output = until(b"Press Enter to return")
            boundary = output.index(b"@SHELL_OK@")
            for mode in (b"\x1b[<1u", b"\x1b[?2004l", b"\x1b[?1049l"):
                assert mode in output[:boundary], f"shell inherited mode requiring {mode!r}"
            assert termios.tcgetattr(master)[3] & termios.ICANON
            os.write(master, b"\n")
            resumed = until(b"rustcommander - ")
            for name in (active_file, passive_file):
                assert name in resumed, f"resumed panel missing {name!r}"
            for mode in (b"\x1b[>", b"\x1b[?2004h", b"\x1b[?1049h"):
                assert mode in resumed, f"panel mode missing {mode!r}"
            assert not termios.tcgetattr(master)[3] & termios.ICANON
        # Select both files, apply a command that exits its shell on each item,
        # and check that both selections ran before the panels resumed.
        os.write(master, b"\x1b[H\x1b[B\x1b[2~\x1b[2~\x07")
        until(b"Apply command")
        os.write(master, b"\x1b[200~printf applied > !.!.out; exit 0\x1b[201~\r")
        until(b"Press Enter to return")
        for cycle in range(2):
            assert (left / f"added-left-{cycle}.out").read_text() == "applied"
        os.write(master, b"\n")
        until(b"rustcommander - ")
        os.write(master, b"\x1b[200~exec python3 -c 'import signal; print(123456789, flush=True); signal.pause()' \x1b[201~\r")
        until(b"123456789\r\n")
        os.write(master, b"\x03")
        interrupted = until(b"Press Enter to return")
        assert b"Exit code 130" in interrupted, interrupted
        os.write(master, b"\n")
        until(b"rustcommander - ")
        nested = left / "child folder"
        nested.mkdir()
        os.write(master, b"\x1b[200~pushd 'child folder'\x1b[201~\r")
        until(b"rustcommander - " + os.fsencode(nested))
        os.write(master, b"\x1b[200~printf '%s' \"$FARDIRSTACK\" > stack.txt\x1b[201~\r")
        until(b"Press Enter to return")
        assert (nested / "stack.txt").read_text() == str(left)
        os.write(master, b"\n")
        until(b"rustcommander - " + os.fsencode(nested))
        os.write(master, b"popd\r")
        until(b"rustcommander - " + os.fsencode(left) + b"\x07")
        # Open the first regular file after the child directory and parent entry.
        os.write(master, b"\x1b[H\x1b[B\x1b[B\x1bOR")
        until(b"Native question")
        os.write(master, b"n")
        until(b"bytes")
        assert (root / "answer").read_text() == "1"
        os.write(master, b"\x1b[17~")
        until(b"Col 1")
        os.write(master, b"\x1b[200~terminal-edit\x1b[201~")
        until(b"Modified")
        os.write(master, b"\x1bOQ\x1b[21~")
        until(b"added-left-0")
        assert (left / "added-left-0").read_bytes() == b"terminal-edit"
        os.write(master, b"\x1b[21~")
        until(b"want to quit")
        os.write(master, b"\r")
        until(b"\x1b[?1049l")
        assert os.waitpid(child, 0)[1] == 0
        child = None
    finally:
        if child is not None:
            try:
                os.kill(child, signal.SIGKILL)
            except ProcessLookupError:
                pass
            os.waitpid(child, 0)
        os.close(master)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="rustcommander-shell-") as directory:
        verify(str(Path(sys.argv[1]).resolve()), Path(directory))
    print("Verified shell handoff, panel restoration, pushd/popd, FARDIRSTACK, per-file execution, interruption and viewer-to-editor save, native dialog input and close veto, native message results, upstream HelloWorld, recorded macro playback, Macro Browser execution, details and source editing, help navigation and terminal maximize/restore requests.")
