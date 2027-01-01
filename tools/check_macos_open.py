#!/usr/bin/env python3
"""Open documents in Leaf on a Mac as Finder does, with Leaf closed and already running.

Usage: check_macos_open.py LEAF.APP
"""
import json
import os
import re
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

import check_macos_keys as keys

LSREGISTER = (
    "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework"
    "/Support/lsregister"
)
ID = "io.github.frandavid100.leaf"
APP = Path(sys.argv[1]).resolve()
APPS_FOR = """ObjC.import("AppKit");
const all = $.NSWorkspace.sharedWorkspace;
const url = $.NSURL.fileURLWithPath(%s);
const main = all.URLForApplicationToOpenURL(url);
JSON.stringify([main.isNil() ? "" : main.path.js,
    all.URLsForApplicationsToOpenURL(url).js.map(app => app.path.js)]);"""


def offered(document):
    """Finder's Open With has Leaf, and Leaf isn't the default application."""
    code = APPS_FOR % json.dumps(str(document))
    result = subprocess.run(
        ["osascript", "-l", "JavaScript", "-e", code], capture_output=True, text=True, timeout=60
    )
    print(document.suffix, result.stdout.strip(), result.stderr.strip(), flush=True)
    default, apps = json.loads(result.stdout or '["", []]')
    others = [app for app in apps if Path(app).name != "Leaf.app"]
    if len(others) == len(apps):
        keys.failed.append(f"Open With for {document.suffix}")
    if others and Path(default).name == "Leaf.app":
        keys.failed.append(f"default application for {document.suffix}")


def spanish_menu():
    """The system menu speaks the language of Leaf on a Mac that has no Homebrew."""
    prefix = subprocess.check_output(["brew", "--prefix", "gtk4"], text=True).strip()
    catalogs = Path(prefix).resolve() / "share/locale"
    hidden = catalogs.with_name("locale-hidden")
    catalogs.rename(hidden)
    try:
        spanish = ["--env=LANG=es_ES.UTF-8", "--env=LC_ALL=es_ES.UTF-8", "--env=LANGUAGE=es"]
        subprocess.run(["open", "--env=GSK_RENDERER=cairo", *spanish, "-a", str(APP)], check=True)
        time.sleep(20)
        names = keys.script(
            keys.MENU + "get name of every menu item of menu 1 of menu bar item 2 of menu bar 1"
        )
        print("MENU", names, flush=True)
        keys.picture("spanish")
        if "Acerca de" not in names or "Quit" in names:
            keys.failed.append(f"menu in Spanish: {names}")
    finally:
        hidden.rename(catalogs)
        subprocess.run(["pkill", "-x", "leaf-bin"], check=False)
        time.sleep(2)


def own_language():
    """Leaf alone in Spanish, as System Settings can choose, with Spain as the region."""
    settings = {"AppleLanguages": ["-array", "es"], "AppleLocale": ["en_US@rg=eszzzz"]}
    for name, value in settings.items():
        subprocess.run(["defaults", "write", ID, name, *value], check=True)
    try:
        # `open` hands its variables down, and GitHub's Macs say American English. Finder has none.
        finder = {
            name: value
            for name, value in os.environ.items()
            if name not in ("LANG", "LANGUAGE") and not name.startswith("LC_")
        }
        subprocess.run(
            ["open", "--env=GSK_RENDERER=cairo", "-a", str(APP)], check=True, env=finder
        )
        time.sleep(20)
        names = keys.script(
            keys.MENU + "get name of every menu item of menu 1 of menu bar item 2 of menu bar 1"
        )
        good("its own language in the menu", "Acerca de" in names and "Quit" not in names, names)
        keys.press("n", "command")
        time.sleep(4)
        keys.write("hola")
        keys.press("s", "command")
        time.sleep(6)
        keys.picture("own-language")
        name = f"leaf{time.time_ns()}"
        keys.press("a", "command")
        keys.write(name)
        keys.press(keys.RETURN)
        time.sleep(6)
        keys.picture("own-language-saved")
        places = [Path.home(), Path.home() / "Documents", Path.home() / "Desktop"]
        files = [file for place in places for file in place.glob(f"{name}*")]
        good("a new document is saved", files, files)
        if files:
            with zipfile.ZipFile(files[0]) as package:
                styles = package.read("word/styles.xml").decode()
                document = package.read("word/document.xml").decode()
            language = re.findall(r"<w:lang [^>]*>", styles)
            paper = re.findall(r"<w:pgSz [^>]*>", document)
            good("its own language in documents", 'w:val="es-ES"' in "".join(language), language)
            good("the paper of the region", 'w:w="1190' in "".join(paper), paper)
            files[0].unlink()
    finally:
        subprocess.run(["pkill", "-x", "leaf-bin"], check=False)
        for name in settings:
            subprocess.run(["defaults", "delete", ID, name], check=False)
        time.sleep(2)


def good(name, passed, seen):
    print("ok   " if passed else "WRONG", name, seen, flush=True)
    if not passed:
        keys.failed.append(name)


def running():
    found = subprocess.run(["pgrep", "-x", "leaf-bin"], capture_output=True, text=True)
    return found.stdout.split()


def quit_from_behind(document):
    """The question about changes takes the keys, with another window and another application
    in front."""
    keys.write(" five")
    keys.press("n", "command", "shift")
    time.sleep(5)
    keys.script('tell application "Finder" to activate')
    time.sleep(2)
    keys.picture("quit-before")
    keys.script("ignoring application responses", f'tell application "{APP}" to quit', "end ignoring")
    time.sleep(8)
    keys.picture("quit-behind")
    keys.press(keys.RETURN)
    for _ in range(15):
        if running():
            time.sleep(1)
    with zipfile.ZipFile(document) as package:
        xml = package.read("word/document.xml").decode()
    text = "".join(re.findall(r"<w:t(?: [^>]*)?>([^<]*)</w:t>", xml))
    good("the question takes the keys", text.endswith("four five") and not running(), text)


def main():
    folder = Path(tempfile.mkdtemp()).resolve()
    subprocess.run([LSREGISTER, "-f", str(APP)], check=True)
    time.sleep(5)
    for extension in ("docx", "doc", "odt", "rtf", "txt", "md", "html"):
        document = folder / f"offered.{extension}"
        document.write_text("text")
        offered(document)
    spanish_menu()
    own_language()
    try:
        for name, wait in (("closed", 30), ("running", 10)):
            document = folder / f"{name} ñ.docx"
            with zipfile.ZipFile(document, "w") as package:
                for part, text in keys.PARTS.items():
                    package.writestr(part, text)
            subprocess.run(
                ["open", "--env", "GSK_RENDERER=cairo", "-a", str(APP), str(document)], check=True
            )
            time.sleep(wait)
            keys.picture(f"finder-{name}")
            keys.press(keys.DOWN, "command")
            keys.write(" four")
            keys.check(
                f"a document opens with Leaf {name}",
                document,
                lambda text, _: text == "one two three four",
            )
        if len(running()) != 1:
            keys.failed.append(f"one Leaf for both documents: {running()}")
        quit_from_behind(document)
    finally:
        keys.press("q", "command")
        time.sleep(3)
        subprocess.run(["pkill", "-x", "leaf-bin"], check=False)


if __name__ == "__main__":
    main()
    if keys.failed:
        sys.exit(f"WRONG {keys.failed}")
    print("MACOS_OPEN_OK")
