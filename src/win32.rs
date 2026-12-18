#![allow(non_snake_case, non_camel_case_types, dead_code)]

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

type HANDLE = *mut c_void;
type HKEY = *mut c_void;

const INVALID_HANDLE_VALUE: HANDLE = (-1isize) as HANDLE;
const STD_OUTPUT_HANDLE: u32 = (-11i32) as u32;
const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_ELEVATION_CLASS: u32 = 20;

const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

const SW_SHOWNORMAL: i32 = 1;

const HKEY_LOCAL_MACHINE: HKEY = 0x8000_0002usize as HKEY;
const KEY_READ: u32 = 0x20019;
const KEY_WRITE: u32 = 0x20006;
const REG_DWORD: u32 = 4;
const REG_OPTION_NON_VOLATILE: u32 = 0;

const TH32CS_SNAPPROCESS: u32 = 0x0000_0002;
const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct COORD {
    X: i16,
    Y: i16,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct SMALL_RECT {
    Left: i16,
    Top: i16,
    Right: i16,
    Bottom: i16,
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct CONSOLE_SCREEN_BUFFER_INFO {
    dwSize: COORD,
    dwCursorPosition: COORD,
    wAttributes: u16,
    srWindow: SMALL_RECT,
    dwMaximumWindowSize: COORD,
}

#[repr(C)]
struct TOKEN_ELEVATION {
    TokenIsElevated: u32,
}

#[repr(C)]
struct MEMORYSTATUSEX {
    dwLength: u32,
    dwMemoryLoad: u32,
    ullTotalPhys: u64,
    ullAvailPhys: u64,
    ullTotalPageFile: u64,
    ullAvailPageFile: u64,
    ullTotalVirtual: u64,
    ullAvailVirtual: u64,
    ullAvailExtendedVirtual: u64,
}

#[repr(C)]
struct PROCESSENTRY32W {
    dwSize: u32,
    cntUsage: u32,
    th32ProcessID: u32,
    th32DefaultHeapID: usize,
    th32ModuleID: u32,
    cntThreads: u32,
    th32ParentProcessID: u32,
    pcPriClassBase: i32,
    dwFlags: u32,
    szExeFile: [u16; 260],
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct IO_COUNTERS {
    ReadOperationCount: u64,
    WriteOperationCount: u64,
    OtherOperationCount: u64,
    ReadTransferCount: u64,
    WriteTransferCount: u64,
    OtherTransferCount: u64,
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> HANDLE;
    fn GetStdHandle(nStdHandle: u32) -> HANDLE;
    fn GetConsoleMode(hConsoleHandle: HANDLE, lpMode: *mut u32) -> i32;
    fn SetConsoleMode(hConsoleHandle: HANDLE, dwMode: u32) -> i32;
    fn GetConsoleScreenBufferInfo(
        hConsoleOutput: HANDLE,
        lpConsoleScreenBufferInfo: *mut CONSOLE_SCREEN_BUFFER_INFO,
    ) -> i32;
    fn GetLargestConsoleWindowSize(hConsoleOutput: HANDLE) -> COORD;
    fn SetConsoleScreenBufferSize(hConsoleOutput: HANDLE, dwSize: COORD) -> i32;
    fn SetConsoleWindowInfo(
        hConsoleOutput: HANDLE,
        bAbsolute: i32,
        lpConsoleWindow: *const SMALL_RECT,
    ) -> i32;
    fn SetConsoleTitleW(lpConsoleTitle: *const u16) -> i32;
    fn GlobalMemoryStatusEx(lpBuffer: *mut MEMORYSTATUSEX) -> i32;
    fn GetLogicalDriveStringsW(nBufferLength: u32, lpBuffer: *mut u16) -> u32;
    fn GetDriveTypeW(lpRootPathName: *const u16) -> u32;
    fn GetVolumeInformationW(
        lpRootPathName: *const u16,
        lpVolumeNameBuffer: *mut u16,
        nVolumeNameSize: u32,
        lpVolumeSerialNumber: *mut u32,
        lpMaximumComponentLength: *mut u32,
        lpFileSystemFlags: *mut u32,
        lpFileSystemNameBuffer: *mut u16,
        nFileSystemNameSize: u32,
    ) -> i32;
    fn GetDiskFreeSpaceExW(
        lpDirectoryName: *const u16,
        lpFreeBytesAvailableToCaller: *mut u64,
        lpTotalNumberOfBytes: *mut u64,
        lpTotalNumberOfFreeBytes: *mut u64,
    ) -> i32;
    fn CloseHandle(hObject: HANDLE) -> i32;
    fn CreateToolhelp32Snapshot(dwFlags: u32, th32ProcessID: u32) -> HANDLE;
    fn Process32FirstW(hSnapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
    fn Process32NextW(hSnapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> i32;
    fn OpenProcess(dwDesiredAccess: u32, bInheritHandle: i32, dwProcessId: u32) -> HANDLE;
    fn GetProcessIoCounters(hProcess: HANDLE, lpIoCounters: *mut IO_COUNTERS) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(
        ProcessHandle: HANDLE,
        DesiredAccess: u32,
        TokenHandle: *mut HANDLE,
    ) -> i32;
    fn GetTokenInformation(
        TokenHandle: HANDLE,
        TokenInformationClass: u32,
        TokenInformation: *mut c_void,
        TokenInformationLength: u32,
        ReturnLength: *mut u32,
    ) -> i32;
    fn RegOpenKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        ulOptions: u32,
        samDesired: u32,
        phkResult: *mut HKEY,
    ) -> i32;
    fn RegCreateKeyExW(
        hKey: HKEY,
        lpSubKey: *const u16,
        Reserved: u32,
        lpClass: *const u16,
        dwOptions: u32,
        samDesired: u32,
        lpSecurityAttributes: *const c_void,
        phkResult: *mut HKEY,
        lpdwDisposition: *mut u32,
    ) -> i32;
    fn RegQueryValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        lpReserved: *mut u32,
        lpType: *mut u32,
        lpData: *mut u8,
        lpcbData: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hKey: HKEY,
        lpValueName: *const u16,
        Reserved: u32,
        dwType: u32,
        lpData: *const u8,
        cbData: u32,
    ) -> i32;
    fn RegCloseKey(hKey: HKEY) -> i32;
}

#[link(name = "shell32")]
extern "system" {
    fn ShellExecuteW(
        hwnd: HANDLE,
        lpOperation: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShowCmd: i32,
    ) -> isize;
}

fn to_wide(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn from_wide_z(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Checks if the current process is elevated via Win32 OpenProcessToken + GetTokenInformation(TokenElevation).
pub fn is_elevated() -> bool {
    unsafe {
        let mut token: HANDLE = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 || token.is_null() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
        let mut ret_len: u32 = 0;
        let ok = GetTokenInformation(
            token,
            TOKEN_ELEVATION_CLASS,
            (&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>(),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        );
        CloseHandle(token);
        ok != 0 && elevation.TokenIsElevated != 0
    }
}

/// Relaunches the current executable with UAC "runas" elevation via ShellExecuteW.
pub fn relaunch_elevated(exe_path: &Path, args: &[String]) -> Result<(), String> {
    let verb = to_wide("runas");
    let file = to_wide(&exe_path.to_string_lossy());
    let joined_args = args
        .iter()
        .map(|a| {
            if a.contains(' ') || a.contains('\t') {
                format!("\"{}\"", a.replace('"', "\\\""))
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let params = to_wide(&joined_args);
    let params_ptr = if joined_args.is_empty() {
        std::ptr::null()
    } else {
        params.as_ptr()
    };

    let rc = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            params_ptr,
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if rc > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW(runas) failed with code {rc}"))
    }
}

/// Enables ANSI Virtual Terminal Processing and optionally resizes console window to cols x lines.
pub fn setup_console(title: &str, cols: i16, lines: i16, resize: bool) -> bool {
    unsafe {
        let title_w = to_wide(title);
        SetConsoleTitleW(title_w.as_ptr());

        let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
        if h_out.is_null() || h_out == INVALID_HANDLE_VALUE {
            return false;
        }
        let mut mode: u32 = 0;
        if GetConsoleMode(h_out, &mut mode) == 0 {
            // Not an interactive console (e.g., redirected pipe).
            return false;
        }
        let _ = SetConsoleMode(h_out, mode | ENABLE_VIRTUAL_TERMINAL_PROCESSING);

        if resize {
            let mut csbi = CONSOLE_SCREEN_BUFFER_INFO::default();
            if GetConsoleScreenBufferInfo(h_out, &mut csbi) != 0 {
                let largest = GetLargestConsoleWindowSize(h_out);
                let target_w = if largest.X > 0 { cols.min(largest.X) } else { cols };
                let target_h = if largest.Y > 0 { lines.min(largest.Y) } else { lines };
                if target_w > 0 && target_h > 0 {
                    let temp_buf = COORD {
                        X: csbi.dwSize.X.max(target_w),
                        Y: csbi.dwSize.Y.max(target_h),
                    };
                    let _ = SetConsoleScreenBufferSize(h_out, temp_buf);
                    let win_rect = SMALL_RECT {
                        Left: 0,
                        Top: 0,
                        Right: target_w - 1,
                        Bottom: target_h - 1,
                    };
                    let _ = SetConsoleWindowInfo(h_out, 1, &win_rect);
                    let final_buf = COORD {
                        X: target_w,
                        Y: target_h.max(300),
                    };
                    let _ = SetConsoleScreenBufferSize(h_out, final_buf);
                }
            }
        }
        true
    }
}

/// Returns total physical RAM in bytes using GlobalMemoryStatusEx.
pub fn total_ram_bytes() -> u64 {
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            dwMemoryLoad: 0,
            ullTotalPhys: 0,
            ullAvailPhys: 0,
            ullTotalPageFile: 0,
            ullAvailPageFile: 0,
            ullTotalVirtual: 0,
            ullAvailVirtual: 0,
            ullAvailExtendedVirtual: 0,
        };
        if GlobalMemoryStatusEx(&mut mem) != 0 {
            mem.ullTotalPhys
        } else {
            0
        }
    }
}

pub fn total_ram_gb() -> f64 {
    total_ram_bytes() as f64 / (1024.0 * 1024.0 * 1024.0)
}

#[derive(Debug, Clone)]
pub struct Win32Volume {
    pub drive: String,       // e.g. "C:"
    pub letter: String,      // e.g. "C"
    pub is_removable: bool,
    pub label: String,
    pub fs: String,
    pub size_bytes: u64,
    pub free_bytes: u64,
}

/// Enumerates local Fixed and Removable logical volumes natively via Win32 APIs.
pub fn get_win32_volumes() -> Vec<Win32Volume> {
    let mut out = Vec::new();
    unsafe {
        let mut buf = vec![0u16; 512];
        let len = GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr());
        if len == 0 {
            return out;
        }
        let slice = &buf[..len.min(buf.len() as u32) as usize];
        for root in slice.split(|&c| c == 0) {
            if root.is_empty() {
                continue;
            }
            let mut root_z = root.to_vec();
            root_z.push(0);
            let dtype = GetDriveTypeW(root_z.as_ptr());
            if dtype != DRIVE_FIXED && dtype != DRIVE_REMOVABLE {
                continue;
            }
            let root_str = String::from_utf16_lossy(root);
            let letter = root_str
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_default();
            if letter.is_empty() {
                continue;
            }
            let drive = format!("{letter}:");

            let mut vol_name = [0u16; 261];
            let mut fs_name = [0u16; 64];
            let mut serial = 0u32;
            let mut max_comp = 0u32;
            let mut flags = 0u32;
            let vol_ok = GetVolumeInformationW(
                root_z.as_ptr(),
                vol_name.as_mut_ptr(),
                vol_name.len() as u32,
                &mut serial,
                &mut max_comp,
                &mut flags,
                fs_name.as_mut_ptr(),
                fs_name.len() as u32,
            );
            let label = if vol_ok != 0 {
                let s = from_wide_z(&vol_name).replace('|', " ").trim().to_string();
                if s.is_empty() { "No Label".to_string() } else { s }
            } else {
                "No Label".to_string()
            };
            let fs = if vol_ok != 0 {
                let s = from_wide_z(&fs_name).trim().to_string();
                if s.is_empty() { "RAW".to_string() } else { s }
            } else {
                "RAW".to_string()
            };

            let mut avail = 0u64;
            let mut total = 0u64;
            let mut free = 0u64;
            let space_ok = GetDiskFreeSpaceExW(
                root_z.as_ptr(),
                &mut avail,
                &mut total,
                &mut free,
            );
            if space_ok == 0 {
                // Skip unready media (e.g. empty card reader slot)
                continue;
            }

            out.push(Win32Volume {
                drive,
                letter,
                is_removable: dtype == DRIVE_REMOVABLE,
                label,
                fs,
                size_bytes: total,
                free_bytes: free,
            });
        }
    }
    out.sort_by(|a, b| a.letter.cmp(&b.letter));
    out
}

const PREFETCH_SUBKEY: &str =
    r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management\PrefetchParameters";

/// Queries HKLM\...\PrefetchParameters\EnablePrefetcher as Option<u32>.
pub fn query_enable_prefetcher() -> Option<u32> {
    unsafe {
        let subkey = to_wide(PREFETCH_SUBKEY);
        let val_name = to_wide("EnablePrefetcher");
        let mut hkey: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) != 0 {
            return None;
        }
        let mut dtype: u32 = 0;
        let mut data: u32 = 0;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let rc = RegQueryValueExW(
            hkey,
            val_name.as_ptr(),
            std::ptr::null_mut(),
            &mut dtype,
            (&mut data as *mut u32).cast::<u8>(),
            &mut size,
        );
        RegCloseKey(hkey);
        if rc == 0 && dtype == REG_DWORD {
            Some(data)
        } else {
            None
        }
    }
}

/// Sets HKLM\...\PrefetchParameters\EnablePrefetcher DWORD.
pub fn set_enable_prefetcher(val: u32) -> Result<(), String> {
    unsafe {
        let subkey = to_wide(PREFETCH_SUBKEY);
        let val_name = to_wide("EnablePrefetcher");
        let mut hkey: HKEY = std::ptr::null_mut();
        let mut disp: u32 = 0;
        let rc = RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            0,
            std::ptr::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            std::ptr::null(),
            &mut hkey,
            &mut disp,
        );
        if rc != 0 {
            return Err(format!("RegCreateKeyExW failed with error {rc}"));
        }
        let set_rc = RegSetValueExW(
            hkey,
            val_name.as_ptr(),
            0,
            REG_DWORD,
            (&val as *const u32).cast::<u8>(),
            std::mem::size_of::<u32>() as u32,
        );
        RegCloseKey(hkey);
        if set_rc == 0 {
            Ok(())
        } else {
            Err(format!("RegSetValueExW failed with error {set_rc}"))
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProcessIoSample {
    pub pid: u32,
    pub name: String,
    pub read_bytes: u64,
    pub write_bytes: u64,
}

/// Takes a native snapshot of process I/O counters via Toolhelp32 + GetProcessIoCounters.
pub fn snapshot_process_io() -> HashMap<u32, ProcessIoSample> {
    let mut map = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap.is_null() || snap == INVALID_HANDLE_VALUE {
            return map;
        }
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            cntUsage: 0,
            th32ProcessID: 0,
            th32DefaultHeapID: 0,
            th32ModuleID: 0,
            cntThreads: 0,
            th32ParentProcessID: 0,
            pcPriClassBase: 0,
            dwFlags: 0,
            szExeFile: [0u16; 260],
        };
        if Process32FirstW(snap, &mut pe) != 0 {
            loop {
                let pid = pe.th32ProcessID;
                if pid > 0 {
                    let h_proc = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if !h_proc.is_null() {
                        let mut io = IO_COUNTERS::default();
                        if GetProcessIoCounters(h_proc, &mut io) != 0 {
                            map.insert(
                                pid,
                                ProcessIoSample {
                                    pid,
                                    name: from_wide_z(&pe.szExeFile),
                                    read_bytes: io.ReadTransferCount,
                                    write_bytes: io.WriteTransferCount,
                                },
                            );
                        }
                        CloseHandle(h_proc);
                    }
                }
                if Process32NextW(snap, &mut pe) == 0 {
                    break;
                }
            }
        }
        CloseHandle(snap);
    }
    map
}
