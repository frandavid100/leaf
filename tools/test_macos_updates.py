import base64
import json
import subprocess
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

import macos_updates as updates


def new_key():
    """A key for the tests, as Sparkle writes them: the secret and the public one."""
    private = subprocess.run(
        [updates.OPENSSL, "genpkey", "-algorithm", "ed25519", "-outform", "DER"],
        check=True, capture_output=True).stdout
    public = subprocess.run(
        [updates.OPENSSL, "pkey", "-inform", "DER", "-pubout", "-outform", "DER"],
        check=True, capture_output=True, input=private).stdout
    return tuple(base64.b64encode(der[-32:]).decode() for der in (private, public))


class MacUpdatesTests(unittest.TestCase):
    def test_build_numbers_grow_with_the_versions(self):
        versions = [
            "0.1.0-alpha.49-macos.1", "0.1.0-beta.2-macos.1", "0.1.0-beta.2-macos.2",
            "0.1.0-beta.10-macos.1", "0.1.0-rc.1-macos.1", "0.1.0-macos.1", "0.1.1-beta.1-macos.1",
            "0.2.0-alpha.1-macos.1", "1.0.0-macos.1",
        ]
        numbers = [tuple(map(int, updates.build_number(v).split("."))) for v in versions]
        self.assertEqual(numbers, sorted(set(numbers)))
        # The packages without updates had a 1.
        self.assertGreater(numbers[0], (1,))
        for wrong in ("0.1.0-beta.2", "0.1.0-beta.100-macos.1", "0.1.0-gamma.1-macos.1"):
            self.assertRaises(ValueError, updates.build_number, wrong)

    def test_a_signature_needs_the_right_key(self):
        secret, public = new_key()
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / "file"
            file.write_bytes(b"Leaf")
            self.assertEqual(len(base64.b64decode(updates.sign(file, secret + "\n", public))), 64)
            for wrong in (new_key()[0], "no", base64.b64encode(b"short").decode()):
                with self.assertRaises(SystemExit) as error:
                    updates.sign(file, wrong, public)
                self.assertNotIn(wrong, str(error.exception).split())

    def test_the_list_says_the_news_in_each_language(self):
        version = json.loads(
            (updates.ROOT / "data/releases/news.json").read_text(encoding="utf-8")
        )["releases"][0]["version"]
        root = ET.fromstring(updates.appcast(f"{version}-macos.1", "https://x/y.zip", 7, "abc"))
        item = root.find("channel/item")
        name = "{" + updates.SPARKLE + "}"
        self.assertEqual(item.find(name + "shortVersionString").text, version)
        self.assertEqual(
            item.find(name + "version").text, updates.build_number(f"{version}-macos.1"))
        self.assertEqual(
            [d.get(updates.XML_LANG) for d in item.findall("description")], ["en", "es"])
        enclosure = item.find("enclosure")
        self.assertEqual(enclosure.get(name + "edSignature"), "abc")
        self.assertEqual(enclosure.get("length"), "7")


if __name__ == "__main__":
    unittest.main()
