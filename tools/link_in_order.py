#!/usr/bin/env python3
"""The linker of Leaf's published program: puts together the functions that run as it opens.

Leaf's program holds 52 MB of code and runs 3 of them to open, and 7 to write in a document. Linked
in the order the compiler gives, those are spread over all of it, and the system brings code from the
disk in blocks of 64 KB: up to 25 MB of it stayed in memory. `packaging/startup-functions.txt` names
them in the order they first run, and LLD places them so. Any other program is linked as always.

`tools/record-startup.sh` writes the list again. It only needs that when much of it is out of date:
a name that isn't there any more is passed over, and a build says how many it found.
"""
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

LIST = pathlib.Path(__file__).resolve().parent.parent / "packaging/startup-functions.txt"


def symbols(files: list[str], *options: str) -> list[tuple[str, int]]:
    """Every defined function of the objects as `nm` writes it with these options, and its address."""
    out = subprocess.run(
        ["nm", "--defined-only", "--no-sort", "--format=posix", *options, *files],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    return [
        (found[1], int(found[2], 16))
        for line in out.splitlines()
        if (found := re.match(r"(.*) [tTwW] ([0-9a-f]+)(?: [0-9a-f]*)?$", line))
    ]


def readable(files: list[str]) -> list[tuple[str, int]]:
    """The same functions by their names in the source, which don't change from one compiler to
    the next, less the number that the optimizer gives to some."""
    return [
        (re.sub(r"\s*\(?\.llvm\.\d+\)?", "", name), address)
        for name, address in symbols(files, "--demangle")
    ]


def order(arguments: list[str]) -> list[str]:
    """The symbols of the objects being linked that the list names, in its order."""
    objects = [a for a in arguments if a.endswith(".o") and os.path.isfile(a)]
    here: dict[str, list[str]] = {}
    for (symbol, _), (name, _) in zip(symbols(objects), readable(objects), strict=True):
        here.setdefault(name, []).append(symbol)
    wanted = LIST.read_text().splitlines()
    found = [symbol for name in wanted for symbol in here.get(name, [])]
    there = sum(name in here for name in wanted)
    print(f"startup functions: {there} of {len(wanted)} found", file=sys.stderr)
    if there < len(wanted) * 0.8:
        print("::warning::Record the startup functions again: tools/record-startup.sh", file=sys.stderr)
    return found


def record(what: str, program: str, runs: list[str]) -> None:
    """What `record-startup.sh` needs: the addresses of the functions of a program, or the names of
    those that its runs wrote."""
    functions = {address: name for name, address in reversed(readable([program]))}
    if what == "--addresses":
        sections = subprocess.run(["readelf", "-SW", program], capture_output=True, text=True, check=True)
        start, size = re.search(r" \.text +PROGBITS +(\w+) +\w+ +(\w+)", sections.stdout).groups()
        text = range(int(start, 16), int(start, 16) + int(size, 16))
        print("\n".join(f"{address:x}" for address in functions if address in text))
    else:
        ran = (int(line, 16) for run in runs for line in open(run))
        print("\n".join(dict.fromkeys(functions[address] for address in ran)))


def main() -> None:
    arguments = sys.argv[1:]
    if arguments[:1] in (["--addresses"], ["--names"]):
        return record(arguments[0], arguments[1], arguments[2:])
    lld = "-fuse-ld=lld" in arguments
    output = pathlib.Path(arguments[arguments.index("-o") + 1]) if "-o" in arguments else None
    ours = output and "release" in output.parts and output.name.partition("-")[0] == "wordcraft_gnome"
    if ours and (lld or shutil.which("ld.lld")):
        with tempfile.NamedTemporaryFile("w", suffix=".order") as file:
            file.write("\n".join(order(arguments)))
            file.flush()
            extra = [f"-Wl,--symbol-ordering-file={file.name}", "-Wl,--no-warn-symbol-ordering"]
            if not lld:  # Rust brings it for x86-64 only
                extra.append("-fuse-ld=lld")
            sys.exit(subprocess.run(["cc", *arguments, *extra]).returncode)
    os.execvp("cc", ["cc", *arguments])


if __name__ == "__main__":
    main()
