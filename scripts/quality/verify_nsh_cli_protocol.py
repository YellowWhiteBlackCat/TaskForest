#!/usr/bin/env python3
"""Check the two prebuilt NSH command protocols without a real user profile.

No GUI is started (even for --pty). The opt-in PTY case only opens an
isolated terminal and runs the in-memory demo on a POSIX host.
"""

from __future__ import annotations

import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[2]
TIMEOUT = 8


def require(result: bool, message: str) -> None:
    if not result:
        raise RuntimeError(message)


def isolated_env(root: Path) -> dict[str, str]:
    env = dict(os.environ)
    for key in (
        "DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "TASKFOREST_HEADLESS",
        "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR",
    ):
        env.pop(key, None)
    for key in (
        "HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA", "XDG_CONFIG_HOME",
        "XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_STATE_HOME",
    ):
        env[key] = str(root / key.lower())
    return env | {
        "TERM": "xterm-256color", "NO_COLOR": "1", "RUST_BACKTRACE": "0",
        "LANG": "C", "LC_ALL": "C",
    }


def protocol(desktop: Path, terminal: Path, scratch: Path, env: dict[str, str]) -> None:
    def run(binary: Path, args: list[str | bytes], expected: int) -> bytes:
        child = subprocess.run(
            [binary, *args], stdin=subprocess.DEVNULL, capture_output=True,
            cwd=scratch, env=env, timeout=TIMEOUT, check=False,
        )
        # Do not echo argv or diagnostics: a negative case supplies raw bytes.
        require(child.returncode == expected,
                f"{binary.name}: expected status {expected}, got {child.returncode}")
        if expected == 0:
            require(not child.stderr, f"{binary.name}: unexpected output on stderr")
            return child.stdout
        require(not child.stdout and bool(child.stderr),
                f"{binary.name}: error must use stderr only")
        return child.stderr

    help_outputs = []
    for binary, product in ((desktop, b"taskforest-n"), (terminal, b"taskforest-nt")):
        help_text = run(binary, ["--help"], 0)
        require(help_text == run(binary, ["-h"], 0), "help alias changed")
        require(b"--snapshot [W H]" in help_text and b"--demo" in help_text,
                "compiled-in headless snapshot or demo mode not advertised")
        help_outputs.append(help_text.replace(product, b"<product>"))
        for args in (["--unknown"], ["--help", "extra"], ["--demo", "extra"],
                     ["--snapshot", "65536", "1"], ["--snapshot", "40", "65536"],
                     ["--snapshot", "-1", "5"], ["--snapshot", "x", "5"],
                     ["--snapshot", "40", "12", "extra"]):
            run(binary, args, 2)
        if os.name == "posix":
            sentinel = b"--not-an-executable-option"
            err = run(binary, [sentinel + b"\xff"], 2)
            require(sentinel not in err and b"\xff" not in err and b"panicked" not in err,
                    "ill-formed argv escaped the normal usage-error path")
        require(run(binary, ["--snapshot", "80"], 0) ==
                run(binary, ["--snapshot", "80", "36"], 0), "optional height changed")
        require(not run(binary, ["--snapshot", "0", "12"], 0),
                "the compatible zero-width frame must be empty")

    require(help_outputs[0] == help_outputs[1], "help differs beyond the product name")
    for args, height in ((["--snapshot"], 36), (["--snapshot", "120", "36"], 36),
                         (["--snapshot", "40", "12"], 12), (["--snapshot", "1", "1"], 1),
                         (["--snapshot", "65535", "1"], 1), (["--snapshot", "1", "65535"], 65535)):
        point = run(desktop, args, 0)
        require(point == run(terminal, args, 0), "NSH products drew different headless frames")
        require(point and len(point.splitlines()) <= height and b"\x1b" not in point,
                "snapshot must contain bounded plain text")
    require(run(desktop, ["--snapshot"], 0) ==
            run(desktop, ["--snapshot", "120", "36"], 0), "default snapshot size changed")

    for args in ([], ["--demo"]):
        require(b"requires a terminal" in run(terminal, args, 1), "terminal preflight changed")
    if sys.platform.startswith("linux"):
        require(b"requires a Wayland compositor" in run(desktop, [], 1),
                "Linux bare desktop must fail before starting a compositor client")


