#!/usr/bin/env python3
"""Maximize Leaf from outside, change its contents, restore it, and check its size each time.

Usage: check_windows_maximize.py LEAF.EXE (on Windows)
"""
import ctypes
import os
import subprocess
import sys
import tempfile
import time
from ctypes import wintypes

user = ctypes.windll.user32
user.SetProcessDPIAware()
SYSCOMMAND, MAXIMIZE, RESTORE = 0x112, 0xF030, 0xF120
SHOW_MAXIMIZED, SHOW_MINIMIZED, SHOW_RESTORED = 3, 6, 9
F9 = 0x78


def rect(window):
    r = wintypes.RECT()
    user.GetWindowRect(window, ctypes.byref(r))
    return r.left, r.top, r.right - r.left, r.bottom - r.top


def find(pid):
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, wintypes.HWND, wintypes.LPARAM)
    def look(window, _):
        owner = wintypes.DWORD()
        user.GetWindowThreadProcessId(window, ctypes.byref(owner))
        if owner.value == pid and user.IsWindowVisible(window) and rect(window)[2] > 400:
            found.append(window)
        return True

    user.EnumWindows(look, 0)
    return found[0] if found else None


def keeps(window, size):
    """Show and hide the sidebar, twice."""
    good = True
    for _ in range(4):
        user.keybd_event(F9, 0, 0, 0)
        user.keybd_event(F9, 0, 2, 0)
        time.sleep(1.5)
        good &= rect(window) == size
        print(f"  F9: {rect(window)}, maximized {user.IsZoomed(window)}")
    return good


WAYS = {
    "Windows menu": (
        lambda w: user.PostMessageW(w, SYSCOMMAND, MAXIMIZE, 0),
        lambda w: user.PostMessageW(w, SYSCOMMAND, RESTORE, 0),
    ),
    "ShowWindow": (
        lambda w: user.ShowWindow(w, SHOW_MAXIMIZED),
        lambda w: user.ShowWindow(w, SHOW_RESTORED),
    ),
}


def check(executable, name, maximize, restore):
    folder = tempfile.mkdtemp()
    env = os.environ | {
        "LANGUAGE": "en",
        "GSK_RENDERER": "cairo",
        "APPDATA": os.path.join(folder, "roaming"),
        "LOCALAPPDATA": os.path.join(folder, "local"),
    }
    app = subprocess.Popen([executable], env=env)
    try:
        window = None
        for _ in range(60):
            time.sleep(0.5)
            window = find(app.pid)
            if window:
                break
        if not window:
            print(f"{name}: no window")
            return False
        time.sleep(4)
        user.SetForegroundWindow(window)
        time.sleep(1)
        before = rect(window)
        maximize(window)
        time.sleep(3)
        big = rect(window)
        print(f"{name}: opened {before}, maximized {big}")
        good = bool(user.IsZoomed(window)) and keeps(window, big)
        user.ShowWindow(window, SHOW_MINIMIZED)
        time.sleep(2)
        user.ShowWindow(window, SHOW_RESTORED)
        time.sleep(2)
        print(f"  minimized and back: {rect(window)}")
        good &= rect(window) == big
        restore(window)
        time.sleep(2)
        print(f"  restored: {rect(window)}")
        good &= rect(window) == before and keeps(window, before)
        print("  good" if good else "  WRONG", flush=True)
        return good
    finally:
        app.kill()
        app.wait()


if __name__ == "__main__":
    results = [check(sys.argv[1], name, *ways) for name, ways in WAYS.items()]
    if not all(results):
        sys.exit(1)
    print("WINDOWS_MAXIMIZE_OK")
