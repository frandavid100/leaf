#!/usr/bin/env python3
"""Ask macOS, as VoiceOver does, for the controls of Leaf's window.

Usage: check_macos_reader.py LEAF (the program inside Leaf.app)
"""
import os
import subprocess
import sys
import time

WANTED = ["Main Menu", "Bold", "Undo", "Document Content"]
LIST = """
set found to ""
tell application "System Events" to tell (first process whose name contains "leaf")
    repeat with part in (entire contents of window 1)
        try
            set found to found & (role of part) & " | " & (name of part) & " | " & (description of part) & linefeed
        end try
    end repeat
end tell
return found
"""


def main():
    env = {**os.environ, "GSK_RENDERER": "cairo", "LANGUAGE": "en"}
    app = subprocess.Popen([sys.argv[1], "--test-document"], env=env)
    try:
        missing = WANTED
        seen = ""
        for _ in range(8):
            time.sleep(15)
            if app.poll() is not None:
                sys.exit(f"Leaf closed: {app.returncode}")
            try:
                result = subprocess.run(
                    ["osascript", "-e", LIST], capture_output=True, text=True, timeout=120
                )
            except subprocess.TimeoutExpired:
                print("osascript took too long", flush=True)
                continue
            if result.returncode:
                print("osascript:", result.stderr.strip(), flush=True)
            seen = result.stdout
            missing = [name for name in WANTED if name not in seen]
            if not missing:
                break
        print(seen[:6000])
        if missing:
            sys.exit(f"A screen reader doesn't find: {', '.join(missing)}")
        print("MACOS_READER_OK")
    finally:
        app.kill()


if __name__ == "__main__":
    main()
