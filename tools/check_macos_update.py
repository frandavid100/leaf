#!/usr/bin/env python3
"""Update an older copy of Leaf on a Mac, from a list of versions in this computer.

Usage: check_macos_update.py LEAF.APP

The copies trust a key made for the test: the real one never reaches this machine. Everything
else is what people have, except the number of the older copy and the address of the list.
"""
import functools
import http.server
import plistlib
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
from pathlib import Path

import check_macos_keys as keys
import macos_updates as updates
from test_macos_updates import new_key

APP = Path(sys.argv[1]).resolve()
DOMAIN = "io.github.frandavid100.leaf"
OLD = "100.1.1"
RETURN = 36


def run(*command):
    subprocess.run([str(part) for part in command], check=True)


def info(app):
    return plistlib.loads((app / "Contents/Info.plist").read_bytes())


def copy(target, feed, public, **changes):
    run("ditto", APP, target)
    values = info(target) | {
        "SUFeedURL": feed,
        "SUPublicEDKey": public,
        "NSAppTransportSecurity": {"NSAllowsLocalNetworking": True},
    } | changes
    (target / "Contents/Info.plist").write_bytes(plistlib.dumps(values))
    run("codesign", "--force", "--sign", "-", target)
    run("codesign", "--verify", "--deep", "--strict", target)


def running():
    found = subprocess.run(["pgrep", "-x", "leaf-bin"], capture_output=True, text=True)
    return found.stdout.split()


def wait(name, good, seconds=90):
    for _ in range(seconds // 3):
        if good():
            print("ok   ", name, flush=True)
            return True
        time.sleep(3)
    print("WRONG", name, flush=True)
    keys.failed.append(name)
    return False


def buttons():
    return keys.script(keys.MENU + "get name of every button of every window")


def click(name):
    """A button of Sparkle's windows, when it appears."""
    if wait(f"the button «{name}»", lambda: name in buttons()):
        time.sleep(2)
        keys.picture(name.replace(" ", "-"))
        keys.script(
            keys.MENU + f'click (first button of (first window whose name of every button contains "{name}") '
            f'whose name is "{name}")'
        )
        time.sleep(3)
    else:
        keys.picture("no-button")
        print("BUTTONS", buttons(), flush=True)


def main():
    folder = Path(tempfile.mkdtemp()).resolve()
    served = folder / "served"
    served.mkdir()
    handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=served)
    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    address = f"http://127.0.0.1:{server.server_port}"
    feed = f"{address}/appcast.xml"

    secret, public = new_key()
    version = (APP.parent / "VERSION").read_text().strip()
    newest = updates.build_number(version)
    if info(APP)["CFBundleVersion"] != newest:
        sys.exit(f"the package has the number {info(APP)['CFBundleVersion']}, not {newest}")
    new, old = folder / "new/Leaf.app", folder / "installed/Leaf.app"
    copy(new, feed, public)
    copy(old, feed, public, CFBundleVersion=OLD, CFBundleShortVersionString="0.1.0-alpha.1")
    package = served / "leaf.zip"
    run("ditto", "-c", "-k", "--sequesterRsrc", "--keepParent", new, package)
    good = updates.sign(package, secret, public)
    bad = updates.sign(old / "Contents/Info.plist", secret, public)

    def offer(signature):
        text = updates.appcast(version, f"{address}/leaf.zip", package.stat().st_size, signature)
        (served / "appcast.xml").write_text(text, encoding="utf-8")

    def installed():
        try:
            return info(old)["CFBundleVersion"]
        except OSError:
            return "being replaced"

    document = folder / "update.docx"
    with zipfile.ZipFile(document, "w") as file:
        for name, text in keys.PARTS.items():
            file.writestr(name, text)
    subprocess.run(["defaults", "delete", DOMAIN], check=False, capture_output=True)
    run("defaults", "write", DOMAIN, "AppleLanguages", "-array", "es")
    spanish = ["--env=LANG=es_ES.UTF-8", "--env=LC_ALL=es_ES.UTF-8", "--env=LANGUAGE=es"]
    # Also for the copy that Sparkle opens: with OpenGL these Macs take long to draw.
    run("launchctl", "setenv", "GSK_RENDERER", "cairo")
    try:
        # It looks for new versions by itself, and refuses one with a wrong signature.
        offer(bad)
        run("open", "--stderr", folder / "messages", *spanish, "-a", old, document)
        time.sleep(30)
        click("Instalar actualización")
        time.sleep(15)
        keys.picture("wrong-signature")
        print("BUTTONS", buttons(), flush=True)
        if installed() != OLD or len(running()) != 1:
            keys.failed.append("a wrong signature was accepted")
        keys.press(RETURN)
        time.sleep(3)

        # From the menu, with changes that aren't saved.
        offer(good)
        # Nobody clicks: the keyboard has to be back in the document.
        keys.press(keys.DOWN, "command")
        keys.write(" four")
        keys.picture("typed")
        before = running()
        entry = "menu item 2 of menu 1 of menu bar item 2 of menu bar 1"
        name = keys.script(keys.MENU + f"get name of {entry}")
        print("ENTRY", name, flush=True)
        if name != "Buscar actualizaciones…":
            keys.failed.append(f"entry of the menu: {name}")
        keys.script(keys.MENU + "click menu bar item 2 of menu bar 1")
        time.sleep(2)
        keys.picture("menu")
        keys.press(keys.ESCAPE)
        keys.script(keys.MENU + f"click {entry}")
        click("Instalar actualización")
        click("Instalar y volver a abrir")
        time.sleep(10)
        keys.picture("unsaved")
        if running() != before or installed() != OLD:
            keys.failed.append("the update didn't wait for the unsaved changes")
        keys.press(keys.ESCAPE)
        time.sleep(2)
        keys.check("the document can be saved", document, lambda text, _: text.endswith(" four"))
        keys.press("q", "command")
        wait("the new version is in its place", lambda: installed() == newest)
        wait("it opens by itself", lambda: running() and running() != before)
        run("codesign", "--verify", "--deep", "--strict", old)
        time.sleep(15)
        keys.picture("updated")
    finally:
        run("launchctl", "unsetenv", "GSK_RENDERER")
        if (folder / "messages").exists():
            print("MESSAGES", (folder / "messages").read_text()[-4000:], flush=True)
        subprocess.run(["pkill", "-x", "leaf-bin"], check=False)
        subprocess.run(["pkill", "-f", "Sparkle.framework"], check=False)
        # What comes next doesn't look for versions, whose windows would take the keys.
        subprocess.run(["defaults", "delete", DOMAIN], check=False, capture_output=True)
        run("defaults", "write", DOMAIN, "SUEnableAutomaticChecks", "-bool", "false")
        server.shutdown()


if __name__ == "__main__":
    main()
    if keys.failed:
        sys.exit(f"WRONG {keys.failed}")
    print("MACOS_UPDATE_OK")
