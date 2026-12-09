"""Exercise Linux terminal handoff. Run with python3 tests/terminal_shell.py PATH_TO_BINARY."""

import fcntl
import os
from pathlib import Path
import pty
import select
import signal
import struct
import sys
import tempfile
import termios
import time


def verify(binary, root):
    slave_size = struct.pack("HHHH", 30, 100, 0, 0)
    left, right = root / "left", root / "right"
    left.mkdir()
    right.mkdir()
    child, master = pty.fork()
    if child == 0:
        fcntl.ioctl(0, termios.TIOCSWINSZ, slave_size)
        os.chdir(left)
        os.environ.update(HOME=str(right), XDG_CONFIG_HOME=str(root / "config"),
                          XDG_CACHE_HOME=str(root / "cache"), XDG_DATA_HOME=str(root / "data"),
                          TERM="xterm-256color", SHELL="/bin/sh")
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
    print("Verified shell handoff, panel restoration, pushd/popd and FARDIRSTACK.")
