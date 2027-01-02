"""打包出來的 zip 裡，每個連結都要打得開。"""

import posixpath
import re
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path

import release

LINK = re.compile(r'\]\(([^)\s]+)[^)]*\)|\b(?:src|href)="([^"]+)"')


class PackTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        exe = Path(temp.name, "ebbisle.exe")
        exe.write_bytes(b"MZ")
        subprocess.run([sys.executable, release.ROOT / "tools/release.py", "pack", "v1.2.3", exe], cwd=temp.name, check=True)
        archive = zipfile.ZipFile(Path(temp.name, "ebbisle-v1.2.3.zip"))
        self.addCleanup(archive.close)
        self.files = {name: archive.read(name) for name in archive.namelist()}

    def links(self):
        for name, data in self.files.items():
            if name.endswith(".md"):
                yield from ((name, one or two) for one, two in LINK.findall(data.decode()))

    def test_every_link_leads_somewhere(self):
        ours = re.compile(rf"{release.REPO}/(raw|blob)/v1\.2\.3/([^#]+)")
        kinds = set()
        for name, link in self.links():
            with self.subTest(file=name, link=link):
                if found := ours.match(link):
                    self.assertTrue((release.ROOT / found[2]).is_file())
                    self.assertEqual(found[1] == "raw", found[2].endswith((".gif", ".png", ".svg")))
                    kinds.add(found[1])
                elif not re.match(r"https?:|#", link):
                    self.assertIn(posixpath.normpath(posixpath.join(posixpath.dirname(name), link.partition("#")[0])), self.files)
        self.assertEqual(kinds, {"raw", "blob"})

    def test_what_is_in_the_zip_stays_relative(self):
        links = {link for name, link in self.links() if name == "ebbisle/README.zh-TW.md"}
        self.assertLessEqual({"README.md", "LICENSE", "THIRD_PARTY.md", "collector/README.md#帳號與工具位置", "#在小島上核准"}, links)

    def test_a_link_to_nothing_stops_the_release(self):
        with self.assertRaisesRegex(SystemExit, "nowhere.md"):
            release.packed_links("[x](docs/nowhere.md)", release.ROOT / "README.md", "1.2.3", set())


if __name__ == "__main__":
    unittest.main()
