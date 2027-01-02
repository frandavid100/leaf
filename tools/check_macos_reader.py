#!/usr/bin/env python3
"""Ask macOS, as VoiceOver does, for the controls of Leaf's window and the text of its page.

Usage: check_macos_reader.py LEAF (the program inside Leaf.app)

It uses the system's own accessibility functions: System Events finds the window's groups
but says that they have nothing inside.
"""
import os
import pathlib
import subprocess
import sys
import tempfile
import time

WANTED = ["Main Menu", "Bold", "Undo", "Document Content"]
TEXT = "The reader hears this line."
# The roles and names of everything in the windows of a process, without its menus.
LIST = """
import ApplicationServices
func value(_ element: AXUIElement, _ name: String) -> CFTypeRef? {
    var found: CFTypeRef?
    AXUIElementCopyAttributeValue(element, name as CFString, &found)
    return found
}
func read(_ element: AXUIElement, _ depth: Int) {
    let role = value(element, "AXRole") as? String ?? ""
    if role == "AXMenuBar" || depth > 60 { return }
    if let name = value(element, "AXTitle") as? String, !name.isEmpty {
        print("\\(role)\\t\\(name)")
    }
    // A page has no value: VoiceOver asks for its characters, by range.
    if let count = value(element, "AXNumberOfCharacters") as? Int, count > 0 {
        var range = CFRange(location: 0, length: count)
        var found: CFTypeRef?
        let error = AXUIElementCopyParameterizedAttributeValue(
            element, "AXStringForRange" as CFString, AXValueCreate(.cfRange, &range)!, &found)
        let text = found as? String ?? "error \\(error.rawValue)"
        print("text\\t\\(text.replacingOccurrences(of: "\\n", with: " / "))")
    }
    for child in value(element, "AXChildren") as? [AXUIElement] ?? [] { read(child, depth + 1) }
}
if !AXIsProcessTrusted() { print("macOS doesn't let this program read other windows") }
read(AXUIElementCreateApplication(pid_t(CommandLine.arguments[1])!), 0)
"""


def main():
    folder = pathlib.Path(tempfile.mkdtemp())
    (folder / "list.swift").write_text(LIST, encoding="utf-8")
    subprocess.run(["swiftc", folder / "list.swift", "-o", folder / "list"], check=True)
    document = folder / "reader.txt"
    document.write_text(f"{TEXT}\n\nAnd this one.\n", encoding="utf-8")
    env = {**os.environ, "GSK_RENDERER": "cairo", "LANGUAGE": "en"}
    app = subprocess.Popen([sys.argv[1], str(document)], env=env)
    try:
        missing = WANTED
        names = []
        for _ in range(8):
            time.sleep(10)
            if app.poll() is not None:
                sys.exit(f"Leaf closed: {app.returncode}")
            # Leaf starts telling its controls when it is asked the first time.
            seen = subprocess.run(
                [folder / "list", str(app.pid)], capture_output=True, text=True, timeout=120
            )
            lines = seen.stdout.splitlines()
            names = [line.split("\t", 1)[-1] for line in lines]
            missing = [name for name in WANTED if name not in names]
            if not any(line.startswith("text\t") and TEXT in line for line in lines):
                missing.append("the text of the page")
            if not missing:
                break
        print(f"Controls: {len(names)}")
        print("\n".join(f"  {name}" for name in names[:60]))
        if missing:
            sys.exit(f"A screen reader doesn't find: {', '.join(missing)}")
        print("MACOS_READER_OK")
    finally:
        app.kill()


if __name__ == "__main__":
    main()
