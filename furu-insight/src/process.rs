use std::io::{self, Error, ErrorKind};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
    System::{
        Diagnostics::{Debug::ReadProcessMemory, ToolHelp::*},
        Threading::{
            OpenProcess, WaitForSingleObject, PROCESS_QUERY_LIMITED_INFORMATION,
            PROCESS_SYNCHRONIZE, PROCESS_VM_READ,
        },
    },
};

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}

fn snapshot(flags: u32, pid: u32) -> io::Result<Handle> {
    let handle = unsafe { CreateToolhelp32Snapshot(flags, pid) };
    if handle == INVALID_HANDLE_VALUE {
        return Err(Error::last_os_error());
    }
    Ok(Handle(handle))
}

fn name(data: &[u16]) -> String {
    let end = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    String::from_utf16_lossy(&data[..end])
}

fn game_pid() -> io::Result<u32> {
    let list = snapshot(TH32CS_SNAPPROCESS, 0)?;
    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
    let mut found = unsafe { Process32FirstW(list.0, &mut entry) };
    while found != 0 {
        if name(&entry.szExeFile).eq_ignore_ascii_case("furuyoni_digital.exe") {
            return Ok(entry.th32ProcessID);
        }
        found = unsafe { Process32NextW(list.0, &mut entry) };
    }
    Err(Error::new(
        ErrorKind::NotFound,
        "후루요니 디지털을 실행해 주세요.",
    ))
}

pub struct Process {
    handle: Handle,
    pub pid: u32,
    pub base: usize,
    pub path: PathBuf,
}

impl Process {
    pub fn open() -> io::Result<Self> {
        let pid = game_pid()?;
        let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ | PROCESS_SYNCHRONIZE;
        let handle = unsafe { OpenProcess(rights, 0, pid) };
        if handle.is_null() {
            return Err(Error::last_os_error());
        }
        let handle = Handle(handle);
        let list = snapshot(TH32CS_SNAPMODULE, pid)?;
        let mut entry: MODULEENTRY32W = unsafe { zeroed() };
        entry.dwSize = size_of::<MODULEENTRY32W>() as u32;
        let mut found = unsafe { Module32FirstW(list.0, &mut entry) };
        while found != 0 {
            if name(&entry.szModule).eq_ignore_ascii_case("GameAssembly.dll") {
                return Ok(Self {
                    handle,
                    pid,
                    base: entry.modBaseAddr as usize,
                    path: name(&entry.szExePath).into(),
                });
            }
            found = unsafe { Module32NextW(list.0, &mut entry) };
        }
        Err(Error::new(
            ErrorKind::NotFound,
            "GameAssembly.dll을 찾지 못했습니다.",
        ))
    }

    pub fn exited(&self) -> bool {
        unsafe { WaitForSingleObject(self.handle.0, 0) == 0 }
    }

    pub fn read<const N: usize>(&self, address: usize) -> io::Result<[u8; N]> {
        let mut data = [0u8; N];
        let mut count = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle.0,
                address as _,
                data.as_mut_ptr().cast(),
                N,
                &mut count,
            )
        };
        if ok == 0 {
            return Err(Error::last_os_error());
        }
        if count != N {
            return Err(ErrorKind::UnexpectedEof.into());
        }
        Ok(data)
    }

    pub fn pointer(&self, address: usize) -> io::Result<usize> {
        Ok(usize::from_le_bytes(self.read(address)?))
    }
}
