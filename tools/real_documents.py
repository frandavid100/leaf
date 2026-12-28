#!/usr/bin/env python3
"""Manual audit with public Word documents. How to use it: docs/REAL_DOCUMENTS.md.

    real_documents.py fetch DIR            download the 5,000 DOCX and 5,000 DOC (2.1 GB)
    real_documents.py run DIR/docx OUT     open, lay out, edit, save and reopen each one
    real_documents.py report OUT [--against OLDER_OUT]
"""
import argparse, collections, json, multiprocessing, os, re, resource, subprocess, sys, time
import urllib.request, zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from xml.parsers import expat

SOURCE = "https://s3.eu-north-1.amazonaws.com/napierone.com/NapierOne/Data/{0}/{0}-total.zip"
WORKER = Path(__file__).resolve().parent.parent / "target/release/examples/real_documents"
EMPTY = {"body": {}, "parts": {}}
PREFIXES = {
    "http://schemas.openxmlformats.org/wordprocessingml/2006/main": "w",
    "http://schemas.microsoft.com/office/word/2010/wordml": "w14",
    "http://schemas.openxmlformats.org/drawingml/2006/main": "a",
    "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing": "wp",
    "http://schemas.openxmlformats.org/drawingml/2006/picture": "pic",
    "http://schemas.openxmlformats.org/drawingml/2006/chart": "c",
    "http://schemas.openxmlformats.org/drawingml/2006/diagram": "dgm",
    "http://schemas.openxmlformats.org/officeDocument/2006/math": "m",
    "http://schemas.microsoft.com/office/word/2010/wordprocessingShape": "wps",
    "http://schemas.microsoft.com/office/word/2010/wordprocessingGroup": "wpg",
    "http://schemas.microsoft.com/office/word/2010/wordprocessingCanvas": "wpc",
    "urn:schemas-microsoft-com:vml": "v",
    "urn:schemas-microsoft-com:office:office": "o",
}
# The features the report counts, by a value in the census of a document.
FEATURES = {
    "tables": "w:tbl", "floating objects": "wp:anchor", "text boxes": "w:txbxContent",
    "content controls": "w:sdt", "checkbox controls": "w14:checkbox", "date controls": "w:date",
    "list controls": "w:dropDownList", "form text fields": "w:textInput", "form checkboxes": "w:checkBox",
    "enforced protection": "enforced", "floating tables": "w:tblpPr", "footnotes": "w:footnoteReference",
    "endnotes": "w:endnoteReference", "index": "toc", "several indexes": "tocs", "embedded objects": "o:OLEObject",
    "grouped drawings": "wpg:wgp", "drawing canvas": "wpc:wpc", "columns": "columns",
    "unequal columns": "unequal", "insertions": "w:ins", "deletions": "w:del", "charts": "c:chart",
    "SmartArt": "dgm:relIds", "comments": "w:commentReference", "equations": "m:oMath",
    "page borders": "w:pgBorders", "WordArt": "v:textpath", "macros": "macros",
}


def fetch(args):
    for kind in ("DOCX", "DOC"):
        folder = args.dir / kind.lower()
        folder.mkdir(parents=True, exist_ok=True)
        archive = args.dir / f"{kind}-total.zip"
        if not archive.exists():
            part = archive.with_suffix(".part")
            urllib.request.urlretrieve(SOURCE.format(kind), part)
            part.rename(archive)
        with zipfile.ZipFile(archive) as z:
            for info in z.infolist():
                name = Path(info.filename).name
                if name.lower().endswith("." + kind.lower()) and not (folder / name).exists():
                    (folder / name).write_bytes(z.read(info))
        print(kind, len(list(folder.iterdir())))


