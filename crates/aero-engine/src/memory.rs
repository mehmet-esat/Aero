//! Memory of the whole browser, counted like Task Manager's "Memory" column.

use aero_core::sleep::{Look, Release};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA};

/// How often the memory of all processes is looked at.
const EVERY: Duration = Duration::from_secs(5);

/// A process and everything it started.
fn tree(root_pid: u32) -> Vec<Look> {
    let all = parents();
    let Some(root) = look(root_pid) else { return Vec::new() };
    let mut out = vec![root];
    let mut seen = HashSet::from([root_pid]);
    let mut todo = vec![root];
    while let Some(parent) = todo.pop() {
        for &(pid, _) in all.iter().filter(|(_, p)| *p == parent.pid) {
            // Windows reuses ids: a process older than its "parent" is a
            // stranger whose real parent is long gone.
            if let Some(child) = look(pid).filter(|l| l.started >= parent.started)
                && seen.insert(pid)
            {
                out.push(child);
                todo.push(child);
            }
        }
    }
    out
}

/// Private working set of a process and everything it started, in bytes.
pub fn process_tree_private_bytes(root_pid: u32) -> u64 {
    tree(root_pid).iter().map(|l| l.bytes).sum()
}

/// Hands memory that Aero's processes no longer touch back to Windows, for as
/// long as Aero runs. On a thread of its own: it must not hold up drawing.
pub fn keep_small() {
    std::thread::spawn(|| {
        let mut release = Release::default();
        loop {
            std::thread::sleep(EVERY);
            for pid in release.due(Instant::now(), &tree(std::process::id())) {
                empty(pid);
            }
        }
    });
}

/// Takes the memory of a process out of RAM. Windows brings back what is touched
/// again, which is quick but not free: `Release` says when it is worth it.
fn empty(pid: u32) {
    // SAFETY: the handle is checked and closed here.
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA, 0, pid);
        if !h.is_null() {
            K32EmptyWorkingSet(h);
            CloseHandle(h);
        }
    }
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

/// `None` for a process that is gone or not ours to look at.
fn look(pid: u32) -> Option<Look> {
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
        // In steps of 100 nanoseconds.
        let [started, _, kernel, user] = t.map(|t| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64);
        let cpu = Duration::from_nanos((kernel + user) * 100);
        (timed && measured).then_some(Look { pid, started, cpu, bytes: m.PrivateWorkingSetSize as u64 })
    }
}
