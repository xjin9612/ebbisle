//! 系統頁的資料：這台電腦，加上 WSL 裡的收集器回報的部分。

use serde::Deserialize;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Machine {
    pub cpu: f64,
    pub memory: f64,
    pub gpu: Option<f64>,
    pub ports: Vec<Port>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Port {
    pub port: u16,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Docker {
    pub running: u32,
    pub memory: u64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Linux {
    pub memory_used: u64,
    pub docker: Option<Docker>,
    pub ports: Vec<Port>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Wsl {
    #[default]
    Asking,
    Off,
    On(Linux),
    Failed(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct System {
    pub machine: Option<Machine>,
    pub wsl: Wsl,
}

impl System {
    /// 兩邊的 port 合在一起；同一個 port 以 WSL 的名稱為準。
    pub fn ports(&self) -> Vec<Port> {
        let mut all = match &self.wsl {
            Wsl::On(linux) => linux.ports.clone(),
            _ => Vec::new(),
        };
        for port in self.machine.iter().flat_map(|m| &m.ports) {
            if !all.iter().any(|p| p.port == port.port) {
                all.push(port.clone());
            }
        }
        all.sort_by_key(|p| p.port);
        all
    }
}

pub fn gigabytes(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1024f64.powi(3))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn sample() -> System {
        let port = |port, name: &str| Port { port, name: name.into() };
        System {
            machine: Some(Machine { cpu: 12.0, memory: 56.0, gpu: Some(6.0), ports: vec![port(8080, "java"), port(3000, "relay")] }),
            wsl: Wsl::On(Linux {
                memory_used: 3_328_599_654,
                docker: Some(Docker { running: 4, memory: 1_288_490_188 }),
                ports: vec![port(3000, "node"), port(5432, "postgres")],
            }),
        }
    }

    #[test]
    fn merges_ports_and_prefers_the_name_from_wsl() {
        let ports: Vec<_> = sample().ports().into_iter().map(|p| format!("{} {}", p.port, p.name)).collect();
        assert_eq!(ports, ["3000 node", "5432 postgres", "8080 java"]);
    }

    #[test]
    fn reads_what_the_collector_writes() {
        let linux: Linux = serde_json::from_str(r#"{"memory_used":1,"docker":null,"ports":[{"port":22,"name":""}]}"#).unwrap();
        assert_eq!((linux.docker, linux.ports.len()), (None, 1));
    }
}
