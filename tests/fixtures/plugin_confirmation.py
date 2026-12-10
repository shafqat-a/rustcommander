"""Drive two real modal answers for the process-list integration test."""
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

data = bytearray()
seen = 0
deadline = time.monotonic() + 25
try:
    while True:
        if time.monotonic() >= deadline:
            raise TimeoutError(data[-3000:])
        if not select.select([master], [], [], .25)[0]:
            continue
        try:
            chunk = os.read(master, 65536)
        except OSError as error:
            if error.errno != errno.EIO:
                raise
            break
        if not chunk:
            break
        data.extend(chunk)
        prompts = data.count(b"Do you wish to kill")
        if prompts > seen:
            os.write(master, b"\x1b" if seen == 0 else b"\r")
            seen = prompts
    _, status = os.waitpid(pid, 0)
    pid = None
    if os.waitstatus_to_exitcode(status) != 0 or seen != 2:
        raise AssertionError(data[-5000:])
finally:
    if pid is not None:
        try:
            os.kill(pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        os.waitpid(pid, 0)
    os.close(master)
