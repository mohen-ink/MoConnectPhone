use crate::model::MdnsService;
use std::{
    ffi::{c_char, c_void, CStr, CString},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    ptr,
    time::{Duration, Instant},
};

type DNSServiceRef = *mut c_void;
type DNSServiceFlags = u32;
type DNSServiceErrorType = i32;
type DNSServiceProtocol = u32;

const K_MORE_COMING: DNSServiceFlags = 0x1;
const K_ADD: DNSServiceFlags = 0x2;
const K_PROTOCOL_IPV4: DNSServiceProtocol = 0x01;
const K_PROTOCOL_IPV6: DNSServiceProtocol = 0x02;
const POLLIN: i16 = 0x0001;
const AF_INET: u8 = 2;
const AF_INET6: u8 = 30;

#[repr(C)]
struct PollFd {
    fd: i32,
    events: i16,
    revents: i16,
}

type BrowseReply = unsafe extern "C" fn(
    sd_ref: DNSServiceRef,
    flags: DNSServiceFlags,
    interface_index: u32,
    error_code: DNSServiceErrorType,
    service_name: *const c_char,
    regtype: *const c_char,
    reply_domain: *const c_char,
    context: *mut c_void,
);

type ResolveReply = unsafe extern "C" fn(
    sd_ref: DNSServiceRef,
    flags: DNSServiceFlags,
    interface_index: u32,
    error_code: DNSServiceErrorType,
    fullname: *const c_char,
    hosttarget: *const c_char,
    port: u16,
    txt_len: u16,
    txt_record: *const u8,
    context: *mut c_void,
);

type AddrInfoReply = unsafe extern "C" fn(
    sd_ref: DNSServiceRef,
    flags: DNSServiceFlags,
    interface_index: u32,
    error_code: DNSServiceErrorType,
    hostname: *const c_char,
    address: *const u8,
    ttl: u32,
    context: *mut c_void,
);

extern "C" {
    fn DNSServiceBrowse(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface_index: u32,
        regtype: *const c_char,
        domain: *const c_char,
        callback: BrowseReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;

    fn DNSServiceResolve(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface_index: u32,
        name: *const c_char,
        regtype: *const c_char,
        domain: *const c_char,
        callback: ResolveReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;

    fn DNSServiceGetAddrInfo(
        sd_ref: *mut DNSServiceRef,
        flags: DNSServiceFlags,
        interface_index: u32,
        protocol: DNSServiceProtocol,
        hostname: *const c_char,
        callback: AddrInfoReply,
        context: *mut c_void,
    ) -> DNSServiceErrorType;

    fn DNSServiceRefSockFD(sd_ref: DNSServiceRef) -> i32;
    fn DNSServiceProcessResult(sd_ref: DNSServiceRef) -> DNSServiceErrorType;
    fn DNSServiceRefDeallocate(sd_ref: DNSServiceRef);
    fn poll(fds: *mut PollFd, nfds: u32, timeout: i32) -> i32;
}

struct Guard(DNSServiceRef);
impl Drop for Guard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { DNSServiceRefDeallocate(self.0) };
        }
    }
}

fn pump(sd_ref: DNSServiceRef, deadline: Instant, mut done: impl FnMut() -> bool) {
    let fd = unsafe { DNSServiceRefSockFD(sd_ref) };
    if fd < 0 {
        return;
    }
    while !done() {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let wait_ms = (deadline - now).as_millis().min(100) as i32;
        let mut pfd = PollFd { fd, events: POLLIN, revents: 0 };
        let ready = unsafe { poll(&mut pfd, 1, wait_ms) };
        if ready < 0 {
            break;
        }
        if ready == 0 {
            continue;
        }
        if (pfd.revents & POLLIN) != 0 {
            if unsafe { DNSServiceProcessResult(sd_ref) } != 0 {
                break;
            }
        } else {
            break;
        }
    }
}

struct BrowseEntry {
    name: String,
    regtype: String,
    domain: String,
    iface: u32,
}

struct BrowseState {
    entries: Vec<BrowseEntry>,
    settled_at: Option<Instant>,
}

unsafe extern "C" fn on_browse(
    _sd_ref: DNSServiceRef,
    flags: DNSServiceFlags,
    interface_index: u32,
    error_code: DNSServiceErrorType,
    service_name: *const c_char,
    regtype: *const c_char,
    reply_domain: *const c_char,
    context: *mut c_void,
) {
    if error_code != 0 || service_name.is_null() || regtype.is_null() || reply_domain.is_null() {
        return;
    }
    let state = &mut *(context as *mut BrowseState);
    if (flags & K_ADD) != 0 {
        let name = CStr::from_ptr(service_name).to_string_lossy().into_owned();
        let regtype = CStr::from_ptr(regtype).to_string_lossy().into_owned();
        let domain = CStr::from_ptr(reply_domain).to_string_lossy().into_owned();
        if !state.entries.iter().any(|e| e.name == name && e.regtype == regtype && e.iface == interface_index) {
            state.entries.push(BrowseEntry { name, regtype, domain, iface: interface_index });
        }
    }
    if (flags & K_MORE_COMING) == 0 && !state.entries.is_empty() {
        state.settled_at = Some(Instant::now() + Duration::from_millis(80));
    }
}

fn browse(regtype: &str, timeout: Duration) -> Vec<BrowseEntry> {
    let Ok(c_regtype) = CString::new(regtype) else { return Vec::new() };
    let mut state = BrowseState { entries: Vec::new(), settled_at: None };
    let mut sd_ref: DNSServiceRef = ptr::null_mut();
    let err = unsafe {
        DNSServiceBrowse(
            &mut sd_ref,
            0,
            0,
            c_regtype.as_ptr(),
            ptr::null(),
            on_browse,
            (&mut state as *mut BrowseState).cast(),
        )
    };
    if err != 0 || sd_ref.is_null() {
        return Vec::new();
    }
    let _guard = Guard(sd_ref);
    let deadline = Instant::now() + timeout;
    pump(sd_ref, deadline, || state.settled_at.is_some_and(|t| Instant::now() >= t));
    state.entries
}

