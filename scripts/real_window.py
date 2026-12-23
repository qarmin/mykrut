#!/usr/bin/env python3
"""Opens mykrut (mock mode) in real windows and checks that its bars stay where they belong.

usage: real_window.py [BINARY] [--shots DIR]     (default target/debug/mykrut, tmp/screens/real_window)

Every case runs in an X server of its own (Xvfb), with and without the frame mykrut draws itself, or under weston,
which draws no frames, like GNOME. The window is driven through the control socket: Places, Tree with folders
expanded, Trash, Recent, Starred, back to Places. After each step the status bar has to end at the bottom of the
window, the sidebar has to end above it, and nothing around the sidebar may have moved. A window nobody touches has to
draw nothing. The pictures are what the display server shows. Exit code 1 when a check fails.
"""

import argparse
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
TOLERANCE = 1.0
# longer than the period of every timer of the application
IDLE_SECONDS = 5.0
SETTLE_TIMEOUT = 30.0
# generous: a debug build on a loaded machine
START_TIMEOUT = 120.0
X_CASES = [
    # width, height, scale
    (1100, 700, 1.0),
    (1000, 1400, 1.0),
    (1000, 450, 1.0),
    (640, 700, 1.0),
    (1920, 1000, 1.0),
    (1375, 875, 1.25),
    (2200, 1400, 2.0),
]
WESTON_SIZE = (1600, 1100)
STEPS = [
    ("places", None),
    ("tree", "sidebar-modes-1"),
    ("tree-expanded", "side-tree-row-2-mark"),
    ("tree-collapsed", "side-tree-row-0-mark"),
    ("places-again", "sidebar-modes-0"),
    ("recent", "place-1497"),
    ("starred", "place-1496"),
    ("trash", "place-7"),
    ("home", "place-0"),
    ("split", "split-btn"),
    ("split-closed", "split-btn"),
]
FIXED = ["window-frame-title", "menubar", "toolbar", "places", "status-bar"]


