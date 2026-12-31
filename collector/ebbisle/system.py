"""WSL 的記憶體、Docker 容器、被占用的 port。"""

from __future__ import annotations

import re
import subprocess
from pathlib import Path

from . import shell

UNITS = {"B": 1, "KIB": 1024, "MIB": 1024**2, "GIB": 1024**3, "KB": 1000, "MB": 1000**2, "GB": 1000**3}


def read() -> dict:
    docker, containers = _docker()
    return {**_memory(), "docker": docker, "ports": _ports(_run("ss", "-Hltnp"), containers)}


def _run(command: str, *args: str) -> str:
    executable = shell.find(command)
    if not executable:
        return ""
    try:
        done = subprocess.run([executable, *args], stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=8)
    except (OSError, subprocess.TimeoutExpired):
        return ""
    return done.stdout if done.returncode == 0 else ""


def _memory() -> dict:
    fields = dict(re.findall(r"^(\w+):\s+(\d+) kB", Path("/proc/meminfo").read_text(), re.M))
    total, free = int(fields["MemTotal"]) * 1024, int(fields["MemAvailable"]) * 1024
    return {"memory_used": total - free}


def _docker() -> tuple[dict | None, dict[int, str]]:
    """沒裝或沒開就回傳 None；另外回傳對外的 port 各屬於哪個容器。"""
    version = _run("docker", "version", "--format", "{{.Server.Version}}")
    if not version.strip():
        return None, {}
    owners = {}
    names = _run("docker", "ps", "--format", "{{.Names}}\t{{.Ports}}").splitlines()
    for line in names:
        name, _, ports = line.partition("\t")
        owners.update({int(port): name for port in re.findall(r":(\d+)->", ports)})
    usage = _run("docker", "stats", "--no-stream", "--format", "{{.MemUsage}}") if names else ""
    return {"running": len(names), "memory": sum(_bytes(line.split("/")[0]) for line in usage.splitlines())}, owners


def _bytes(text: str) -> int:
    match = re.match(r"\s*([\d.]+)\s*([A-Za-z]+)", text)
    return int(float(match[1]) * UNITS.get(match[2].upper(), 0)) if match else 0


def _ports(text: str, containers: dict[int, str]) -> list[dict]:
    found: dict[int, str] = {}
    for line in text.splitlines():
        columns = line.split()
        if len(columns) < 4 or not (port := columns[3].rpartition(":")[2]).isdigit():
            continue
        # 只看得到自己程序的名稱；容器的 port 由 root 代開，改用容器名稱
        name = re.search(r'\(\("([^"]+)"', line)
        found[int(port)] = containers.get(int(port)) or (name[1] if name else found.get(int(port), ""))
    return [{"port": port, "name": name} for port, name in sorted(found.items())]