def census(path):
    """Element counts of a DOCX, without the older copy Word keeps in mc:Fallback."""
    counts = collections.Counter()
    out = {"pages": 0, "breaks": 0, "counts": counts}
    with zipfile.ZipFile(path) as z:
        names = z.namelist()
        fields = []

        def parse(name, prefix=""):
            state = {"skip": 0, "field": False}

            def start(tag, attrs):
                uri, _, local = tag.rpartition(" ")
                if state["skip"] or local == "Fallback":
                    state["skip"] += 1
                    return
                counts[f"{prefix}{PREFIXES.get(uri, '?')}:{local}"] += 1
                state["field"] = local == "instrText"
                if state["field"]:
                    fields.append("")
                get = lambda key: next((v for k, v in attrs.items() if k.rpartition(" ")[2] == key), "")
                if local == "cols":
                    counts["unequal"] += get("equalWidth") in ("0", "false")
                    counts["columns"] += get("num") not in ("", "0", "1")
                elif local == "fldSimple":
                    fields.append(get("instr"))
                elif local == "documentProtection" and get("enforcement") in ("1", "true", "on"):
                    counts["enforced"] += 1

            def end(_tag):
                state["field"] = False
                state["skip"] -= state["skip"] > 0

            def data(text):
                if state["field"]:
                    fields[-1] += text

            parser = expat.ParserCreate(namespace_separator=" ")
            parser.buffer_text = True
            parser.StartElementHandler, parser.EndElementHandler = start, end
            parser.CharacterDataHandler = data
            parser.Parse(z.read(name), True)

        for name in names:
            part = re.fullmatch(r"word/(document|header|footer|footnotes|endnotes|styles|numbering|settings)\d*\.xml", name)
            if part:
                aside = part[1] in ("styles", "numbering", "settings")
                parse(name, f"{part[1]}/" if aside else "")
        tocs = sum(bool(re.match(r"\s*TOC\b", f)) for f in fields)
        counts["toc"], counts["tocs"] = tocs, int(tocs > 1)
        counts["macros"] = int(any("vbaProject" in n for n in names))
        out["breaks"] = counts["w:lastRenderedPageBreak"]
        if "docProps/app.xml" in names:
            pages = re.search(rb"<Pages>(\d+)<", z.read("docProps/app.xml"))
            out["pages"] = int(pages[1]) if pages else 0
    return out


def census_pair(paths):
    result = []
    for path in paths:
        try:
            result.append(census(path))
        except Exception as e:  # untrusted files: whatever is wrong with one is noted, not fatal
            result.append({"bad": repr(e)[:120]} if os.path.exists(path) else None)
    return Path(paths[0]).name, result


def run(args):
    saved = args.out / "saved"
    saved.mkdir(parents=True, exist_ok=True)
    log = args.out / "results.jsonl"
    done = {json.loads(line)["f"] for line in log.open()} if log.exists() else set()
    files = [f for f in sorted(args.dir.iterdir()) if f.suffix in (".docx", ".doc", ".odt") and f.name not in done]
    files = files[:: args.step]
    limit = lambda: resource.setrlimit(resource.RLIMIT_AS, (6 << 30, 6 << 30))

    def one(path):
        start = time.time()
        command = [str(args.worker.resolve()), str(path.resolve()), str(saved.resolve()), *args.extras]
        try:
            p = subprocess.run(command, capture_output=True, timeout=args.timeout, preexec_fn=limit, cwd=saved)
            try:
                result = json.loads(p.stdout.decode("utf8", "replace").strip().split("\n")[-1])
            except ValueError:
                result = {"f": path.name, "crash": [p.returncode, p.stderr.decode("utf8", "replace")[-500:]]}
        except subprocess.TimeoutExpired:
            result = {"f": path.name, "timeout": args.timeout}
        return result | {"s": round(time.time() - start, 2)}

    start = time.time()
    with ThreadPoolExecutor(os.cpu_count()) as pool, log.open("a") as w:
        for result in pool.map(one, files):
            w.write(json.dumps(result) + "\n")
    print(f"{len(files)} documents in {time.time() - start:.0f} s")
    pairs = [(str(f), str(saved / f"{f.stem}.docx")) for f in files if f.suffix == ".docx"]
    with multiprocessing.Pool() as pool, (args.out / "census.jsonl").open("a") as w:
        for name, (before, after) in pool.imap_unordered(census_pair, pairs, 16):
            w.write(json.dumps({"f": name, "before": before, "after": after}) + "\n")


