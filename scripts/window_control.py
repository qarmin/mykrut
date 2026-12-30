"""What the scripts that open mykrut in real windows share: the control socket and the check of the bars."""

import json
import socket
import subprocess
import time
from pathlib import Path

TOLERANCE = 1.0
# generous: a debug build on a loaded machine
START_TIMEOUT = 120.0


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
    status, rule, sidebar = rects["status-bar"], rects["status-rule"], rects["sidebar"]
    if abs(bottom(status) - height) > TOLERANCE:
        faults.append(f"the status bar ends at {bottom(status)} of {height}")
    if abs(bottom(sidebar) - rule["y"]) > TOLERANCE:
        faults.append(f"the sidebar ends at {bottom(sidebar)}, the status bar starts at {rule['y']}")
    if before:
        faults += [
            f"{key} moved from {before[key]} to {rects.get(key)}" for key in before if before[key] != rects.get(key)
        ]
    return faults


def launch(binary: Path, env: dict, control: Path, arguments: list[str]) -> subprocess.Popen:
    return subprocess.Popen(
        [binary, "--mock", "--control", control, *arguments],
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
