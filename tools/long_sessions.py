#!/usr/bin/env python3
"""Manual audit: long editing sessions made up at random. How to use it: docs/LONG_SESSIONS.md.

    long_sessions.py run DIR OUT [--every N] [--rounds N] [--edits N] [--kind docx|odt]
    long_sessions.py report OUT
"""
import argparse, collections, json, os, resource, subprocess, sys, time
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
    args = p.parse_args()
    args.run(args)


if __name__ == "__main__":
    sys.exit(main())
