#!/usr/bin/env python3
"""Manual audit: long editing sessions made up at random. How to use it: docs/LONG_SESSIONS.md.

    long_sessions.py run DIR OUT [--every N] [--rounds N] [--edits N] [--kind docx|odt]
    long_sessions.py report OUT
    long_sessions.py kill DIR OUT [--every N]    stop Leaf's code while it edits, and recover
"""
import argparse, collections, json, os, random, resource, shutil, subprocess, sys, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
WORKER = ROOT / "target/release/examples/long_sessions"


def run(args):
    args.out.mkdir(parents=True, exist_ok=True)
    picture = next(ROOT.glob("docs/issue-evidence/152/*.png"))
    files = [f for f in sorted(args.dir.iterdir()) if f.suffix in (".docx", ".doc", ".odt")]
    files = files[args.first :: args.every]
    limit = lambda: resource.setrlimit(resource.RLIMIT_AS, (4 << 30, 4 << 30))

    def one(path):
        start = time.time()
        command = [args.worker, path, args.out, args.seed, args.rounds, args.edits, args.kind, picture]
        try:
            p = subprocess.run([str(a) for a in command], capture_output=True, timeout=args.timeout, preexec_fn=limit)
            errors = p.stderr.decode("utf8", "replace")
            try:
                result = json.loads(p.stdout.decode("utf8", "replace").strip().split("\n")[-1])
            except ValueError:
                result = {"f": path.name, "found": [{"what": "crash", "code": p.returncode, "log": errors[-900:]}]}
        except subprocess.TimeoutExpired as e:
            log = (e.stderr or b"").decode("utf8", "replace")
            result = {"f": path.name, "found": [{"what": "timeout", "log": log[-400:]}]}
        return result | {"s": round(time.time() - start, 1)}

    start = time.time()
    with ThreadPoolExecutor(os.cpu_count()) as pool, (args.out / "sessions.jsonl").open("w") as w:
        for result in pool.map(one, files):
            w.write(json.dumps(result) + "\n")
            w.flush()
    print(f"{len(files)} sessions in {time.time() - start:.0f} s")
    report(args)


def kill(args):
    picture = next(ROOT.glob("docs/issue-evidence/152/*.png"))
    files = [f for f in sorted(args.dir.iterdir()) if f.suffix in (".docx", ".doc", ".odt")]
    files = files[args.first :: args.every]

    def one(path):
        folder = args.out / path.stem
        shutil.rmtree(folder, ignore_errors=True)
        (folder / "recovery").mkdir(parents=True)
        # Copies are made every ten seconds.
        seconds = random.Random(f"{args.seed}{path.name}").uniform(11, 24)
        command = [args.worker, "until-killed", path, folder, args.seed, picture]
        with (folder / "log").open("w") as log:
            p = subprocess.Popen([str(a) for a in command], stdout=log, stderr=subprocess.DEVNULL)
            time.sleep(seconds)
            p.kill()
            p.wait()
        lines = (folder / "log").read_text().split("\n")[:-1]
        states = [line.split(" ", 2) for line in lines if line[:1].isdigit()]
        try:
            after = subprocess.run([str(args.worker), "after-kill", str(folder)], capture_output=True, text=True, timeout=60)
            left = json.loads(after.stdout.strip().split("\n")[-1])["Ok"]
        except (subprocess.TimeoutExpired, ValueError, KeyError, IndexError) as e:
            return path.name, "not recovered: " + repr(e)[:200], 0
        errors = [line for line in lines if line.startswith(("error", "Err"))]
        if errors or left["warning"]:
            return path.name, f"told: {(errors or [left['warning']])[0]}", 0
        if left["saved"]:
            return path.name, f"the saved copy does not open: {left['saved']}", 0
        if len(left["copies"]) != 1:
            return path.name, f"{len(left['copies'])} copies after {len(states)} edits", 0
        found = [int(state[0]) for state in states if state[1] == left["copies"][0]]
        if not found:
            return path.name, "the copy is not any state of the document", 0
        shutil.rmtree(folder)
        return path.name, "recovered", int(states[-1][0]) - found[-1]

    with ThreadPoolExecutor(os.cpu_count() * 3) as pool:
        results = list(pool.map(one, files))
    kinds = collections.defaultdict(list)
    for name, kind, _ in results:
        kinds[kind].append(name)
    for kind, names in sorted(kinds.items(), key=lambda k: -len(k[1])):
        print(f"{len(names):4}  {kind}  ({', '.join(names[:4])})")
    lost = sorted(ms for _, kind, ms in results if kind == "recovered") or [0]
    print(f"work lost: {lost[len(lost) // 2] / 1000} s in the middle, {lost[-1] / 1000} s at most")


def report(args):
    results = [json.loads(line) for line in (args.out / "sessions.jsonl").open()]
    kinds, done = collections.defaultdict(list), collections.Counter()
    failed = collections.Counter()
    for r in results:
        for act, (ok, no) in r.get("done", {}).items():
            done[act] += ok
            failed[act] += no
        if "stopped" in r:
            kinds["stopped: " + r["stopped"][:100]].append(r["f"])
        for found in r["found"]:
            detail = ""
            if found["what"] == "saving changed":
                detail = ", ".join(sorted(found["changes"]))[:140]
            elif found["what"] in ("crash", "timeout"):
                lines = [l for l in found["log"].split("\n") if "panicked" in l] or found["log"].strip().split("\n")[-1:]
                detail = lines[0][-140:]
            elif "where" in found:
                detail = f"{found.get('at')} {[w[0] for w in found['where']][:4]}"[:160]
            elif "error" in found:
                detail = found["error"][:120]
            kinds[f"{found['what']}: {detail}"].append(r["f"])
    print(f"{len(results)} documents, {sum(done.values())} edits done, {sum(failed.values())} refused")
    for kind, files in sorted(kinds.items(), key=lambda k: (k[0].split(":")[0], -len(k[1]))):
        print(f"{len(files):4}  {kind}  ({', '.join(files[:4])})")
    print("refused:", {a: f"{failed[a]}/{failed[a] + done[a]}" for a in done if failed[a] * 2 > done[a]})


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(required=True)
    r = sub.add_parser("run")
    r.add_argument("dir", type=Path)
    r.add_argument("out", type=Path)
    r.add_argument("--every", type=int, default=25, help="use one document of every N")
    r.add_argument("--first", type=int, default=0)
    r.add_argument("--rounds", type=int, default=5)
    r.add_argument("--edits", type=int, default=20)
    r.add_argument("--seed", type=int, default=1)
    r.add_argument("--kind", default="docx")
    r.add_argument("--timeout", type=int, default=60)
    r.add_argument("--worker", type=Path, default=WORKER)
    r.set_defaults(run=run)
    q = sub.add_parser("report")
    q.add_argument("out", type=Path)
    q.set_defaults(run=report)
    k = sub.add_parser("kill")
    k.add_argument("dir", type=Path)
    k.add_argument("out", type=Path)
    k.add_argument("--every", type=int, default=50)
    k.add_argument("--first", type=int, default=0)
    k.add_argument("--seed", type=int, default=1)
    k.add_argument("--worker", type=Path, default=WORKER)
    k.set_defaults(run=kill)
    args = p.parse_args()
    args.run(args)


if __name__ == "__main__":
    sys.exit(main())