class Control:
    """The JSON-RPC control protocol of zelazo, one message per line."""

    def __init__(self, path: Path) -> None:
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.settimeout(30)
        self.socket.connect(str(path))
        self.lines = self.socket.makefile("r", encoding="utf-8")
        self.id = 0

    def call(self, method: str, **params: object) -> dict:
        self.id += 1
        request = {"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}
        self.socket.sendall((json.dumps(request) + "\n").encode())
        while line := self.lines.readline():
            answer = json.loads(line)
            if answer.get("id") == self.id:
                if "error" in answer:
                    raise RuntimeError(f"{method} {params}: {answer['error']}")
                return answer["result"]
        raise RuntimeError(f"{method}: the window closed the connection")

    def rects(self) -> dict[str, dict]:
        return {node["key"]: node["rect"] for node in self.call("tree")["nodes"]}

    def click(self, key: str) -> None:
        self.call("input", action="click", target={"key": key})

    def show_place(self, key: str) -> None:
        """Scrolls the sidebar until the whole entry `key` is on the screen: a click on a cut one would miss it."""
        rects = self.rects()
        below = bottom(rects[key]) - bottom(rects["places"])
        above = rects["places"]["y"] - rects[key]["y"]
        if below > 0 or above > 0:
            self.call("input", action="scroll", target={"key": "places"}, dx=0, dy=below if below > 0 else -above)


def wait_for(what: str, ready, process: subprocess.Popen) -> None:
    end = time.monotonic() + START_TIMEOUT
    while time.monotonic() < end:
        if ready():
            return
        if process.poll() is not None:
            raise RuntimeError(f"{what}: the process ended with {process.returncode}")
        time.sleep(0.1)
    raise RuntimeError(f"{what} did not come up")


def bottom(rect: dict) -> float:
    return rect["y"] + rect["height"]


def check(rects: dict, height: float, before: dict | None) -> list[str]:
    faults = []
    status, rule, sidebar = rects["status-bar"], rects["status-rule"], rects["places"]
    if abs(bottom(status) - height) > TOLERANCE:
        faults.append(f"the status bar ends at {bottom(status)} of {height}")
    if abs(bottom(sidebar) - rule["y"]) > TOLERANCE:
        faults.append(f"the sidebar ends at {bottom(sidebar)}, the status bar starts at {rule['y']}")
    if before:
        faults += [f"{key} moved from {before[key]} to {rects.get(key)}" for key in before if before[key] != rects.get(key)]
    return faults


def walk(name: str, control: Control, window_height, capture, shots: Path) -> int:
    failed = 0
    before = None
    for step, key in STEPS:
        if key:
            if key.startswith("place-"):
                control.show_place(key)
            control.click(key)
        time.sleep(0.5)
        rects = control.rects()
        faults = check(rects, window_height(), before)
        before = before or {key: rects[key] for key in FIXED if key in rects}
        capture(shots / f"{name}-{step}.png")
        failed += len(faults)
        print(f"{'FAIL' if faults else 'ok  '} {name} {step}", *faults, sep="\n       " if faults else " ", flush=True)
    return failed + idle_frames(name, control)


def settle(control: Control) -> None:
    """Waits until the work of the last step is over: on a loaded machine it goes on for a while."""
    end = time.monotonic() + SETTLE_TIMEOUT
    frames = -1
    while time.monotonic() < end and frames != (frames := control.call("window")["presented_frames"]):
        time.sleep(1.0)


def texts(control: Control) -> dict[str, str]:
    return {node["key"]: node["text"] for node in control.call("tree")["nodes"] if node.get("text")}


def idle_frames(name: str, control: Control) -> int:
    settle(control)
    before = control.call("window")["presented_frames"]
    seen, last = texts(control), max((entry["seq"] for entry in control.call("log")), default=0)
    time.sleep(IDLE_SECONDS)
    drawn = control.call("window")["presented_frames"] - before
    print(f"{'FAIL' if drawn else 'ok  '} {name} idle: {drawn} frames in {IDLE_SECONDS:g} s", flush=True)
    if drawn:
        changed = {key: text for key, text in texts(control).items() if seen.get(key) != text}
        print("       messages:", [entry["message"][:80] for entry in control.call("log", after=last)])
        print("       texts that changed (free space does while something fills the disk):", changed, flush=True)
    return int(drawn > 0)


def launch(binary: Path, env: dict, control: Path, size: tuple[int, int]) -> subprocess.Popen:
    return subprocess.Popen(
        [binary, "--mock", "--window", f"{size[0]}x{size[1]}", "--control", control],
        env=env,
        stdout=subprocess.DEVNULL,
        stderr=(control.parent / "mykrut.log").open("w"),
    )


def stop(*processes: subprocess.Popen) -> None:
    for process in processes:
        process.terminate()
        try:
            process.wait(10)
        except subprocess.TimeoutExpired:
            process.kill()


def x11_case(binary: Path, shots: Path, number: int, case: tuple, frame: bool) -> int:
    width, height, scale = case
    name = f"x11-{width}x{height}@{scale}-{'own' if frame else 'no'}-frame"
    display = f":{170 + number}"
    with tempfile.TemporaryDirectory() as tmp:
        server = subprocess.Popen(
            ["Xvfb", display, "-screen", "0", f"{width}x{height}x24", "-nolisten", "tcp"], stderr=subprocess.DEVNULL
        )
        env = {key: value for key, value in os.environ.items() if key != "WAYLAND_DISPLAY"}
        env |= {
            "DISPLAY": display,
            "WINIT_X11_SCALE_FACTOR": str(scale),
            "ZELAZO_OWN_DECORATIONS": str(int(frame)),
        }
        apps = []
        try:
            wait_for("Xvfb", lambda: Path(f"/tmp/.X11-unix/X{display[1:]}").exists(), server)
            control = Path(tmp) / "control"
            apps.append(launch(binary, env, control, (round(width / scale), round(height / scale))))
            wait_for(name, control.exists, apps[0])

            def capture(path: Path) -> None:
                subprocess.run(["import", "-window", "root", path], env=env, check=True)

            time.sleep(1.5)
            return walk(name, Control(control), lambda: height / scale, capture, shots)
        finally:
            stop(*apps, server)


def weston_case(binary: Path, shots: Path, maximized: bool) -> int:
    name = f"wayland-{'maximized' if maximized else 'window'}"
    size = (1100, 700)
    with tempfile.TemporaryDirectory() as tmp:
        env = {key: value for key, value in os.environ.items() if key != "DISPLAY"}
        env |= {"XDG_RUNTIME_DIR": tmp, "WAYLAND_DISPLAY": "wayland-mykrut"}
        server = subprocess.Popen(
            ["weston", "--backend=headless", "--renderer=pixman", "--debug", "--socket=wayland-mykrut", "--idle-time=0"]
            + [f"--width={WESTON_SIZE[0]}", f"--height={WESTON_SIZE[1]}"],
            env=env,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        apps = []
        try:
            wait_for("weston", (Path(tmp) / "wayland-mykrut").exists, server)
            control_path = Path(tmp) / "control"
            apps.append(launch(binary, env, control_path, size))
            wait_for(name, control_path.exists, apps[0])
            time.sleep(1.5)
            control = Control(control_path)
            if maximized:
                control.click("window-frame-maximize")
                time.sleep(1.0)

            def height() -> float:
                return bottom(control.rects()["window-frame"])

            def capture(path: Path) -> None:
                with tempfile.TemporaryDirectory() as out:
                    subprocess.run(["weston-screenshooter"], env=env, cwd=out, check=True, stdout=subprocess.DEVNULL)
                    shutil.move(next(Path(out).glob("*.png")), path)

            if maximized and height() <= size[1]:
                print(f"FAIL {name}: still {height()} high after a press on maximize")
                return 1
            return walk(name, control, height, capture, shots)
        finally:
            stop(*apps, server)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("binary", nargs="?", type=Path, default=ROOT / "target/debug/mykrut")
    parser.add_argument("--shots", type=Path, default=ROOT / "tmp/screens/real_window")
    args = parser.parse_args()
    args.shots.mkdir(parents=True, exist_ok=True)
    binary = args.binary.resolve()
    failed = weston_case(binary, args.shots, False) + weston_case(binary, args.shots, True)
    cases = [(case, frame) for case in X_CASES for frame in (False, True)]
    for number, (case, frame) in enumerate(cases):
        failed += x11_case(binary, args.shots, number, case, frame)
    print(f"{failed} faults, pictures in {args.shots}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
