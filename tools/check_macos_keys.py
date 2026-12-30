#!/usr/bin/env python3
"""Type real keys in Leaf on a Mac and look at the document that it saves.

Usage: check_macos_keys.py LEAF (the program inside Leaf.app)
"""
import base64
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
LEFT, RIGHT, DOWN, BACKSPACE, ESCAPE, ONE, TWO = 123, 124, 125, 51, 53, 18, 19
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


def saved(document):
    press("s", "command")
    time.sleep(2)
    with zipfile.ZipFile(document) as package:
        xml = package.read("word/document.xml").decode()
    return "".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)</w:t>", xml)), xml


def check(name, good, seen):
    print("ok   " if good else "WRONG", name, "" if good else repr(seen), flush=True)
    if not good:
        failed.append(name)


def picture(name):
    """Runs can't be looked at while they last, so the log keeps a small screenshot."""
    path = Path(tempfile.gettempdir()) / f"{name}.jpg"
    subprocess.run(["screencapture", "-x", "-t", "jpg", path], check=False)
    subprocess.run(["sips", "-Z", "1100", path], check=False, capture_output=True)
    if path.exists():
        print(f"PICTURE {name} {base64.b64encode(path.read_bytes()).decode()}", flush=True)


def main():
    document = Path(tempfile.mkdtemp()) / "keys.docx"
    with zipfile.ZipFile(document, "w") as package:
        for name, text in PARTS.items():
            package.writestr(name, text)
    app = subprocess.Popen([sys.argv[1], document])
    try:
        time.sleep(15)
        script(
            'tell application "System Events" to set frontmost of '
            '(first process whose name contains "leaf") to true'
        )
        time.sleep(2)
        picture("open")
        press(DOWN, "command")
        press(" four")
        text, xml = saved(document)
        check("Cmd+Down goes to the end and Cmd+S saves", text == "one two three four", text)
        press(LEFT, "option")
        press("X")
        text, xml = saved(document)
        check("Option+Left moves by words", text == "one two three Xfour", text)
        press(LEFT, "command")
        press("A")
        text, xml = saved(document)
        check("Cmd+Left goes to the start of the line", text == "Aone two three Xfour", text)
        press("z", "command")
        text, xml = saved(document)
        check("Cmd+Z undoes", text == "one two three Xfour", text)
        press(RIGHT, "command")
        press(BACKSPACE, "option")
        text, xml = saved(document)
        check("Option+Backspace deletes a word", text.strip() == "one two three", text)
        press(TWO, "option")
        text, xml = saved(document)
        check("Option types characters", len(text.strip()) == len("one two three") + 2, text)
        press("z", "command")
        press(TWO, "command")
        text, xml = saved(document)
        check("Cmd+2 sets the line spacing", 'w:line="480"' in xml, xml)
        press("m", "control")
        text, xml = saved(document)
        check("Control+M indents", "<w:ind " in xml, xml)
        press(ONE, "command", "option")
        text, xml = saved(document)
        check("Cmd+Option+1 makes a heading", "Heading1" in xml, xml)
        press("a", "command")
        press("i", "command")
        text, xml = saved(document)
        check("Cmd+A and Cmd+I make it italic", "<w:i/>" in xml, xml)
        press("c", "command")
        press(DOWN, "command")
        press("v", "command")
        text, xml = saved(document)
        check("Cmd+C and Cmd+V copy", text.count("one") == 2, text)
        press("h", "command", "shift")
        time.sleep(1)
        picture("replace")
        press(ESCAPE)
        press("?", "command")
        time.sleep(2)
        picture("shortcuts")
        press(ESCAPE)
        press("q", "command")
        time.sleep(4)
        check("Cmd+Q quits", app.poll() is not None, app.poll())
    finally:
        if app.poll() is None:
            picture("end")
            app.kill()


if __name__ == "__main__":
    main()
    if failed:
        sys.exit(1)
    print("MACOS_KEYS_OK")
