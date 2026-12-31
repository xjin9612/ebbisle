import ast
import json
import os
import re
from unittest import mock

from ebbisle import sessions, store, text
from support import ROOT, SessionBox

SOURCE = ROOT / "ebbisle"
CHINESE = re.compile(r"[\u3000-\u303f\u4e00-\u9fff\uff00-\uffef]")


def names(template):
    return set(re.findall(r"\{(\w+)\}", template))


class TextTest(SessionBox):
    def setUp(self):
        super().setUp()
        text._catalog.cache_clear()
        self.addCleanup(text._catalog.cache_clear)

    def test_uses_the_language_of_the_island(self):
        folder = self.home / "island"
        folder.mkdir()
        sessions.connect_island(str(folder))
        (folder / "settings.used.json").write_text('{"language": "../xx"}')
        catalog = {"{n} 天": "{n} days", "每週": ""}

        def load(file):
            return catalog if file == SOURCE / "locales/xx.json" else {"language": "../xx"}
        with mock.patch("ebbisle.text.load_json", side_effect=load):
            self.assertEqual((text.t("{n} 天", n=3), text.t("每週"), text.t("還沒有的")), ("3 days", "每週", "還沒有的"))
        text._catalog.cache_clear()
        self.assertEqual(text.t("{n} 天", n=3), "3 天")

    def test_follows_windows_until_the_island_decides(self):
        for said, wanted, shown in (("ja-JP", "en", "Weekly"), ("zh-CN", "zh", "每週"), ("", None, "每週")):
            (store.data_dir() / text.FILE).unlink(missing_ok=True)
            self.script("cmd", f"print({said!r})")
            with mock.patch.dict(os.environ, {"EBBISLE_CMD": str(self.bin / "cmd")}), mock.patch("ebbisle.shell.WINDOWS_ROOT", self.home):
                text.follow_windows()
            self.assertEqual((store.load_json(store.data_dir() / text.FILE).get("language"), text.t("每週")), (wanted, shown))
        folder = self.home / "island"
        folder.mkdir()
        sessions.connect_island(str(folder))
        (folder / "settings.used.json").write_text('{"language": "en"}')
        with mock.patch("ebbisle.shell.ask_windows") as asked:
            text._catalog.cache_clear()
            text.follow_windows()
        asked.assert_not_called()
        self.assertEqual(text.t("每週"), "Weekly")

    def test_every_text_goes_through_the_catalog(self):
        keys = {}
        for file in SOURCE.rglob("*.py"):
            tree = ast.parse(file.read_text())
            told = set()
            for node in ast.walk(tree):
                body = getattr(node, "body", None)
                if isinstance(body, list) and body and isinstance(body[0], ast.Expr):
                    told.add(id(body[0].value))  # 說明文字
                if isinstance(node, ast.Call) and getattr(node.func, "id", "") in ("t", "mark") and isinstance(node.args[0], ast.Constant):
                    told.add(id(node.args[0]))
                    keys[node.args[0].value] = file.name
                    if node.func.id == "t":
                        self.assertEqual(names(node.args[0].value), {k.arg for k in node.keywords}, f"{file.name}：{node.args[0].value}")
            for node in ast.walk(tree):
                if isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in told:
                    self.assertIsNone(CHINESE.search(node.value), f"{file.name}：「{node.value}」要放進 t()")
        self.assertGreater(len(keys), 80)
        for file in (SOURCE / "locales").glob("*.json"):
            for key, said in json.loads(file.read_text()).items():
                self.assertIn(key, keys, f"{file.name}：程式裡沒有這句了")
                self.assertTrue(not said or names(said) == names(key), f"{file.name}：{key}")
