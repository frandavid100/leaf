#!/usr/bin/env python3
"""Type real keys in Leaf on a Mac and look at the document that it saves.

Usage: check_macos_keys.py LEAF (the program inside Leaf.app)
"""
import base64
import os
import re
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

W = 'xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"'
PARTS = {
    "[Content_Types].xml": '<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">'
    '<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>'
    '<Override PartName="/word/document.xml" ContentType='
    '"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/></Types>',
    "_rels/.rels": '<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">'
    '<Relationship Id="r1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/'
    'officeDocument" Target="word/document.xml"/></Relationships>',
    "word/document.xml": f"<w:document {W}><w:body><w:p><w:r><w:t>one two three</w:t></w:r></w:p>"
    "</w:body></w:document>",
}
LEFT, RIGHT, DOWN, BACKSPACE, ESCAPE, RETURN = 123, 124, 125, 51, 53, 36
ONE, TWO, SLASH = 18, 19, 44
failed = []


def script(*lines):
    command = ["osascript"]
    for line in lines:
        command += ["-e", line]
    result = subprocess.run(command, capture_output=True, text=True, timeout=30)
    if result.returncode:
        print("osascript:", result.stderr.strip())
    return result.stdout.strip()


def press(key, *held):
    """A character, or the code of a key, with others held."""
    what = f'keystroke "{key}"' if isinstance(key, str) else f"key code {key}"
    using = f" using {{{', '.join(f'{name} down' for name in held)}}}" if held else ""
    script(f'tell application "System Events" to {what}{using}')
    time.sleep(0.4)


def write(text):
    for character in text:
        press(character)


def saved(document):
    press("s", "command")
    time.sleep(1.5)
    with zipfile.ZipFile(document) as package:
        xml = package.read("word/document.xml").decode()
    return "".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)</w:t>", xml)), xml


def check(name, document, good):
    """The machine may be slow: save and look again for a while."""
    for _ in range(6):
        seen = saved(document)
        if good(*seen):
            print("ok   ", name, flush=True)
            return
        time.sleep(2)
    print("WRONG", name, repr(seen[0]), seen[1][seen[1].find("<w:body>") :][:600], flush=True)
    failed.append(name)


def picture(name):
    """Runs can't be looked at while they last, so the log keeps a small screenshot."""
    path = Path(tempfile.gettempdir()) / f"{name}.jpg"
    subprocess.run(["screencapture", "-x", "-t", "jpg", path], check=False)
    subprocess.run(["sips", "-Z", "1100", path], check=False, capture_output=True)
    if path.exists():
        print(f"PICTURE {name} {base64.b64encode(path.read_bytes()).decode()}", flush=True)


MENU = 'tell application "System Events" to tell (first process whose name contains "leaf") to '


def system_menu(app):
    """The menu that macOS shows with the name of the application, and quitting from outside."""
    items = "every menu item of menu 1 of menu bar item 2 of menu bar 1"
    print("MENU", script(MENU + f"get {{name, enabled}} of {items}"), flush=True)
    for name, place in [("about", 1), ("updates", 2), ("preferences", 4), ("quit", -1)]:
        item = f"menu item {place} of menu 1 of menu bar item 2 of menu bar 1"
        # System Events may not find the menu for a while after a dialog closes.
        for _ in range(40):
            enabled = script(MENU + f"get enabled of {item}")
            if enabled:
                break
            time.sleep(3)
        good = enabled == "true"
        print("ok   " if good else "WRONG", f"the {name} entry works in the system menu", flush=True)
        if not good:
            failed.append(name)
        elif name in ("about", "preferences"):
            script(MENU + f"click {item}")
            time.sleep(15)
            picture(f"menu-{name}")
            press(ESCAPE)
            time.sleep(2)
    write("B")
    time.sleep(1)
    bundle = Path(sys.argv[1]).resolve().parents[2]
    script("ignoring application responses", f'tell application "{bundle}" to quit', "end ignoring")
    time.sleep(6)
    asked = app.poll() is None
    print("ok   " if asked else "WRONG", "quitting from the Dock asks about changes", flush=True)
    picture("quit-asks")
    if not asked:
        failed.append("quit asks")
    press(ESCAPE)
    time.sleep(2)


def main():
    document = Path(tempfile.mkdtemp()) / "keys.docx"
    with zipfile.ZipFile(document, "w") as package:
        for name, text in PARTS.items():
            package.writestr(name, text)
    # GitHub's Macs have no graphics card: with OpenGL each new kind of drawing takes seconds.
    app = subprocess.Popen([sys.argv[1], document], env={**os.environ, "GSK_RENDERER": "cairo"})
    try:
        time.sleep(30)
        script(
            'tell application "System Events" to set frontmost of '
            '(first process whose name contains "leaf") to true'
        )
        time.sleep(2)
        picture("open")

        def same(expected):
            return lambda text, _: text == expected

        press(DOWN, "command")
        write(" four")
        check("Cmd+Down goes to the end and Cmd+S saves", document, same("one two three four"))
        press(LEFT, "option")
        write("X")
        check("Option+Left moves by words", document, same("one two three Xfour"))
        press(LEFT, "command")
        write("A")
        check("Cmd+Left goes to the start of the line", document, same("Aone two three Xfour"))
        press("z", "command")
        check("Cmd+Z undoes", document, same("one two three Xfour"))
        press(RIGHT, "command")
        press(BACKSPACE, "option")
        check("Option+Backspace deletes a word", document, same("one two three "))
        press(TWO, "option")
        check("Option types characters", document, lambda text, _: len(text) == 15)
        press("z", "command")
        press(TWO, "command")
        check("Cmd+2 sets the line spacing", document, lambda _, xml: 'w:line="480"' in xml)
        press("m", "control")
        check("Control+M indents", document, lambda _, xml: "<w:ind " in xml)
        press(ONE, "command", "option")
        check("Cmd+Option+1 makes a heading", document, lambda _, xml: "Heading1" in xml)
        press("a", "command")
        press("i", "command")
        check("Cmd+A and Cmd+I make it italic", document, lambda _, xml: "<w:i/>" in xml)
        press("c", "command")
        press(DOWN, "command")
        press("v", "command")
        check("Cmd+C and Cmd+V copy", document, lambda text, _: text.count("one") == 2)
        press("h", "command", "shift")
        time.sleep(4)
        picture("replace")
        press(ESCAPE)
        press(SLASH, "command")
        time.sleep(15)
        picture("shortcuts")
        press(ESCAPE)
        system_menu(app)
        press("s", "command")
        time.sleep(3)
        press("q", "command")
        for _ in range(20):
            if app.poll() is None:
                time.sleep(1)
        if app.poll() is None:
            print("WRONG Cmd+Q doesn't quit", flush=True)
            failed.append("Cmd+Q")
    finally:
        if app.poll() is None:
            picture("end")
            app.kill()


if __name__ == "__main__":
    main()
    if failed:
        sys.exit(1)
    print("MACOS_KEYS_OK")
