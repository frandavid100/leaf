#!/usr/bin/env python3
"""The list of versions that Leaf reads on a Mac, signed with the key of its updates.

Usage: macos_updates.py check-key              the private key is the one of PUBLIC_KEY
       macos_updates.py feed RELEASE OUTPUT    write the list for the files in RELEASE

The private key comes in SPARKLE_KEY. It is never written to a file or printed, and neither is
what it contains when it is wrong.
"""
import base64
import binascii
import datetime
import json
import os
import re
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
# Every installed Leaf keeps both for ever: with another key, or if the list moves, those copies
# can't be updated again. The list has its own branch because main waits for the Linux releases.
PUBLIC_KEY = "yPbq8Z/1lcfP+GQBulDl+UwSvy8qnQtYLPZCrmrwybg="
BRANCH = "mac-updates"
FEED = f"https://raw.githubusercontent.com/frandavid100/leaf/{BRANCH}/appcast.xml"
SYSTEM = "15.0"

SPARKLE = "http://www.andymatuschak.org/xml-namespaces/sparkle"
XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"
OPENSSL = os.environ.get("OPENSSL", "openssl")
# What goes before the 32 bytes of an Ed25519 key in PKCS#8 and in SubjectPublicKeyInfo.
PRIVATE, PUBLIC = (bytes.fromhex(head) for head in (
    "302e020100300506032b657004220420", "302a300506032b6570032100"))
STAGES = {"alpha": 1, "beta": 2, "rc": 3}


def build_number(version):
    """Numbers that grow with each Mac version, for CFBundleVersion: 0.1.0-beta.3-macos.1 is
    100.203.1, and 0.1.0-macos.1 is 100.900.1."""
    match = re.fullmatch(
        r"(\d+)\.(\d+)\.(\d+)(?:-(alpha|beta|rc)\.([1-9]\d?))?-macos\.([1-9]\d*)", version)
    if not match:
        raise ValueError(f"not a Mac version: {version}")
    major, minor, patch, stage, number, package = match.groups()
    if int(minor) > 99 or int(patch) > 99:
        raise ValueError(f"no room for {version}")
    release = int(major) * 10000 + int(minor) * 100 + int(patch)
    within = STAGES[stage] * 100 + int(number) if stage else 900
    return f"{release}.{within}.{package}"


def pem(kind, der):
    text = base64.b64encode(der).decode()
    return f"-----BEGIN {kind} KEY-----\n{text}\n-----END {kind} KEY-----\n"


def private_key(secret):
    """The 32 bytes that Sparkle's generate_keys exports."""
    try:
        seed = base64.b64decode("".join(secret.split()), validate=True)
    except binascii.Error:
        raise SystemExit("SPARKLE_KEY is not base64") from None
    if len(seed) != 32:
        raise SystemExit(f"SPARKLE_KEY has {len(seed)} bytes instead of 32")
    return pem("PRIVATE", PRIVATE + seed)


def sign(path, secret, public=PUBLIC_KEY):
    """The signature of a file, already verified with the public key."""
    done = subprocess.run(
        [OPENSSL, "pkeyutl", "-sign", "-rawin", "-inkey", "/dev/stdin", "-in", str(path)],
        input=private_key(secret).encode(), capture_output=True)
    if done.returncode:
        raise SystemExit("openssl could not sign with SPARKLE_KEY")
    with tempfile.TemporaryDirectory() as folder:
        signature, key = Path(folder) / "signature", Path(folder) / "public.pem"
        signature.write_bytes(done.stdout)
        key.write_text(pem("PUBLIC", PUBLIC + base64.b64decode(public)))
        good = subprocess.run(
            [OPENSSL, "pkeyutl", "-verify", "-rawin", "-pubin", "-inkey", str(key),
             "-in", str(path), "-sigfile", str(signature)], capture_output=True)
    if good.returncode:
        raise SystemExit("SPARKLE_KEY is not the private key of the public one in Leaf")
    return base64.b64encode(done.stdout).decode()


def notes(version):
    """What the version brings, by language, as the About dialog tells it."""
    news = json.loads((ROOT / "data/releases/news.json").read_text(encoding="utf-8"))
    release = next(r for r in news["releases"] if r["version"] == version)
    for language in ("en", "es"):
        prose = release[language]
        points = "".join(f"- {text}\n" for text in prose["highlights"])
        yield language, f"**{prose['title']}**\n\n{points}"


def appcast(version, url, length, signature, date=None):
    """A list with only this version: Leaf goes from any older one straight to it."""
    ET.register_namespace("sparkle", SPARKLE)
    shown = version.rsplit("-macos.", 1)[0]
    rss = ET.Element("rss", {"version": "2.0"})
    channel = ET.SubElement(rss, "channel")
    ET.SubElement(channel, "title").text = "Leaf"
    item = ET.SubElement(channel, "item")
    ET.SubElement(item, "title").text = f"Leaf {shown}"
    date = date or datetime.datetime.now(datetime.timezone.utc)
    ET.SubElement(item, "pubDate").text = date.strftime("%a, %d %b %Y %H:%M:%S +0000")
    ET.SubElement(item, f"{{{SPARKLE}}}version").text = build_number(version)
    ET.SubElement(item, f"{{{SPARKLE}}}shortVersionString").text = shown
    ET.SubElement(item, f"{{{SPARKLE}}}minimumSystemVersion").text = SYSTEM
    for language, text in notes(shown):
        ET.SubElement(item, "description", {
            XML_LANG: language, f"{{{SPARKLE}}}format": "markdown"}).text = text
    ET.SubElement(item, "enclosure", {
        "url": url, "length": str(length), "type": "application/octet-stream",
        f"{{{SPARKLE}}}edSignature": signature})
    ET.indent(rss)
    return ET.tostring(rss, encoding="unicode", xml_declaration=True) + "\n"


def main(arguments):
    secret = os.environ.get("SPARKLE_KEY", "")
    if not secret.strip():
        raise SystemExit("SPARKLE_KEY is empty: the repository has no such secret")
    if arguments == ["check-key"]:
        with tempfile.TemporaryDirectory() as folder:
            message = Path(folder) / "message"
            message.write_bytes(os.urandom(64))
            sign(message, secret)
        print("UPDATE_KEY_OK")
    elif len(arguments) == 3 and arguments[0] == "feed":
        release = Path(arguments[1])
        version = (release / "VERSION").read_text().strip()
        package = release / f"Leaf-{version}-macos-arm64.zip"
        url = ("https://github.com/frandavid100/leaf/releases/download/"
               f"v{version}/{package.name}")
        text = appcast(version, url, package.stat().st_size, sign(package, secret))
        Path(arguments[2]).write_text(text, encoding="utf-8")
        print("UPDATE_FEED_OK", version, build_number(version))
    else:
        raise SystemExit(__doc__)


if __name__ == "__main__":
    main(sys.argv[1:])
