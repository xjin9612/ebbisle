import io
import json
import os
import shutil
import subprocess
import sys
import threading
import zipfile
from pathlib import Path
from unittest import mock

from ebbisle import install
from support import Sandbox

HERE = Path(install.__file__).resolve().parent


def pack(files):
    out = io.BytesIO()
    with zipfile.ZipFile(out, "w") as archive:
        for name, text in files.items():
            archive.writestr(name, text)
    return out.getvalue()


def everything():
    return pack({f"ebbisle/{f.relative_to(HERE)}": f.read_text() for f in HERE.rglob("*") if f.suffix in (".py", ".json")})


class InstallTest(Sandbox):
    def test_replaces_its_own_and_keeps_yours(self):
        target = self.home / "a b/ebbisle"
        install.install(pack({"ebbisle/one.py": "1", "ebbisle/old.py": "old"}), target)
        (target / "ebbisle/mine.py").write_text("mine")
        install.install(pack({"ebbisle/one.py": "2", "ebbisle/new/two.py": "2"}), target)
        found = {str(f.relative_to(target)): f.read_text() for f in target.rglob("*.py")}
        self.assertEqual(found, {"ebbisle/one.py": "2", "ebbisle/new/two.py": "2", "ebbisle/mine.py": "mine"})
        self.assertEqual(sorted(f.name for f in target.iterdir()), ["ebbisle", "installed.json"])

    def test_a_failure_leaves_the_old_one(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "old", "b": "file"}), target)
        with self.assertRaises(OSError):
            install.install(pack({"a.py": "new", "b/c.py": "new"}), target)
        self.assertEqual((target / "a.py").read_text(), "old")
        self.assertEqual(sorted(f.name for f in target.iterdir()), ["a.py", "b", "installed.json"])

    def test_a_failure_halfway_puts_everything_back(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "old", "c.py": "old", "gone.py": "old"}), target)
        before = {f.name: f.read_text() for f in target.iterdir()}
        real = os.replace

        def full(source, to):
            if Path(source).parent.name == "new" and Path(to).name == "c.py":
                raise OSError("disk")
            real(source, to)

        with mock.patch("os.replace", full), self.assertRaises(OSError):
            install.install(pack({"a.py": "new", "b.py": "new", "c.py": "new"}), target)
        self.assertEqual({f.name: f.read_text() for f in target.iterdir()}, before)

    def test_one_that_cannot_go_back_does_not_stop_the_rest(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "old", "b.py": "old", "c.py": "old"}), target)
        real = os.replace

        def stuck(source, to):
            if (Path(source).parent.name, Path(to).name) in (("new", "c.py"), ("old", "a.py")):
                raise OSError("disk")
            real(source, to)

        with mock.patch("os.replace", stuck), self.assertRaises(OSError):
            install.install(pack({"a.py": "new", "b.py": "new", "c.py": "new"}), target)
        self.assertEqual([(target / name).read_text() for name in ("a.py", "b.py", "c.py")], ["new", "old", "old"])

    def test_clears_what_a_killed_install_left(self):
        target = self.home / "ebbisle"
        (target / ".ebbisle-installing-x/new").mkdir(parents=True)
        (target / ".ebbisle-installing-x/new/a.py").write_text("half")
        install.install(pack({"a.py": "1"}), target)
        self.assertEqual(sorted(f.name for f in target.iterdir()), ["a.py", "installed.json"])

    def test_waits_for_the_other_install(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "old", "b.py": "old"}), target)
        real, other = os.replace, threading.Thread(target=install.install, args=(pack({"a.py": "2", "b.py": "2"}), target))
        seen = []

        def slow(source, to):
            if not other.ident:
                other.start()
                other.join(0.3)
                seen.append(other.is_alive())
            real(source, to)

        with mock.patch("os.replace", slow):
            install.install(pack({"a.py": "1", "b.py": "1"}), target)
            other.join(10)
        self.assertEqual(seen, [True])
        self.assertEqual([(target / name).read_text() for name in ("a.py", "b.py")], ["2", "2"])

    def test_only_removes_what_is_inside(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "1", "gone.py": "1"}), target)
        beside, far = self.home / "mine.txt", self.home / "far/mine.txt"
        far.parent.mkdir()
        for file in (beside, far):
            file.write_text("1")
        listed = json.loads((target / "installed.json").read_text())
        mark = listed["files"]["gone.py"]
        listed["files"] |= {"../mine.txt": mark, str(far): mark}
        (target / "installed.json").write_text(json.dumps(listed))
        install.install(pack({"a.py": "2"}), target)
        self.assertTrue(beside.exists() and far.exists())
        self.assertEqual(sorted(f.name for f in target.iterdir()), ["a.py", "installed.json"])

    def test_leaves_a_repo_alone(self):
        (self.home / "repo/.git").mkdir(parents=True)
        for target in ("repo", "repo/collector"):
            with self.assertRaises(install.Refused):
                install.install(pack({"a.py": "1"}), self.home / target)
        self.assertFalse((self.home / "repo/a.py").exists())

    def test_your_own_file_is_kept_when_a_new_one_has_its_name(self):
        target = self.home / "ebbisle"
        install.install(pack({"ebbisle/a.py": "1"}), target)
        mine = target / "ebbisle/providers/mine.py"
        for n, text in enumerate(("first", "second"), 1):
            mine.parent.mkdir(exist_ok=True)
            mine.write_text(text)
            listed = json.loads((target / "installed.json").read_text())
            listed["files"].pop("ebbisle/providers/mine.py", None)
            (target / "installed.json").write_text(json.dumps(listed))
            kept = install.install(pack({"ebbisle/a.py": "2", "ebbisle/providers/mine.py": "official"}), target)
            self.assertEqual((kept, (kept / "ebbisle/providers/mine.py").read_text(), mine.read_text()), (target / f"replaced-{n}", text, "official"))
        self.assertIsNone(install.install(pack({"ebbisle/a.py": "3", "ebbisle/providers/mine.py": "newer"}), target))

    def test_nothing_changes_when_your_file_cannot_be_kept(self):
        target = self.home / "ebbisle"
        target.mkdir()
        (target / "a.py").write_text("mine")
        for name in ("shutil.copy2", "os.replace"):
            with mock.patch(name, side_effect=OSError("disk")), self.assertRaises(OSError):
                install.install(pack({"a.py": "new"}), target)
            self.assertEqual([(f.name, f.read_text()) for f in target.iterdir()], [("a.py", "mine")])

    def test_your_only_copy_is_never_deleted(self):
        target = self.home / "ebbisle"
        target.mkdir()
        (target / "a.py").write_text("mine")
        real = os.replace

        def stuck(source, to):
            if (Path(source).parent.name, Path(to).name) in (("new", "b.py"), ("old", "a.py")):
                raise OSError("disk")
            real(source, to)

        with mock.patch("os.replace", stuck), self.assertRaises(OSError) as caught:
            install.install(pack({"a.py": "new", "b.py": "new"}), target)
        self.assertEqual((caught.exception.kept / "a.py").read_text(), "mine")

    def test_says_where_your_file_is_when_an_old_one_cannot_be_removed(self):
        target = self.home / "ebbisle"
        install.install(pack({"old.py": "1", "older.py": "1"}), target)
        (target / "a.py").write_text("mine")
        real = Path.unlink

        def busy(path, *given, **more):
            if path.name == "older.py":
                raise PermissionError("busy")
            real(path, *given, **more)

        with mock.patch.object(Path, "unlink", busy), self.assertRaises(OSError) as caught:
            install.install(pack({"a.py": "new"}), target)
        self.assertEqual((caught.exception.kept / "a.py").read_text(), "mine")
        (target / "old.py").write_text("new and mine")
        install.install(pack({"a.py": "new"}), target)
        self.assertEqual(((target / "old.py").read_text(), (target / "older.py").exists()), ("new and mine", False), "刪掉的就不再算過期")

    def test_a_list_that_is_not_ours_is_kept(self):
        target = self.home / "ebbisle"
        target.mkdir()
        (target / "notes.txt").write_text("mine")
        lists = ("my own file", '["notes.txt"]', '["ebbisle/__main__.py", {"name": "my tool"}, "notes.txt"]', '{"files": {"notes.txt": null}}')
        for n, text in enumerate(lists, 1):
            (target / "installed.json").write_text(text)
            kept = install.install(pack({"a.py": "1"}), target)
            self.assertEqual((kept, (kept / "installed.json").read_text()), (target / f"replaced-{n}", text))
        self.assertTrue((target / "notes.txt").exists())

    def test_a_file_you_changed_is_yours(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "1", "old.py": "1"}), target)
        for name in ("a.py", "old.py"):
            (target / name).write_text("mine")
        kept = install.install(pack({"a.py": "2"}), target)
        self.assertEqual([(kept / "a.py").read_text(), (target / "a.py").read_text(), (target / "old.py").read_text()], ["mine", "2", "mine"])

    def test_a_wrong_source_changes_nothing(self):
        target = self.home / "ebbisle"
        install.install(everything(), target)
        before = sorted(target.rglob("*"))
        part = self.home / "part/ebbisle"
        part.mkdir(parents=True)
        for name in ("__init__.py", "__main__.py", "store.py"):
            shutil.copy2(HERE / name, part)
        without = self.home / "without/ebbisle"
        shutil.copytree(HERE, without, ignore=shutil.ignore_patterns("run.py", "__pycache__"))
        linked = self.home / "linked"
        linked.mkdir()
        (linked / "ebbisle").symlink_to(target / "ebbisle")
        for source in (HERE, self.home / "nowhere", part.parent, without.parent, target, linked):
            done = subprocess.run([sys.executable, str(HERE / "install.py"), str(target), str(source)], capture_output=True, text=True, cwd="/")
            self.assertEqual((done.returncode, done.stdout, sorted(target.rglob("*"))), (1, "Not installed: source\n", before), source)

    def test_only_writes_its_own_temporary_files(self):
        target, far = self.home / "ebbisle", self.home / "far.txt"
        install.install(pack({"a.py": "1", "old.py": "1"}), target)
        far.write_text("mine")
        (target / "installed.json.tmp").symlink_to(far)
        install.install(pack({"a.py": "2"}), target)
        self.assertEqual((far.read_text(), (target / "installed.json.tmp").is_symlink(), (target / "installed.json").is_symlink()), ("mine", True, False))

    def test_says_where_your_file_is_when_setup_cannot_start(self):
        target = self.home / "ebbisle"
        target.mkdir()
        (target / "a.py").write_text("mine")
        given = mock.Mock(buffer=io.BytesIO(pack({"a.py": "new"})))
        broken = mock.patch.object(install, "setup", side_effect=OSError("x"))
        with broken, mock.patch.multiple("sys", argv=["", str(target)], stdin=given), mock.patch("builtins.print") as said:
            install.main()
        self.assertEqual(json.loads(said.call_args.args[0]), {"error": "files", "why": "x", "kept": str(target / "replaced-1")})

    def test_installs_by_hand(self):
        target = self.home / "a b/ebbisle"
        (target / "ebbisle/providers").mkdir(parents=True)
        (target / "ebbisle/providers/agy.py").write_text("mine")
        (self.home / ".claude").mkdir()
        done = subprocess.run([sys.executable, str(HERE / "install.py"), str(target), str(HERE.parent)], capture_output=True, text=True, cwd="/", check=True)
        self.assertIn("Claude", done.stdout)
        self.assertEqual((target / "replaced-1/ebbisle/providers/agy.py").read_text(), "mine")
        self.assertEqual((target / "ebbisle/providers/agy.py").read_bytes(), (HERE / "providers/agy.py").read_bytes())
        self.assertFalse((target / "tests").exists())

    def test_never_writes_through_a_linked_folder(self):
        target, repo = self.home / "ebbisle", self.home / "repo"
        repo.mkdir()
        target.mkdir()
        (repo / "a.py").write_text("mine")
        (target / "ebbisle").symlink_to(repo)
        with self.assertRaises(install.Refused):
            install.install(pack({"ebbisle/a.py": "new"}), target)
        self.assertEqual((repo / "a.py").read_text(), "mine")

    def test_what_could_not_be_removed_is_removed_next_time(self):
        target = self.home / "ebbisle"
        install.install(pack({"a.py": "1", "old.py": "1"}), target)
        with mock.patch.object(Path, "unlink", side_effect=PermissionError("busy")), self.assertRaises(OSError):
            install.install(pack({"a.py": "2"}), target)
        install.install(pack({"a.py": "2"}), target)
        self.assertEqual(sorted(f.name for f in target.iterdir()), ["a.py", "installed.json"])

    def test_works_the_way_the_island_runs_it(self):
        (self.home / ".claude").mkdir()
        target = self.home / "a b/ebbisle"
        script = (HERE / "install.py").read_bytes()
        command = "import sys;n=int(sys.stdin.buffer.readline());exec(sys.stdin.buffer.read(n))"
        given = b"%d\n" % len(script) + script + everything()
        done = subprocess.run([sys.executable, "-c", command, str(target)], input=given, capture_output=True, cwd="/")
        answer = json.loads(done.stdout)
        self.assertFalse(answer["partly"])
        said = answer["said"]
        self.assertTrue(any("Claude" in line for line in said), said)
        self.assertIn(str(target), json.loads((self.home / ".claude/settings.json").read_text())["statusLine"]["command"])
        again = subprocess.run([sys.executable, "-c", command, str(target)], input=given, capture_output=True, cwd="/")
        self.assertIn("不需要修改", " ".join(json.loads(again.stdout)["said"]))
        (self.home / ".claude/settings.json").write_text("{ // 註解")
        broken = json.loads(subprocess.run([sys.executable, "-c", command, str(target)], input=given, capture_output=True, cwd="/").stdout)
        self.assertTrue(broken["partly"] and any("沒有修改" in line for line in broken["said"]), broken)
