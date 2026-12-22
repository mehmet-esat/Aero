//! Memory of the whole browser, counted like Task Manager's "Memory" column.

use std::collections::HashSet;
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// Private working set of a process and everything it started, in bytes.
pub fn process_tree_private_bytes(root_pid: u32) -> u64 {
    let all = parents();
    let Some((started, mut total)) = usage(root_pid) else { return 0 };
    let mut seen = HashSet::from([root_pid]);
    let mut todo = vec![(root_pid, started)];
    while let Some((parent, parent_started)) = todo.pop() {
        for &(pid, _) in all.iter().filter(|(_, p)| *p == parent) {
            // Windows reuses ids: a process older than its "parent" is a
            // stranger whose real parent is long gone.
            if let Some((started, bytes)) = usage(pid).filter(|(s, _)| *s >= parent_started)
                && seen.insert(pid)
            {
                total += bytes;
                todo.push((pid, started));
            }
        }
    }
    total
}

/// (process, parent) for every running process.
fn parents() -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e);
        while more != 0 {
            out.push((e.th32ProcessID, e.th32ParentProcessID));
            more = Process32NextW(snap, &mut e);
        }
        CloseHandle(snap);
    }
    out
}

/// Start time and private working set; `None` for a process that is gone or
/// not ours to look at.
fn usage(pid: u32) -> Option<(u64, u64)> {
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [start, exit, kernel, user] = &mut t;
        let timed = GetProcessTimes(h, start, exit, kernel, user) != 0;
        let mut m: PROCESS_MEMORY_COUNTERS_EX2 = std::mem::zeroed();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
        let measured = K32GetProcessMemoryInfo(h, (&raw mut m).cast(), size) != 0;
        CloseHandle(h);
        let started = ((t[0].dwHighDateTime as u64) << 32) | t[0].dwLowDateTime as u64;
        (timed && measured).then_some((started, m.PrivateWorkingSetSize as u64))
    }
}
