"""mykrut in a real window of mutter, the compositor of GNOME, driven by a pointer and keys like those of a user.

Used by real_window.py. Mutter runs headless with a session bus of its own; its remote desktop interface gives the
pointer and the keyboard, so presses go the whole way through the compositor and the frame mykrut draws itself.
"""

import os
import subprocess
import tempfile
import time
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from pathlib import Path

from gi.repository import Gio, GLib
from window_control import Control, bottom, check, launch, stop, wait_for

MONITOR = (1600, 1100)
SERVICE = "org.gnome.Mutter.RemoteDesktop"
LEFT_BUTTON = 0x110
SUPER, ARROW_LEFT = 0xFFEB, 0xFF51
DRAG_STEPS = 12
# mutter rounds each move of a pulled corner to whole pixels
ROUNDING = 2
ANSWER_TIMEOUT = 10.0
TITLE = "window-frame-title-text"


class Seat:
    """The pointer and the keyboard of mutter."""

    def __init__(self, address: str) -> None:
        flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
        self.bus = Gio.DBusConnection.new_for_address_sync(address, flags, None, None)
        path = "/" + SERVICE.replace(".", "/")
        self.session = self.bus.call_sync(SERVICE, path, SERVICE, "CreateSession", None, None, 0, -1, None).unpack()[0]
        self.call("Start")
        # the seat has no pointer until it moved once, and a client that learns of it late misses the first press
        self.by(1, 1)

    def call(self, method: str, signature: str = "", *values: object) -> None:
        body = GLib.Variant(signature, values) if signature else None
        self.bus.call_sync(SERVICE, self.session, f"{SERVICE}.Session", method, body, None, 0, -1, None)

    def by(self, dx: float, dy: float) -> None:
        self.call("NotifyPointerMotionRelative", "(dd)", float(dx), float(dy))

    def to(self, x: float, y: float) -> None:
        self.by(-10 * MONITOR[0], -10 * MONITOR[1])
        self.by(x, y)
        time.sleep(0.2)

    def button(self, down: bool) -> None:
        self.call("NotifyPointerButton", "(ib)", LEFT_BUTTON, down)

    def click(self, times: int = 1) -> None:
        for down in (True, False) * times:
            self.button(down)
            time.sleep(0.05)

    def chord(self, *keys: int) -> None:
        for down in (True, False):
            for key in keys if down else reversed(keys):
                self.call("NotifyKeyboardKeysym", "(ub)", key, down)
                time.sleep(0.05)