def terminal_cleanup(binary: Path, scratch: Path, env: dict[str, str]) -> None:
    import fcntl
    import pty
    import select
    import signal
    import struct
    import termios

    cases = (("q", b"q", 0), ("Ctrl+C", b"\x03", 0),
             ("SIGTERM", None, 128 + signal.SIGTERM))
    for label, key, status in cases:
        master, slave = pty.openpty()
        original = termios.tcgetattr(slave)
        child = None
        try:
            fcntl.ioctl(slave, termios.TIOCSWINSZ, struct.pack("HHHH", 14, 80, 0, 0))
            child = subprocess.Popen(
                [binary, "--demo"], stdin=slave, stdout=slave, stderr=slave,
                cwd=scratch, env=env, start_new_session=True,
            )
            transcript = bytearray()

            def pump() -> None:
                if select.select([master], [], [], 0.05)[0]:
                    transcript.extend(os.read(master, 65536))
                    require(len(transcript) <= 1024 * 1024, "demo transcript exceeded its budget")

            deadline = time.monotonic() + TIMEOUT
            for _ in range(TIMEOUT * 200):
                if (b"Demo data" in transcript or child.poll() is not None
                        or time.monotonic() >= deadline):
                    break
                pump()
            require(b"Demo data" in transcript and termios.tcgetattr(slave) != original,
                    "isolated demo never entered raw terminal mode")
            if key is None:
                # Only the child we just started on this private PTY.
                child.send_signal(signal.SIGTERM)
            else:
                os.write(master, key)
            deadline = time.monotonic() + TIMEOUT
            for _ in range(TIMEOUT * 200):
                if child.poll() is not None or time.monotonic() >= deadline:
                    break
                pump()
            pump()
            actual = child.poll()
            require(actual == status, f"{label}: expected exit {status}, got {actual}")
            require(termios.tcgetattr(slave) == original, f"{label}: demo left termios changed")
            for mode in (b"1049", b"2004", b"1004", b"1000", b"1006"):
                require(b"\x1b[?" + mode + b"h" in transcript and
                        b"\x1b[?" + mode + b"l" in transcript,
                        "terminal setup and teardown did not balance")
            require(b"\x1b]52;" not in transcript, "demo emitted a clipboard write")
        finally:
            if child is not None and child.poll() is None:
                child.kill()
                child.wait(timeout=1)
            termios.tcsetattr(slave, termios.TCSANOW, original)
            os.close(master)
            os.close(slave)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    suffix = ".exe" if os.name == "nt" else ""
    parser.add_argument("--desktop", type=Path, default=ROOT / f"target/debug/taskforest-n{suffix}")
    parser.add_argument("--terminal", type=Path, default=ROOT / f"target/debug/taskforest-nt{suffix}")
    parser.add_argument("--pty", action="store_true", help="also check POSIX restoration on q, Ctrl+C and SIGTERM")
    options = parser.parse_args()
    if options.pty and os.name != "posix":
        parser.error("--pty requires a POSIX pseudo-terminal")

    scratch_root = ROOT / ".tmp"
    scratch_root.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=scratch_root, prefix="nsh-cli-protocol-") as temporary:
        scratch = Path(temporary)
        env = isolated_env(scratch)
        protocol(options.desktop.resolve(), options.terminal.resolve(), scratch, env)
        if options.pty:
            terminal_cleanup(options.terminal.resolve(), scratch, env)
        require(not any(scratch.iterdir()), "NSH launch touched the isolated profile or working directory")

    suffix = " (including POSIX demo terminal restoration)" if options.pty else ""
    print(f"NSH headless command protocol: PASS{suffix}")
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
        sys.exit(f"NSH command verification failed: {error}")
