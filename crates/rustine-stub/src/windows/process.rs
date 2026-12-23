//! Programme lancé par [Loader] : créé suspendu, puis bloqué sur son point d'entrée par une boucle « jmp $ » le temps que
//! Windows charge ses DLL. Sans interface de débogage. Programmes 32 et 64 bits.

use super::{Handle, message_of, name_in, quote_arguments, wide};
use rustine_core::host::{Launch, LiveProcess, Loaded};
use rustine_core::{msg, paths};
use std::ffi::c_void;
use std::ptr::{null, null_mut, with_exposed_provenance, with_exposed_provenance_mut};
use std::time::{Duration, Instant};
use windows_sys::Wdk::System::Threading::{NtQueryInformationProcess, ProcessBasicInformation};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Diagnostics::Debug::*;
use windows_sys::Win32::System::Diagnostics::ToolHelp::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::*;

struct WindowsProcess {
    process: Handle,
    thread: Handle,
    pid: u32,
    base: u64,
    size: u64,
    released: bool,
}

/// CONTEXT doit être aligné.
#[repr(align(16))]
struct Aligned(CONTEXT);

impl WindowsProcess {
    fn begin(&mut self) -> Result<(), String> {
        self.base = self.image_base().unwrap_or(0);
        let mut h = [0; 4096];
        if self.base == 0 || !self.read(self.base, &mut h) {
            return Ok(()); // on cherchera en marche
        }
        let number = |at: usize, n: usize| h.iter().skip(at).take(n).rev().fold(0, |v, &b| v << 8 | u64::from(b));
        let optional = number(0x3C, 4) as usize + 24;
        self.size = number(optional + 56, 4);
        let mut wow = 0;
        unsafe { IsWow64Process(self.process.0, &mut wow) };
        let entry = self.base + number(optional + 16, 4);
        // .NET « AnyCPU » : en-tête 32 bits dans un processus 64 bits, son point d'entrée ne sert pas.
        if entry == self.base || number(optional, 2) == 0x10B && wow == 0 {
            return Ok(());
        }
        let mut old = [0; 2];
        if !self.read(entry, &mut old) || !self.write(entry, &[0xEB, 0xFE]) {
            return Ok(());
        }
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if !self.step(2) {
                return Err(msg!("ended at once"));
            }
            if self.position(wow != 0) == entry {
                break;
            }
        }
        self.write(entry, &old);
        Ok(())
    }

    /// Dans le PEB 64 bits, présent aussi pour un programme 32 bits.
    fn image_base(&mut self) -> Option<u64> {
        let mut info = PROCESS_BASIC_INFORMATION::default();
        let size = size_of_val(&info) as u32;
        let status =
            unsafe { NtQueryInformationProcess(self.process.0, ProcessBasicInformation, (&raw mut info).cast(), size, null_mut()) };
        let mut b = [0; 8];
        (status >= 0 && self.read(info.PebBaseAddress as u64 + 0x10, &mut b)).then(|| u64::from_le_bytes(b))
    }

    /// Du fil principal, suspendu.
    fn position(&self, wow: bool) -> u64 {
        unsafe {
            if wow {
                let mut c = WOW64_CONTEXT { ContextFlags: WOW64_CONTEXT_CONTROL, ..Default::default() };
                return if Wow64GetThreadContext(self.thread.0, &mut c) != 0 { c.Eip.into() } else { 0 };
            }
            let mut c = Aligned(CONTEXT { ContextFlags: CONTEXT_CONTROL_AMD64, ..Default::default() });
            if GetThreadContext(self.thread.0, &mut c.0) != 0 { c.0.Rip } else { 0 }
        }
    }

    fn regions(&self, base: u64, size: u64) -> Vec<(u64, u64)> {
        let mut out = vec![];
        let mut at = base;
        while at < base + size {
            let mut i = MEMORY_BASIC_INFORMATION::default();
            let n = unsafe { VirtualQueryEx(self.process.0, address(at), &mut i, size_of_val(&i)) };
            if n == 0 || i.RegionSize == 0 {
                break;
            }
            let end = i.BaseAddress as u64 + i.RegionSize as u64;
            if i.State == MEM_COMMIT && i.Protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 {
                out.push((at, end.min(base + size) - at))
            }
            at = end
        }
        out
    }
}
fn address(at: u64) -> *const c_void {
    with_exposed_provenance(at as usize)
}

