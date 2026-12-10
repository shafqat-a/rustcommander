"""Exercise the masked archive prompt through a disposable pseudo-terminal."""
import errno
import fcntl
import os
import pty
import select
import signal
import struct
import sys
import termios
import time

pid, master = pty.fork()
if pid == 0:
    fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 110, 0, 0))
    os.execv(sys.argv[1], sys.argv[1:])

answers = (b"\x1b", b"wrong-test-answer\r", b"archive-test-only\r")
position = 0
stream = bytearray()
deadline = time.monotonic() + 25
try:
    while True:
        if time.monotonic() >= deadline:
            raise TimeoutError(f"Timed out at archive prompt {position}")
        if not select.select([master], [], [], .2)[0]:
            continue
        try:
            chunk = os.read(master, 65536)
        except OSError as error:
            if error.errno == errno.EIO:
                break
            raise
        if not chunk:
            break
        stream.extend(chunk)
        if b"wrong-test-answer" in stream or b"archive-test-only" in stream:
            raise AssertionError("An archive password appeared in terminal output")
        if position < len(answers):
            marker = f"READ-ATTEMPT-{position}".encode()
            start = stream.find(marker)
            if start >= 0 and b"Archive password" in stream[start:]:
                os.write(master, answers[position])
                position += 1
    _, status = os.waitpid(pid, 0)
    pid = None
    if position != len(answers) or os.waitstatus_to_exitcode(status) != 0:
        raise AssertionError(f"Archive read test failed after {position} prompts")
finally:
    if pid is not None:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)
    os.close(master)
