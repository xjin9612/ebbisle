//! 這台電腦的 CPU、記憶體、GPU，以及 Windows 端被占用的 port。

use ebbisle::system::{Machine, Port};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData,
    PdhGetFormattedCounterArrayW, PdhOpenQueryW,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetSystemTimes, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows::core::{PWSTR, w};

/// 系統自己用的 port 不列：低號的系統服務、高號的動態 port，以及這些程式。
const PORTS: std::ops::Range<u16> = 1024..49152;
const NOT_YOURS: [&str; 5] = ["svchost", "System", "wslrelay", "lsass", "services"];

/// 開著系統頁時才存在；CPU 和 GPU 要靠前後兩次讀數相減。
pub struct Meter {
    query: PDH_HQUERY,
    gpu: Option<PDH_HCOUNTER>,
    last: Option<(u64, u64)>,
}

impl Meter {
    pub fn new() -> Self {
        let (mut query, mut counter) = (PDH_HQUERY::default(), PDH_HCOUNTER::default());
        let gpu = unsafe {
            (PdhOpenQueryW(None, 0, &mut query) == 0 && PdhAddEnglishCounterW(query, w!(r"\GPU Engine(*)\Utilization Percentage"), 0, &mut counter) == 0)
                .then_some(counter)
        };
        let mut meter = Self { query, gpu, last: None };
        meter.read();
        meter
    }

    pub fn read(&mut self) -> Machine {
        Machine { cpu: self.cpu(), memory: memory(), gpu: self.gpu(), ports: ports() }
    }

    fn cpu(&mut self) -> f64 {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_err() {
            return 0.0;
        }
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // kernel 已經包含 idle
        let now = (ticks(idle), ticks(kernel) + ticks(user));
        let before = self.last.replace(now).unwrap_or(now);
        let total = now.1.saturating_sub(before.1);
        if total == 0 { 0.0 } else { 100.0 - now.0.saturating_sub(before.0) as f64 * 100.0 / total as f64 }
    }

    /// 同一種引擎的用量加總後取最忙的一種，和工作管理員的算法相同。
    fn gpu(&self) -> Option<f64> {
        let counter = self.gpu?;
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None);
            // 緩衝區後段還要放名稱字串；用項目型別配置，才符合對齊要求
            let mut buffer: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = vec![Default::default(); size as usize / size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() + 1];
            if PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, Some(buffer.as_mut_ptr())) != 0 {
                return None;
            }
            let mut engines = std::collections::HashMap::<String, f64>::new();
            for item in &buffer[..(count as usize).min(buffer.len())] {
                // pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_3D：去掉 pid 就是同一個引擎
                let name = item.szName.to_string().unwrap_or_default();
                let engine = name.split_once("_luid_").map_or(name.clone(), |(_, rest)| rest.to_string());
                *engines.entry(engine).or_default() += item.FmtValue.Anonymous.doubleValue;
            }
            Some(engines.into_values().fold(0.0, f64::max).min(100.0))
        }
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

fn memory() -> f64 {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let _ = unsafe { GlobalMemoryStatusEx(&mut status) };
    f64::from(status.dwMemoryLoad)
}

fn ports() -> Vec<Port> {
    let port = |raw: u32| u16::from_be(raw as u16);
    let mut found: Vec<(u16, u32)> = table::<MIB_TCPROW_OWNER_PID>(u32::from(AF_INET.0)).iter().map(|r| (port(r.dwLocalPort), r.dwOwningPid)).collect();
    found.extend(table::<MIB_TCP6ROW_OWNER_PID>(u32::from(AF_INET6.0)).iter().map(|r| (port(r.dwLocalPort), r.dwOwningPid)));
    found.sort_unstable();
    found.dedup_by_key(|(port, _)| *port);
    found
        .into_iter()
        .filter(|(port, _)| PORTS.contains(port))
        .map(|(port, pid)| Port { port, name: process(pid) })
        // 看不到名稱的都是系統權限的程式
        .filter(|p| !p.name.is_empty() && !NOT_YOURS.iter().any(|n| n.eq_ignore_ascii_case(&p.name)))
        .collect()
}

/// 讀出整張監聽表。資料開頭是筆數（u32），後面接著一列一列的 `Row`。
fn table<Row: Copy>(family: u32) -> Vec<Row> {
    let mut size = 0;
    unsafe {
        GetExtendedTcpTable(None, &mut size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0);
        // 兩次呼叫之間可能多出幾筆，多留一點空間
        size += 1024;
        let mut buffer = vec![0u32; (size as usize).div_ceil(4)];
        if GetExtendedTcpTable(Some(buffer.as_mut_ptr().cast()), &mut size, false, family, TCP_TABLE_OWNER_PID_LISTENER, 0) != 0 {
            return Vec::new();
        }
        let room = (buffer.len() * 4 - 4) / size_of::<Row>();
        let first = buffer.as_ptr().add(1).cast::<Row>();
        (0..(buffer[0] as usize).min(room)).map(|i| first.add(i).read_unaligned()).collect()
    }
}

fn process(pid: u32) -> String {
    let mut path = [0u16; 520];
    let mut length = path.len() as u32;
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(handle);
        if read.is_err() {
            return String::new();
        }
    }
    let path = String::from_utf16_lossy(&path[..length as usize]);
    let file = path.rsplit('\\').next().unwrap_or_default();
    file.strip_suffix(".exe").unwrap_or(file).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_machine() {
        let mut meter = Meter::new();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let machine = meter.read();
        assert!((0.0..=100.0).contains(&machine.cpu) && machine.memory > 0.0 && machine.memory <= 100.0, "{machine:?}");
        assert!(machine.gpu.is_none_or(|g| (0.0..=100.0).contains(&g)));
    }

    #[test]
    fn finds_who_is_listening() {
        let listener = (20_000..30_000).find_map(|port| std::net::TcpListener::bind(("127.0.0.1", port)).ok()).unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(table::<MIB_TCPROW_OWNER_PID>(u32::from(AF_INET.0)).iter().any(|r| u16::from_be(r.dwLocalPort as u16) == port));
        // Wine 不回報是哪個程式，只在真的 Windows 上檢查名稱
        if let Some(found) = ports().into_iter().find(|p| p.port == port) {
            assert!(found.name.starts_with("ebbisle"), "{found:?}");
        }
    }
}
