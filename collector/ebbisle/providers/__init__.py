"""自動載入這個目錄下的每一家；加一個檔案就多一家。"""

from __future__ import annotations

import importlib
import pkgutil

from .. import accounts
from ..model import Provider


def load() -> list[Provider]:
    """每個帳號一個。"""
    kinds = {kind.id: kind for kind in _kinds()}
    return [kinds[a.tool](a) for a in accounts.load(tools())]


def tools() -> dict[str, str]:
    """支援的工具：id 和名稱。"""
    return {kind.id: kind.name for kind in _kinds()}


def _kinds() -> list[type[Provider]]:
    modules = (importlib.import_module(f"{__name__}.{m.name}") for m in pkgutil.iter_modules(__path__))
    return [m.PROVIDER for m in modules if hasattr(m, "PROVIDER")]