impl LiveProcess for WindowsProcess {
    fn modules(&mut self) -> Vec<Loaded> {
        let mut out = vec![];
        let mut snapshot = Handle(INVALID_HANDLE_VALUE);
        for _ in 0..10 {
            snapshot.0 = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, self.pid) };
            if snapshot.0 != INVALID_HANDLE_VALUE || unsafe { GetLastError() } != ERROR_BAD_LENGTH {
                break;
            }
        }
        if snapshot.0 != INVALID_HANDLE_VALUE {
            let mut m = MODULEENTRY32W { dwSize: size_of::<MODULEENTRY32W>() as u32, ..Default::default() };
            let mut more = unsafe { Module32FirstW(snapshot.0, &mut m) };
            while more != 0 {
                let base = m.modBaseAddr as u64;
                let regions = self.regions(base, m.modBaseSize.into());
                out.push(Loaded { name: name_in(&m.szModule), main: base == self.base, base, regions });
                more = unsafe { Module32NextW(snapshot.0, &mut m) }
            }
        }
        if self.base != 0 && !out.iter().any(|m| m.main) {
            out.push(Loaded { name: String::new(), main: true, base: self.base, regions: self.regions(self.base, self.size) })
        }
        out
    }
    fn read(&mut self, at: u64, out: &mut [u8]) -> bool {
        let mut n = 0;
        let ok = unsafe { ReadProcessMemory(self.process.0, address(at), out.as_mut_ptr().cast(), out.len(), &mut n) };
        ok != 0 && n == out.len()
    }
    fn write(&mut self, at: u64, data: &[u8]) -> bool {
        let (h, p) = (self.process.0, with_exposed_provenance_mut(at as usize));
        let (mut old, mut ignored, mut n) = (0, 0, 0);
        unsafe {
            // Avec copie : une DLL partagée ne doit changer que dans ce programme.
            let mut allow = |rights| VirtualProtectEx(h, p, data.len(), rights, &mut old) != 0;
            let changed = allow(PAGE_EXECUTE_WRITECOPY) || allow(PAGE_EXECUTE_READWRITE);
            let ok = WriteProcessMemory(h, p, data.as_ptr().cast(), data.len(), &mut n) != 0 && n == data.len();
            if changed {
                VirtualProtectEx(h, p, data.len(), old, &mut ignored);
            }
            FlushInstructionCache(h, p, data.len());
            ok
        }
    }
    fn step(&mut self, ms: u64) -> bool {
        unsafe {
            ResumeThread(self.thread.0);
            if WaitForSingleObject(self.process.0, ms as u32) == WAIT_TIMEOUT {
                return SuspendThread(self.thread.0) != u32::MAX;
            }
        }
        self.released = true;
        false
    }
    fn release(&mut self) {
        if !std::mem::replace(&mut self.released, true) {
            unsafe { ResumeThread(self.thread.0) };
        }
    }
    fn wait(&mut self) {
        unsafe { WaitForSingleObject(self.process.0, INFINITE) };
    }
}
impl Drop for WindowsProcess {
    fn drop(&mut self) {
        self.release()
    }
}

pub fn launch(what: &Launch) -> Result<Box<dyn LiveProcess>, String> {
    let p = std::path::absolute(what.path).map_err(|e| e.to_string())?;
    let mut line = format!("\"{}\"", paths::text(&p));
    for part in [what.parameters, &quote_arguments(what.extra)].into_iter().filter(|s| !s.is_empty()) {
        line += &format!(" {part}")
    }
    let (mut line, dir) = (wide(line), wide(paths::parent(&p)));
    let start = STARTUPINFOW { cb: size_of::<STARTUPINFOW>() as u32, ..Default::default() };
    let mut made = PROCESS_INFORMATION::default();
    let ok = unsafe {
        let name = wide(&p);
        CreateProcessW(name.as_ptr(), line.as_mut_ptr(), null(), null(), 0, CREATE_SUSPENDED, null(), dir.as_ptr(), &start, &mut made)
    };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        let needs_admin = if code == ERROR_ELEVATION_REQUIRED { " (the patch must run with administrator rights)" } else { "" };
        return Err(message_of(code) + needs_admin);
    }
    let (process, thread) = (Handle(made.hProcess), Handle(made.hThread));
    let mut p = WindowsProcess { process, thread, pid: made.dwProcessId, base: 0, size: 0, released: false };
    p.begin()?;
    Ok(Box::new(p))
}
