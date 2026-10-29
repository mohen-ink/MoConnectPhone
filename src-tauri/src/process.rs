pub fn spawn(command: &mut tokio::process::Command) -> std::io::Result<tokio::process::Child> {
    command.spawn()
}

#[cfg(windows)]
pub fn request_close(pid: u32) -> std::io::Result<bool> {
    use std::ffi::c_void;
    type Window = *mut c_void;
    struct Request { pid: u32, sent: bool }
    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(callback: Option<unsafe extern "system" fn(Window, isize) -> i32>, parameter: isize) -> i32;
        fn GetWindowThreadProcessId(window: Window, pid: *mut u32) -> u32;
        fn PostMessageW(window: Window, message: u32, wparam: usize, lparam: isize) -> i32;
    }
    unsafe extern "system" fn close_window(window: Window, parameter: isize) -> i32 {
        let request = &mut *(parameter as *mut Request);
        let mut owner = 0;
        GetWindowThreadProcessId(window, &mut owner);
        if owner == request.pid && PostMessageW(window, 0x0010, 0, 0) != 0 { request.sent = true; }
        1
    }
    let mut request = Request { pid, sent: false };
    if unsafe { EnumWindows(Some(close_window), (&mut request as *mut Request) as isize) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(request.sent)
}

#[cfg(not(windows))]
pub fn request_close(pid: u32) -> std::io::Result<bool> {
    extern "C" { fn kill(pid: i32, signal: i32) -> i32; }
    if unsafe { kill(pid as i32, 2) } == 0 { Ok(true) } else { Err(std::io::Error::last_os_error()) }
}
