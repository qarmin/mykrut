#!/usr/bin/env python3
"""Opens mykrut (mock mode) in real windows and checks that its bars stay where they belong.

usage: real_window.py [BINARY] [--shots DIR] [--only-mutter]     (default target/debug/mykrut, tmp/screens/real_window)

Every case runs in an X server of its own (Xvfb), with and without the frame mykrut draws itself, or under weston,
which draws no frames, or under mutter, the compositor of GNOME (mutter_window.py: presses of a real pointer, a pulled
corner, maximizing, tiling, a start with the state of the last window). The window is driven through the control socket: Places, Tree with folders
expanded, Trash, Recent, Starred, back to Places. After each step the status bar has to end at the bottom of the
window, the sidebar has to end above it, and nothing around the sidebar may have moved. A window nobody touches has to
draw nothing. The pictures are what the display server shows. Exit code 1 when a check fails.
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from window_control import Control, bottom, check, launch, stop, wait_for

ROOT = Path(__file__).resolve().parent.parent
# longer than the period of every timer of the application
IDLE_SECONDS = 5.0
# a frame that shows how much room is left on the disk is work, not idle drawing
FREE_SPACE_TEXTS = {"root-usage-text", "status-free"}
SETTLE_TIMEOUT = 30.0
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
RESIZES = [(1500, 1300), (900, 560), (700, 1500), (1100, 700)]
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
FIXED = ["window-frame-title", "menubar", "toolbar", "sidebar", "places", "status-bar"]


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
    changed = {key: text for key, text in texts(control).items() if seen.get(key) != text}
    fault = drawn > 1 or (drawn == 1 and not (changed and changed.keys() <= FREE_SPACE_TEXTS))
    print(f"{'FAIL' if fault else 'ok  '} {name} idle: {drawn} frames in {IDLE_SECONDS:g} s", flush=True)
    if drawn:
        print("       messages:", [entry["message"][:80] for entry in control.call("log", after=last)])
        print("       texts that changed:", changed, flush=True)
    return int(fault)


def resized(name: str, control: Control, env: dict, scale: float) -> int:
    """The bars after the window got other sizes while it ran, in pixels of the display."""
    window = subprocess.run(
        ["xdotool", "search", "--onlyvisible", "--name", "mykrut"], env=env, check=True, capture_output=True, text=True
    ).stdout.split()[-1]
    failed = 0
    for width, height in RESIZES:
        subprocess.run(["xdotool", "windowsize", window, str(width), str(height)], env=env, check=True)
        time.sleep(0.7)
        faults = check(control.rects(), height / scale, None)
        failed += len(faults)
        print(f"{'FAIL' if faults else 'ok  '} {name} resized to {width}x{height}", *faults, flush=True)
    return failed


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
            apps.append(launch(binary, env, control, ["--window", f"{round(width / scale)}x{round(height / scale)}"]))
            wait_for(name, control.exists, apps[0])

            def capture(path: Path) -> None:
                subprocess.run(["import", "-window", "root", path], env=env, check=True)

            time.sleep(1.5)
            window = Control(control)
            failed = walk(name, window, lambda: height / scale, capture, shots)
            return failed + resized(name, window, env, scale)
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
            apps.append(launch(binary, env, control_path, ["--window", f"{size[0]}x{size[1]}"]))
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
    parser.add_argument("--only-mutter", action="store_true", help="only the windows of GNOME, about a minute")
    args = parser.parse_args()
    args.shots.mkdir(parents=True, exist_ok=True)
    binary = args.binary.resolve()
    failed = 0
    if shutil.which("mutter"):
        # needs the GObject bindings of Python, which a machine without GNOME may lack
        from mutter_window import mutter_cases

        failed += mutter_cases(binary, args.shots, walk)
    else:
        print("skip mutter: not installed")
    if args.only_mutter:
        return int(failed > 0)
    failed += weston_case(binary, args.shots, False) + weston_case(binary, args.shots, True)
    cases = [(case, frame) for case in X_CASES for frame in (False, True)]
    for number, (case, frame) in enumerate(cases):
        failed += x11_case(binary, args.shots, number, case, frame)
    print(f"{failed} faults, pictures in {args.shots}")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