def load(out):
    results = {r["f"]: r for r in map(json.loads, (out / "results.jsonl").open())}
    path = out / "census.jsonl"
    return results, {r["f"]: r for r in map(json.loads, path.open())} if path.exists() else {}


def differences(change):
    for where in ("body", "parts"):
        part = change[where]
        if "text" in part:
            yield f"{where} text"
        before, after = part.get("objects", [{}, {}])
        for key in set(before) | set(after):
            if before.get(key, 0) != after.get(key, 0):
                yield f"{where} {key} {'lost' if before.get(key, 0) > after.get(key, 0) else 'added'}"
        yield from (f"{where} {key}" for key in part.get("format", {}))


def measure(out):
    """Every figure of the report: name -> the documents it counts."""
    results, counted = load(out)
    m = collections.defaultdict(set)
    for f, r in results.items():
        m["documents"].add(f)
        for key in ("crash", "timeout", "open_error", "edit_error", "docx_reopen_error", "odt_reopen_error", "undo_changes"):
            if key in r:
                m[f"problem: {key}"].add(f)
        for kind in ("docx", "odt"):
            if f"{kind}_error" in r:
                m[f"{kind} not saved"].add(f)
                m[f"{kind} not saved: {r[f'{kind}_error'][:140]}"].add(f)
        for kind in ("refresh", "docx", "odt"):
            change = r.get(f"{kind}_changes", EMPTY)
            if change != EMPTY and not (kind == "odt" and "odt_error" in r):
                m[f"{kind} changes"].add(f)
                for name in differences(change):
                    m[f"{kind} changes: {name}"].add(f)
    for f, c in counted.items():
        before, after, r = c["before"], c["after"], results.get(f, {})
        if not before or "bad" in before:
            m["census: unreadable"].add(f)
            continue
        for name, key in FEATURES.items():
            if before["counts"].get(key) or before["counts"].get(f"settings/{key}"):
                m[f"has: {name}"].add(f)
        # Word leaves the breaks it drew: only then is its page count known to be up to date. A
        # count of one without breaks is usually a document saved before Word counted its pages.
        if before["breaks"] and before["pages"] == before["breaks"] + 1 and "pages" in r:
            m["pages: Word's count known"].add(f)
            if r["pages"] == before["pages"]:
                m["pages: same as Word"].add(f)
        if after and "bad" not in after:
            for key, n in before["counts"].items():
                if n and not after["counts"].get(key) and not key.startswith("settings/"):
                    m[f"xml gone: {key}"].add(f)
    return m


def report(args):
    now = measure(args.out)
    old = measure(args.against) if args.against else {}
    total = len(now["documents"])
    group = None
    for name in sorted(set(now) | set(old), key=lambda n: (re.split(r"[: ]", n)[0], -len(now.get(n, ())), n)):
        files, before = now.get(name, set()), old.get(name, set())
        if len(files) < args.least and len(before) < args.least:
            continue
        if group != (group := re.split(r"[: ]", name)[0]):
            print(f"\n## {group}")
        was = f" (was {len(before)})" if old else ""
        worse = sorted(files - before) if old else sorted(files)
        print(f"{len(files):6} {100 * len(files) / total:5.1f}%{was}  {name}  {' '.join(f[:4] for f in worse[:5])}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(required=True)
    p = commands.add_parser("fetch")
    p.add_argument("dir", type=Path)
    p.set_defaults(call=fetch)
    p = commands.add_parser("run")
    p.add_argument("dir", type=Path)
    p.add_argument("out", type=Path)
    p.add_argument("extras", nargs="*", choices=["png", "pdf", []], default=[], help="also draw the first pages or export")
    p.add_argument("--step", type=int, default=1, help="take one document of every STEP")
    p.add_argument("--timeout", type=int, default=60)
    p.add_argument("--worker", type=Path, default=WORKER)
    p.set_defaults(call=run)
    p = commands.add_parser("report")
    p.add_argument("out", type=Path)
    p.add_argument("--against", type=Path, help="the results of an earlier run, to compare")
    p.add_argument("--least", type=int, default=1, help="leave out what fewer documents show")
    p.set_defaults(call=report)
    args = parser.parse_args()
    args.call(args)


if __name__ == "__main__":
    sys.exit(main())
