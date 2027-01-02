"""Exercise the installed Windows client through its own Win32 window.

Use a test machine, with the game in the foreground. Does not operate other
applications or capture the desktop. Run with --bundle <unpacked game>
and optionally --backend dx12 or --backend vulkan.
"""
import argparse
from contextlib import ExitStack
import ctypes as ct
from ctypes import wintypes as wt
import os
from pathlib import Path
import re
import subprocess
import tempfile
import time


def game_window(pid):
    """Only accept a visible window belonging to the client launched by this test."""
    found = []
    user = ct.WinDLL("user32", use_last_error=True)
    visit = ct.WINFUNCTYPE(wt.BOOL, wt.HWND, wt.LPARAM)
    user.EnumWindows.argtypes = [visit, wt.LPARAM]
    user.IsWindowVisible.argtypes = [wt.HWND]
    user.GetWindowThreadProcessId.argtypes = [wt.HWND, ct.POINTER(wt.DWORD)]
    user.GetWindowTextW.argtypes = [wt.HWND, wt.LPWSTR, ct.c_int]

    @visit
    def callback(hwnd, _):
        owner = wt.DWORD()
        user.GetWindowThreadProcessId(hwnd, ct.byref(owner))
        if owner.value == pid and user.IsWindowVisible(hwnd):
            name = ct.create_unicode_buffer(200)
            user.GetWindowTextW(hwnd, name, len(name))
            if name.value.startswith("BREAKWATER"):
                found.append(hwnd)
        return True

    if not user.EnumWindows(callback, 0):
        raise ct.WinError(ct.get_last_error())
    if len(found) != 1:
        raise RuntimeError(f"Expected one client window for PID {pid}, found {len(found)}")
    return found[0]


def send(pid, msg, value=0, flags=0):
    hwnd = game_window(pid)
    post = ct.WinDLL("user32", use_last_error=True).PostMessageW
    post.argtypes = (wt.HWND, wt.UINT, wt.WPARAM, wt.LPARAM)
    post.restype = wt.BOOL
    if not post(hwnd, msg, value, flags):
        raise ct.WinError(ct.get_last_error())


def wait(process, trace, pattern, timeout=80):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline and process.poll() is None:
        data = trace.read_text(encoding="utf-8", errors="replace")
        match = re.search(pattern, data)
        if match:
            return match
        time.sleep(.04)
    raise RuntimeError(f"Missing {pattern!r}, exit {process.poll()}\n"
                       + trace.read_text(encoding="utf-8", errors="replace")[-2500:])


def stop(process):
    if process.poll() is None:
        process.terminate()
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()


def exercise(bundle, venue, backend):
    env = dict(os.environ, BREAKWATER_ASSETS=str(bundle / "assets"), RUST_LOG="info", NO_COLOR="1")
    if backend:
        env["WGPU_BACKEND"] = backend
    with tempfile.TemporaryDirectory(prefix="Tide Squad ") as folder, ExitStack() as jobs:
        def launch(name, *args):
            trace = Path(folder, name+".log")
            output = jobs.enter_context(trace.open("wb"))
            proc = subprocess.Popen([bundle / (name+".exe"), *args], cwd=folder,
                                    env=env, stdout=output, stderr=subprocess.STDOUT)
            jobs.callback(stop, proc)
            return proc, trace

        # Let Windows pick the port and read it back from the bound socket.
        server, server_log = launch("breakwater-server", "--bind", "127.0.0.1:0",
                                    "--map", venue, "--mode", "tdm", "--buy", "2",
                                    "--tickrate", "64", "--wait", "0", "--no-bots",
                                    "--receive-worker")
        endpoint = wait(server, server_log, r"server ready listen=(127\.0\.0\.1:\d+)")[1]
        client, trace = launch("breakwater", "--connect", endpoint, "--trace-input",
                               "--preset", "Low", "--size", "960x540")
        wait(client, trace, "joined match")
        wait(client, trace, "full material set ready")
        wait(server, server_log, r"phase=Live")
        time.sleep(.4)
        # Middle button at the centre of this client area, then X. The two
        # events per tap may land between simulation ticks.
        center = (270 << 16) | 480
        send(client.pid, 0x0207, 0x10, center)
        send(client.pid, 0x0208, 0, center)
        first = wait(client, trace, r'squad callout .*?kind=Rally tick=(\d+) area="([^"]+)"', 20)
        time.sleep(2.25)
        send(client.pid, 0x0100, 0x58, 0x002D0001)
        send(client.pid, 0x0101, 0x58, 0xC02D0001)
        last = wait(client, trace, r'squad callout .*?kind=Danger tick=(\d+) area="([^"]+)"', 20)
        if int(last[1])-int(first[1]) < 128:
            raise AssertionError("Server cooldown failed")
        time.sleep(.6)
        data = trace.read_text(encoding="utf-8", errors="replace")
        if data.count("squad callout") != 2 or f'loaded arena map="{venue}"' not in data:
            raise AssertionError(data[-1800:])
        send(client.pid, 0x0010)  # WM_CLOSE
        if client.wait(timeout=25):
            raise AssertionError("The Windows client failed to exit normally")
        if Path(folder, "user/last-error.txt").exists():
            raise AssertionError("Error report in isolated profile")
        print("PASS", venue, first.group(0), last.group(0), flush=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", type=Path, required=True)
    parser.add_argument("--backend", choices=("vulkan", "dx12"))
    options = parser.parse_args()
    if os.name != "nt":
        parser.error("Requires native Windows")
    for arena in ("caldera", "fjell"):
        exercise(options.bundle.resolve(), arena, options.backend)
