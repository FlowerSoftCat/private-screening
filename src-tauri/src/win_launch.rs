//! Windows: 以桌面 shell 用户的普通权限启动外部程序（浏览器）。
//!
//! 客户端如果被以管理员权限启动，直接 spawn 浏览器会让浏览器继承提升权限，
//! 与已运行的普通 Edge/Chrome 实例冲突，出现 Edge 的「现有实例正在以提升的权限运行」。
//! 这里复制 explorer.exe 的 shell 令牌（中等完整性），再用 CreateProcessWithTokenW
//! 启动目标程序，让浏览器回到普通权限。

#![cfg(target_os = "windows")]

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::ptr;

type Handle = *mut c_void;

const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
const TOKEN_ASSIGN_PRIMARY: u32 = 0x0001;
const TOKEN_DUPLICATE: u32 = 0x0002;
const TOKEN_QUERY: u32 = 0x0008;
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const SECURITY_IMPERSONATION: i32 = 2;
const TOKEN_PRIMARY: i32 = 1;
const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
const STARTF_USESHOWWINDOW: u32 = 0x0000_0001;
const SW_SHOWNORMAL: u16 = 1;

#[repr(C)]
struct StartupInfoW {
    cb: u32,
    lp_reserved: *mut u16,
    lp_desktop: *mut u16,
    lp_title: *mut u16,
    dw_x: u32,
    dw_y: u32,
    dw_x_size: u32,
    dw_y_size: u32,
    dw_x_count_chars: u32,
    dw_y_count_chars: u32,
    dw_fill_attribute: u32,
    dw_flags: u32,
    w_show_window: u16,
    cb_reserved2: u16,
    lp_reserved2: *mut u8,
    h_std_input: Handle,
    h_std_output: Handle,
    h_std_error: Handle,
}

#[repr(C)]
struct ProcessInformation {
    h_process: Handle,
    h_thread: Handle,
    dw_process_id: u32,
    dw_thread_id: u32,
}

#[link(name = "user32")]
extern "system" {
    fn GetShellWindow() -> Handle;
    fn GetWindowThreadProcessId(hwnd: Handle, pid: *mut u32) -> u32;
}

#[link(name = "kernel32")]
extern "system" {
    fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn OpenProcessToken(process: Handle, access: u32, token: *mut Handle) -> i32;
    fn DuplicateTokenEx(
        existing: Handle,
        access: u32,
        attrs: *mut c_void,
        impersonation_level: i32,
        token_type: i32,
        out: *mut Handle,
    ) -> i32;
    fn CreateProcessWithTokenW(
        token: Handle,
        logon_flags: u32,
        application: *const u16,
        command_line: *mut u16,
        creation_flags: u32,
        environment: *mut c_void,
        current_directory: *const u16,
        startup_info: *const StartupInfoW,
        process_info: *mut ProcessInformation,
    ) -> i32;
}

fn wide(value: &str) -> Vec<u16> {
    std::ffi::OsStr::new(value).encode_wide().chain(std::iter::once(0)).collect()
}

/// 用 explorer 的 shell 令牌执行一条完整命令行；成功创建进程返回 true。
/// 先带 CREATE_BREAKAWAY_FROM_JOB，失败再去掉该标志重试（某些宿主会给子进程挂 Job）。
fn create_with_shell_token(command: &str) -> bool {
    unsafe {
        let shell = GetShellWindow();
        if shell.is_null() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(shell, &mut pid);
        if pid == 0 {
            return false;
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return false;
        }
        let mut token: Handle = ptr::null_mut();
        let ok = OpenProcessToken(process, TOKEN_DUPLICATE | TOKEN_ASSIGN_PRIMARY | TOKEN_QUERY, &mut token);
        CloseHandle(process);
        if ok == 0 || token.is_null() {
            return false;
        }
        let mut primary: Handle = ptr::null_mut();
        let dup = DuplicateTokenEx(
            token,
            MAXIMUM_ALLOWED,
            ptr::null_mut(),
            SECURITY_IMPERSONATION,
            TOKEN_PRIMARY,
            &mut primary,
        );
        CloseHandle(token);
        if dup == 0 || primary.is_null() {
            return false;
        }

        let mut cmd_wide = wide(command);
        let desktop = wide("WinSta0\\Default");
        let mut si: StartupInfoW = std::mem::zeroed();
        si.cb = std::mem::size_of::<StartupInfoW>() as u32;
        si.lp_desktop = desktop.as_ptr() as *mut u16;
        si.dw_flags = STARTF_USESHOWWINDOW;
        si.w_show_window = SW_SHOWNORMAL;

        let mut spawn = |flags: u32| -> bool {
            let mut pi: ProcessInformation = std::mem::zeroed();
            let created = CreateProcessWithTokenW(
                primary,
                0,
                ptr::null(),
                cmd_wide.as_mut_ptr(),
                flags,
                ptr::null_mut(),
                ptr::null(),
                &si,
                &mut pi,
            );
            if created == 0 {
                return false;
            }
            if !pi.h_process.is_null() {
                CloseHandle(pi.h_process);
            }
            if !pi.h_thread.is_null() {
                CloseHandle(pi.h_thread);
            }
            true
        };

        let created = spawn(CREATE_UNICODE_ENVIRONMENT | CREATE_BREAKAWAY_FROM_JOB)
            || spawn(CREATE_UNICODE_ENVIRONMENT);
        CloseHandle(primary);
        created
    }
}

/// 用 explorer 的 shell 令牌启动 exe；参数按 Windows 规则自动加引号。
pub fn launch_detached(exe: &str, args: &[&str]) -> bool {
    if exe.contains('"') || args.iter().any(|a| a.contains('"')) {
        return false;
    }
    let mut command = format!("\"{exe}\"");
    for arg in args {
        command.push(' ');
        command.push('"');
        command.push_str(arg);
        command.push('"');
    }
    create_with_shell_token(&command)
}

/// 原样追加参数（调用方负责引号）。explorer 的 `/select,"路径"` 必须用这种形式：
/// 自动加引号会变成 `"/select,D:/Project Collection\..."`，Explorer 解析不出来就什么也不做。
pub fn launch_detached_raw(exe: &str, raw_args: &str) -> bool {
    if exe.contains('"') {
        return false;
    }
    create_with_shell_token(&format!("\"{exe}\" {raw_args}"))
}
