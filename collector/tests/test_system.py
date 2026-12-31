
from ebbisle import system
from support import Sandbox


class SystemTest(Sandbox):
    def test_reads_docker_and_ports(self):
        self.script("docker", """import sys
print({"version": "27.0", "ps": "db\\t0.0.0.0:5432->5432/tcp, [::]:5432->5432/tcp\\nweb\\t", "stats": "512MiB / 7GiB\\n1.5GiB / 7GiB"}[sys.argv[1]])""")
        self.script("ss", """print('LISTEN 0 1 0.0.0.0:5432 0.0.0.0:*')
print('LISTEN 0 1 [::]:3000 [::]:* users:(("node",pid=9,fd=1))')""")
        result = system.read()
        self.assertEqual(result["docker"], {"running": 2, "memory": 2 * 1024**3})
        self.assertEqual(result["ports"], [{"port": 3000, "name": "node"}, {"port": 5432, "name": "db"}])
        self.assertGreater(result["memory_used"], 0)

    def test_without_docker(self):
        self.script("docker", "raise SystemExit(1)")  # 蓋過這台電腦真的 Docker
        self.assertIsNone(system.read()["docker"])