struct ResolveState {
    target: Option<(String, u16, u32)>,
}

unsafe extern "C" fn on_resolve(
    _sd_ref: DNSServiceRef,
    _flags: DNSServiceFlags,
    interface_index: u32,
    error_code: DNSServiceErrorType,
    _fullname: *const c_char,
    hosttarget: *const c_char,
    port: u16,
    _txt_len: u16,
    _txt_record: *const u8,
    context: *mut c_void,
) {
    if error_code != 0 || hosttarget.is_null() {
        return;
    }
    let state = &mut *(context as *mut ResolveState);
    if state.target.is_none() {
        let host = CStr::from_ptr(hosttarget).to_string_lossy().into_owned();
        state.target = Some((host, u16::from_be(port), interface_index));
    }
}

fn resolve(entry: &BrowseEntry, timeout: Duration) -> Option<(String, u16, u32)> {
    let c_name = CString::new(entry.name.as_str()).ok()?;
    let c_regtype = CString::new(entry.regtype.as_str()).ok()?;
    let c_domain = CString::new(entry.domain.as_str()).ok()?;
    let mut state = ResolveState { target: None };
    let mut sd_ref: DNSServiceRef = ptr::null_mut();
    let err = unsafe {
        DNSServiceResolve(
            &mut sd_ref,
            0,
            entry.iface,
            c_name.as_ptr(),
            c_regtype.as_ptr(),
            c_domain.as_ptr(),
            on_resolve,
            (&mut state as *mut ResolveState).cast(),
        )
    };
    if err != 0 || sd_ref.is_null() {
        return None;
    }
    let _guard = Guard(sd_ref);
    pump(sd_ref, Instant::now() + timeout, || state.target.is_some());
    state.target
}

struct AddrState {
    ipv4: Option<Ipv4Addr>,
    ipv6: Option<Ipv6Addr>,
    done: bool,
}

unsafe extern "C" fn on_addr(
    _sd_ref: DNSServiceRef,
    flags: DNSServiceFlags,
    _interface_index: u32,
    error_code: DNSServiceErrorType,
    _hostname: *const c_char,
    address: *const u8,
    _ttl: u32,
    context: *mut c_void,
) {
    if error_code != 0 || address.is_null() {
        return;
    }
    let state = &mut *(context as *mut AddrState);
    if (flags & K_ADD) != 0 {
        let sa_len = *address as usize;
        let sa_family = *address.add(1);
        if sa_family == AF_INET && sa_len >= 8 {
            let octets = std::slice::from_raw_parts(address.add(4), 4);
            let ip = Ipv4Addr::new(octets[0], octets[1], octets[2], octets[3]);
            if !ip.is_unspecified() && !ip.is_loopback() {
                state.ipv4 = Some(ip);
            }
        } else if sa_family == AF_INET6 && sa_len >= 24 {
            let mut octets = [0u8; 16];
            octets.copy_from_slice(std::slice::from_raw_parts(address.add(8), 16));
            let ip = Ipv6Addr::from(octets);
            if !ip.is_unspecified() && !ip.is_loopback() && (ip.segments()[0] & 0xffc0) != 0xfe80 {
                state.ipv6 = Some(ip);
            }
        }
    }
    if state.ipv4.is_some() || ((flags & K_MORE_COMING) == 0 && state.ipv6.is_some()) {
        state.done = true;
    }
}

fn resolve_ip(hostname: &str, iface: u32, timeout: Duration) -> Option<IpAddr> {
    let c_host = CString::new(hostname).ok()?;
    let mut state = AddrState { ipv4: None, ipv6: None, done: false };
    let mut sd_ref: DNSServiceRef = ptr::null_mut();
    let err = unsafe {
        DNSServiceGetAddrInfo(
            &mut sd_ref,
            0,
            iface,
            K_PROTOCOL_IPV4 | K_PROTOCOL_IPV6,
            c_host.as_ptr(),
            on_addr,
            (&mut state as *mut AddrState).cast(),
        )
    };
    if err != 0 || sd_ref.is_null() {
        return None;
    }
    let _guard = Guard(sd_ref);
    pump(sd_ref, Instant::now() + timeout, || state.done);
    state.ipv4.map(IpAddr::V4).or_else(|| state.ipv6.map(IpAddr::V6))
}

pub fn discover_all() -> Vec<MdnsService> {
    let types = ["_adb-tls-pairing._tcp", "_adb-tls-connect._tcp", "_adb._tcp"];
    let entries: Vec<BrowseEntry> = std::thread::scope(|s| {
        let handles: Vec<_> = types
            .into_iter()
            .map(|t| s.spawn(move || browse(t, Duration::from_millis(450))))
            .collect();
        handles.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
    });
    let mut services = Vec::new();
    for entry in entries {
        let Some((host, port, iface)) = resolve(&entry, Duration::from_millis(600)) else { continue };
        let Some(ip) = resolve_ip(&host, iface, Duration::from_millis(600)) else { continue };
        let kind = entry.regtype.trim_end_matches('.').to_string();
        let address = SocketAddr::new(ip, port).to_string();
        if !services.iter().any(|s: &MdnsService| s.name == entry.name && s.kind == kind && s.address == address) {
            services.push(MdnsService { name: entry.name, kind, address });
        }
    }
    services
}
