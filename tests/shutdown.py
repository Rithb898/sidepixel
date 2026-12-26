"""Run with python3 tests/shutdown.py after cargo build --release."""
import os
from pathlib import Path
import signal
import socket
import ssl
import subprocess
import tempfile
import time

cli = Path("target/release/sidepixel").resolve()


def check(stop_command):
    with tempfile.TemporaryDirectory() as directory:
        root = Path(directory)
        env = dict(os.environ, PATH=directory + ":" + os.environ["PATH"],
                   XDG_RUNTIME_DIR=directory)
        for name, script in {
            "hyprctl": """
case "$1 $2" in
    "-j monitors") if test -f active; then echo '[{"name":"SIDEPIXEL-1"}]'; else echo '[]'; fi ;;
    "output create") touch active; echo ok ;;
    "output remove") test -f released || exit 1; rm active; echo ok ;;
    *) exit 1 ;;
esac
""",
            "wf-recorder": """
trap 'sleep 0.15; touch released; exit 0' INT
touch recording
while true; do sleep 0.05; done
""",
        }.items():
            path = root / name
            path.write_text("#!/bin/sh\n" + script)
            path.chmod(0o700)

        with subprocess.Popen([cli, "start", "127.0.0.1", "--text", "--view-only"],
                              env=env, cwd=root, stdout=subprocess.PIPE, text=True) as proc:
            try:
                _, host, port, _, token = next(
                    line for line in proc.stdout if line.startswith("SP3 ")
                ).split()
                ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
                ctx.check_hostname = False
                ctx.verify_mode = ssl.CERT_NONE
                with ctx.wrap_socket(socket.create_connection((host, int(port)), timeout=3)) as client:
                    client.sendall(token.encode() + os.urandom(32))
                    deadline = time.monotonic() + 3
                    while not (root / "recording").exists():
                        assert time.monotonic() < deadline
                        time.sleep(0.02)
                    if stop_command:
                        subprocess.run([cli, "stop"], cwd=root, env=env, check=True, timeout=3)
                    else:
                        proc.send_signal(signal.SIGINT)
                    assert proc.wait(timeout=3) == 0
                    assert not (root / "active").exists()
            finally:
                if proc.poll() is None:
                    proc.kill()


if __name__ == "__main__":
    check(True)
    check(False)
    print("Stalled capture shutdown passed for stop and Ctrl+C")