@contextmanager
def mutter_window(binary: Path, arguments: list[str], extra: dict[str, str]) -> Iterator[tuple[Control, Seat]]:
    with tempfile.TemporaryDirectory() as tmp:
        env = {key: value for key, value in os.environ.items() if key not in ("DISPLAY", "WAYLAND_DISPLAY")}
        env |= {"XDG_RUNTIME_DIR": tmp} | extra
        bus = subprocess.Popen(
            ["dbus-daemon", "--session", "--nofork", "--print-address"], stdout=subprocess.PIPE, env=env, text=True
        )
        running = [bus]
        try:
            assert bus.stdout is not None
            env["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
            command = ["mutter", "--headless", "--wayland", "--no-x11", "--wayland-display", "wayland-mykrut"]
            server = subprocess.Popen(
                [*command, "--virtual-monitor", f"{MONITOR[0]}x{MONITOR[1]}"], env=env, stderr=subprocess.DEVNULL
            )
            running.insert(0, server)
            wait_for("mutter", (Path(tmp) / "wayland-mykrut").exists, server)
            time.sleep(1.0)
            seat = Seat(env["DBUS_SESSION_BUS_ADDRESS"])
            control = Path(tmp) / "control"
            app = launch(binary, env | {"WAYLAND_DISPLAY": "wayland-mykrut"}, control, arguments)
            running.insert(0, app)
            wait_for("the window under mutter", control.exists, app)
            time.sleep(2.0)
            yield Control(control), seat
        finally:
            stop(*running)


def size(control: Control) -> tuple[int, int]:
    window = control.call("window")
    return window["width"], window["height"]


def point(control: Control, origin: tuple[float, float], key: str) -> tuple[float, float]:
    rect = control.rects()[key]
    return origin[0] + rect["x"] + rect["width"] / 2, origin[1] + rect["y"] + rect["height"] / 2


def report(name: str, step: str, faults: list[str]) -> int:
    print(
        f"{'FAIL' if faults else 'ok  '} mutter-{name} {step}", *faults, sep="\n       " if faults else " ", flush=True
    )
    return len(faults)


def layout_faults(control: Control, before: dict | None = None) -> list[str]:
    rects = control.rects()
    return check(rects, bottom(rects["window-frame"]), before)


def expect(control: Control, wanted: tuple[int, int]) -> list[str]:
    def near(got: tuple[int, int]) -> bool:
        return all(abs(one - other) <= ROUNDING for one, other in zip(got, wanted, strict=True))

    end = time.monotonic() + ANSWER_TIMEOUT
    while not near(got := size(control)) and time.monotonic() < end:
        time.sleep(0.1)
    time.sleep(0.5)
    return ([] if near(got) else [f"the window is {got}, not {wanted}"]) + layout_faults(control)


def shows_tree(control: Control, wanted: bool) -> bool:
    end = time.monotonic() + ANSWER_TIMEOUT
    while (shown := "side-tree-row-0" in control.rects()) != wanted and time.monotonic() < end:
        time.sleep(0.1)
    return shown == wanted


def drag_corner(control: Control, seat: Seat, corner: tuple[float, float], by: tuple[float, float]) -> list[str]:
    """Pulls the lower right corner; the bars have to be right in every size on the way, too."""
    seat.to(corner[0] - 4, corner[1] - 4)
    seat.button(True)
    faults = []
    for _ in range(DRAG_STEPS):
        seat.by(by[0] / DRAG_STEPS, by[1] / DRAG_STEPS)
        time.sleep(0.05)
        faults += layout_faults(control)
    seat.button(False)
    return faults


def pointer_case(binary: Path, shots: Path, walk: Callable) -> int:
    start = (1100, 700)
    # mutter puts the first window into the middle
    origin = ((MONITOR[0] - start[0]) / 2, (MONITOR[1] - start[1]) / 2)
    with mutter_window(binary, ["--window", f"{start[0]}x{start[1]}"], {}) as (control, seat):

        def capture(path: Path) -> None:
            control.call("screenshot", source="window", path=str(path.resolve()))

        failed = walk("mutter", control, lambda: size(control)[1], capture, shots)

        def step(name: str, faults: list[str]) -> None:
            nonlocal failed
            capture(shots / f"mutter-{name}.png")
            failed += report("pointer", name, faults)

        def press(key: str, at: tuple[float, float], times: int = 1) -> None:
            seat.to(*point(control, at, key))
            seat.click(times)

        fixed = control.rects()
        fixed = {key: fixed[key] for key in ("menubar", "toolbar", "sidebar", "places", "status-bar")}
        for name, key in (("tree", "sidebar-modes-1"), ("places", "sidebar-modes-0")):
            press(key, origin)
            faults = [] if shows_tree(control, name == "tree") else ["the press changed nothing"]
            step(name, faults + layout_faults(control, fixed))
        corner = (origin[0] + start[0], origin[1] + start[1])
        for name, by in (("wider", (200, 150)), ("narrower", (-600, -350)), ("back", (400, 200))):
            wanted = tuple(old + change for old, change in zip(size(control), by, strict=True))
            faults = drag_corner(control, seat, corner, by)
            corner = (corner[0] + by[0], corner[1] + by[1])
            step(name, faults + expect(control, wanted))
        press(TITLE, origin, times=2)
        step("maximized", expect(control, MONITOR))
        press("window-frame-maximize", (0, 0))
        step("restored", expect(control, start))
        seat.chord(SUPER, ARROW_LEFT)
        step("tiled", expect(control, (MONITOR[0] // 2, MONITOR[1])))
        return failed


def restored_case(binary: Path, shots: Path) -> int:
    """A window closed maximized over the tree comes back so, and knows the size it had before."""
    with tempfile.TemporaryDirectory() as tmp:
        settings = Path(tmp) / "settings.toml"
        settings.write_text("window_size = [900, 600]\nwindow_maximized = true\nsidebar_tree = true\n")
        with mutter_window(binary, [], {"MYKRUT_MOCK_SETTINGS": str(settings)}) as (control, seat):
            path = shots / "mutter-start-maximized.png"
            faults = expect(control, MONITOR)
            control.call("screenshot", source="window", path=str(path.resolve()))
            failed = report("start", "maximized", faults)
            seat.to(*point(control, (0, 0), "window-frame-maximize"))
            seat.click()
            return failed + report("start", "unmaximized", expect(control, (900, 600)))


def mutter_cases(binary: Path, shots: Path, walk: Callable) -> int:
    return pointer_case(binary, shots, walk) + restored_case(binary, shots)
