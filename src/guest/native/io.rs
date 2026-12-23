//! OS I/O for bxos-try, compiled into the binary by MatchBox Native Fusion (native builds only).
//!
//! BoxLang's file reads block the whole program (MatchBox runs fibers on one thread), so every bridge waits on its descriptors here with
//! poll(2) instead. Handles are plain file descriptor numbers; the protocol, framing and policy stay in BoxLang (bxtry.io.Io wraps these).
//!
//! ioOpen(path)                 a virtio port (or any device) read and write, non-blocking
//! ioConnect(path)              a unix stream socket (the fake host in tests)
//! ioListen(path, mode)         a unix listener (each bridge's local control socket); ioAccept(fd) takes one client or null
//! ioSpawn(argv)                a child with piped stdin and stdout: { pid, in, out }
//! ioWait(fds, timeoutMs)       the descriptors that are ready (readable, priority event, hung up)
//! ioRead(fd, max)              binary; null when nothing is there yet; empty binary at the end of the stream
//! ioWrite(fd, data, timeoutMs) writes all of a string or binary; the byte count
//! ioFill(fd)                   reads what is there into the descriptor's buffer: bytes added, 0 at the end of the stream, -1 nothing yet
//! ioTakeLine(fd, max)          the next complete line from the buffer (without its newline), or null; throws past max bytes
//! ioTakeBytes(fd, n)           exactly n buffered bytes as binary, or null while fewer are there
//! ioTakeAll(fd)                everything buffered, as binary (a child's whole output)
//! ioMove(from, to, n, ms)      writes n buffered bytes of one descriptor to another (camera frames skip BoxLang); false while fewer
//! ioClose(fd), ioReap(pid) (exit code or null), ioKill(pid, signal)
//! camOpen(path, w, h)          a v4l2loopback output device set to NV12 w x h, subscribed to client usage events
//! camSubscribe(fd)             asks for those usage events
//! camReaders(fd)               how many apps read the camera now, from a pending event, or null
//! camBlack(fd, w, h)           writes one black NV12 frame, so apps can find the camera before the host sends any
use matchbox_vm::types::{BxNativeFunction, BxVM, BxValue};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CString;
use std::io::Error;
use std::os::raw::{c_int, c_void};
use std::time::{Duration, Instant};

const MAX_READ: usize = 1024 * 1024;

thread_local! {
    static BUFFERS: RefCell<HashMap<c_int, Vec<u8>>> = RefCell::new(HashMap::new());
}

fn arg_str(vm: &mut dyn BxVM, args: &[BxValue], i: usize, name: &str) -> Result<String, String> {
    args.get(i).map(|v| vm.to_string(*v)).ok_or_else(|| format!("{name}: argument {} is missing", i + 1))
}

fn num(vm: &mut dyn BxVM, v: BxValue) -> f64 {
    let n = v.as_number();
    if n.is_nan() { vm.to_string(v).trim().parse().unwrap_or(f64::NAN) } else { n }
}

fn arg_num(vm: &mut dyn BxVM, args: &[BxValue], i: usize, fallback: f64) -> f64 {
    match args.get(i).filter(|v| !v.is_null()) {
        Some(v) => {
            let n = num(vm, *v);
            if n.is_nan() { fallback } else { n }
        }
        None => fallback,
    }
}

fn os_error(what: &str) -> String {
    format!("{what}: {}", Error::last_os_error())
}

fn cpath(path: &str) -> Result<CString, String> {
    CString::new(path).map_err(|_| "a path holds a NUL byte".to_string())
}

fn set_nonblocking(fd: c_int) {
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
    }
}

/// Waits for one descriptor; true when the events came before the timeout (-1 waits for ever).
fn wait_one(fd: c_int, events: i16, timeout_ms: i32) -> bool {
    let mut p = libc::pollfd { fd, events, revents: 0 };
    loop {
        let r = unsafe { libc::poll(&mut p, 1, timeout_ms) };
        if r < 0 && Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        return r > 0;
    }
}

fn unix_addr(path: &str) -> Result<(libc::sockaddr_un, libc::socklen_t), String> {
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    let bytes = path.as_bytes();
    if bytes.len() >= addr.sun_path.len() {
        return Err("the socket path is too long".into());
    }
    for (i, b) in bytes.iter().enumerate() {
        addr.sun_path[i] = *b as libc::c_char;
    }
    Ok((addr, std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t))
}

pub fn io_open(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let path = cpath(&arg_str(vm, args, 0, "ioOpen")?)?;
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_NONBLOCK | libc::O_CLOEXEC | libc::O_NOCTTY) };
    if fd < 0 {
        return Err(os_error("ioOpen"));
    }
    Ok(BxValue::new_number(fd as f64))
}

pub fn io_connect(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let (addr, len) = unix_addr(&arg_str(vm, args, 0, "ioConnect")?)?;
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(os_error("ioConnect"));
    }
    if unsafe { libc::connect(fd, &addr as *const _ as *const libc::sockaddr, len) } < 0 {
        let e = os_error("ioConnect");
        unsafe { libc::close(fd) };
        return Err(e);
    }
    set_nonblocking(fd);
    Ok(BxValue::new_number(fd as f64))
}

pub fn io_listen(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let path = arg_str(vm, args, 0, "ioListen")?;
    let mode = arg_num(vm, args, 1, 0o600 as f64) as libc::mode_t;
    let (addr, len) = unix_addr(&path)?;
    let c = cpath(&path)?;
    unsafe { libc::unlink(c.as_ptr()) };
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC, 0) };
    if fd < 0 {
        return Err(os_error("ioListen"));
    }
    if unsafe { libc::bind(fd, &addr as *const _ as *const libc::sockaddr, len) } < 0 || unsafe { libc::listen(fd, 8) } < 0 {
        let e = os_error("ioListen");
        unsafe { libc::close(fd) };
        return Err(e);
    }
    unsafe { libc::chmod(c.as_ptr(), mode) };
    set_nonblocking(fd);
    Ok(BxValue::new_number(fd as f64))
}

pub fn io_accept(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let c = unsafe { libc::accept4(fd, std::ptr::null_mut(), std::ptr::null_mut(), libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK) };
    if c < 0 {
        return Ok(BxValue::new_null());
    }
    Ok(BxValue::new_number(c as f64))
}

pub fn io_spawn(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let list = args.first().ok_or("ioSpawn: argv is missing")?;
    let id = list.as_gc_id().ok_or("ioSpawn: argv must be an array")?;
    let n = vm.array_len(id);
    let mut argv: Vec<CString> = Vec::with_capacity(n);
    for i in 0..n {
        let v = vm.array_get(id, i);
        argv.push(cpath(&vm.to_string(v))?);
    }
    if argv.is_empty() {
        return Err("ioSpawn: argv is empty".into());
    }
    let mut ptrs: Vec<*const libc::c_char> = argv.iter().map(|a| a.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    let mut inp = [0 as c_int; 2];
    let mut out = [0 as c_int; 2];
    if unsafe { libc::pipe2(inp.as_mut_ptr(), libc::O_CLOEXEC) } < 0 || unsafe { libc::pipe2(out.as_mut_ptr(), libc::O_CLOEXEC) } < 0 {
        return Err(os_error("ioSpawn"));
    }
    let pid = unsafe { libc::fork() };
    if pid < 0 {
        return Err(os_error("ioSpawn"));
    }
    if pid == 0 {
        unsafe {
            libc::dup2(inp[0], 0);
            libc::dup2(out[1], 1);
            libc::setsid();
            libc::execvp(ptrs[0], ptrs.as_ptr());
            libc::_exit(127);
        }
    }
    unsafe {
        libc::close(inp[0]);
        libc::close(out[1]);
    }
    set_nonblocking(inp[1]);
    set_nonblocking(out[0]);
    let s = vm.struct_new();
    vm.struct_set(s, "pid", BxValue::new_number(pid as f64));
    vm.struct_set(s, "in", BxValue::new_number(inp[1] as f64));
    vm.struct_set(s, "out", BxValue::new_number(out[0] as f64));
    Ok(BxValue::new_ptr(s))
}

pub fn io_wait(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let list = args.first().ok_or("ioWait: fds is missing")?;
    let id = list.as_gc_id().ok_or("ioWait: fds must be an array")?;
    let timeout = arg_num(vm, args, 1, -1.0) as i32;
    let n = vm.array_len(id);
    let mut fds: Vec<libc::pollfd> = (0..n)
        .map(|i| {
            let v = vm.array_get(id, i);
            libc::pollfd { fd: num(vm, v) as c_int, events: libc::POLLIN | libc::POLLPRI, revents: 0 }
        })
        .collect();
    let r = loop {
        let r = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
        if r < 0 && Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
            continue;
        }
        break r;
    };
    if r < 0 {
        return Err(os_error("ioWait"));
    }
    let out = vm.array_new();
    for p in fds.iter().filter(|p| p.revents != 0) {
        vm.array_push(out, BxValue::new_number(p.fd as f64));
    }
    Ok(BxValue::new_ptr(out))
}

pub fn io_read(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let max = (arg_num(vm, args, 1, 65536.0) as usize).clamp(1, MAX_READ);
    let mut buf = vec![0u8; max];
    let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut c_void, max) };
    if n < 0 {
        return match Error::last_os_error().raw_os_error() {
            Some(libc::EAGAIN) | Some(libc::EINTR) => Ok(BxValue::new_null()),
            _ => Err(os_error("ioRead")),
        };
    }
    buf.truncate(n as usize);
    Ok(BxValue::new_ptr(vm.bytes_new(buf)))
}

pub fn io_write(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let data = args.get(1).ok_or("ioWrite: data is missing")?;
    let bytes = vm.to_bytes(*data).unwrap_or_else(|_| vm.to_string(*data).into_bytes());
    let timeout = arg_num(vm, args, 2, 5000.0) as u64;
    let until = Instant::now() + Duration::from_millis(timeout);
    let mut done = 0usize;
    while done < bytes.len() {
        let n = unsafe { libc::write(fd, bytes[done..].as_ptr() as *const c_void, bytes.len() - done) };
        if n > 0 {
            done += n as usize;
            continue;
        }
        let code = Error::last_os_error().raw_os_error();
        if n < 0 && code != Some(libc::EAGAIN) && code != Some(libc::EINTR) {
            return Err(format!("ioWrite: {} (after {done} bytes)", Error::last_os_error()));
        }
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        if left <= 0 || !wait_one(fd, libc::POLLOUT, left) {
            return Err(format!("ioWrite: timed out after {done} of {} bytes", bytes.len()));
        }
    }
    Ok(BxValue::new_number(done as f64))
}

pub fn io_fill(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let mut buf = vec![0u8; 65536];
    let mut total: isize = 0;
    loop {
        let n = unsafe { libc::read(fd, buf.as_mut_ptr() as *mut c_void, buf.len()) };
        if n > 0 {
            BUFFERS.with(|b| b.borrow_mut().entry(fd).or_default().extend_from_slice(&buf[..n as usize]));
            total += n;
            if (n as usize) < buf.len() {
                break;
            }
            continue;
        }
        if n == 0 {
            return Ok(BxValue::new_number(if total > 0 { total as f64 } else { 0.0 }));
        }
        match Error::last_os_error().raw_os_error() {
            Some(libc::EINTR) => continue,
            Some(libc::EAGAIN) => break,
            _ => return Err(os_error("ioFill")),
        }
    }
    Ok(BxValue::new_number(if total > 0 { total as f64 } else { -1.0 }))
}

pub fn io_take_line(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let max = arg_num(vm, args, 1, MAX_READ as f64) as usize;
    let line = BUFFERS.with(|b| -> Result<Option<Vec<u8>>, String> {
        let mut map = b.borrow_mut();
        let buf = map.entry(fd).or_default();
        match buf.iter().position(|c| *c == b'\n') {
            Some(i) if i <= max => {
                let mut l: Vec<u8> = buf.drain(..=i).collect();
                l.pop();
                if l.last() == Some(&b'\r') {
                    l.pop();
                }
                Ok(Some(l))
            }
            Some(i) => {
                buf.drain(..=i);
                Err(format!("ioTakeLine: a line of {i} bytes is longer than {max}"))
            }
            None if buf.len() > max => {
                buf.clear();
                Err(format!("ioTakeLine: more than {max} bytes without a newline"))
            }
            None => Ok(None),
        }
    })?;
    Ok(match line {
        Some(l) => BxValue::new_ptr(vm.string_new(String::from_utf8_lossy(&l).into_owned())),
        None => BxValue::new_null(),
    })
}

pub fn io_take_bytes(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let n = arg_num(vm, args, 1, 0.0) as usize;
    let got = BUFFERS.with(|b| {
        let mut map = b.borrow_mut();
        let buf = map.entry(fd).or_default();
        if buf.len() < n { None } else { Some(buf.drain(..n).collect::<Vec<u8>>()) }
    });
    Ok(match got {
        Some(bytes) => BxValue::new_ptr(vm.bytes_new(bytes)),
        None => BxValue::new_null(),
    })
}

pub fn io_take_all(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let all = BUFFERS.with(|b| b.borrow_mut().remove(&fd).unwrap_or_default());
    Ok(BxValue::new_ptr(vm.bytes_new(all)))
}

pub fn io_move(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let from = arg_num(vm, args, 0, -1.0) as c_int;
    let to = arg_num(vm, args, 1, -1.0) as c_int;
    let n = arg_num(vm, args, 2, 0.0) as usize;
    let timeout = arg_num(vm, args, 3, 2000.0) as u64;
    let bytes = BUFFERS.with(|b| {
        let mut map = b.borrow_mut();
        let buf = map.entry(from).or_default();
        if buf.len() < n { None } else { Some(buf.drain(..n).collect::<Vec<u8>>()) }
    });
    let Some(bytes) = bytes else { return Ok(BxValue::new_bool(false)) };
    let until = Instant::now() + Duration::from_millis(timeout);
    let mut done = 0usize;
    while done < bytes.len() {
        let w = unsafe { libc::write(to, bytes[done..].as_ptr() as *const c_void, bytes.len() - done) };
        if w > 0 {
            done += w as usize;
            continue;
        }
        let left = until.saturating_duration_since(Instant::now()).as_millis() as i32;
        if left <= 0 || !wait_one(to, libc::POLLOUT, left) {
            return Err(format!("ioMove: wrote {done} of {} bytes", bytes.len()));
        }
    }
    Ok(BxValue::new_bool(true))
}

pub fn io_close(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    BUFFERS.with(|b| b.borrow_mut().remove(&fd));
    if fd >= 0 {
        unsafe { libc::close(fd) };
    }
    Ok(BxValue::new_null())
}

pub fn io_reap(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let pid = arg_num(vm, args, 0, -1.0) as libc::pid_t;
    let mut status: c_int = 0;
    let r = unsafe { libc::waitpid(pid, &mut status, libc::WNOHANG) };
    if r == 0 {
        return Ok(BxValue::new_null());
    }
    if r < 0 {
        return Ok(BxValue::new_number(-1.0));
    }
    let code = if libc::WIFEXITED(status) { libc::WEXITSTATUS(status) } else { 128 + libc::WTERMSIG(status) };
    Ok(BxValue::new_number(code as f64))
}

pub fn io_kill(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let pid = arg_num(vm, args, 0, -1.0) as libc::pid_t;
    let sig = arg_num(vm, args, 1, libc::SIGTERM as f64) as c_int;
    if pid > 0 {
        unsafe { libc::kill(pid, sig) };
    }
    Ok(BxValue::new_null())
}

// ---- v4l2loopback (the camera bridge) ----

const fn ioc(dir: u64, nr: u64, size: u64) -> u64 {
    (dir << 30) | (size << 16) | ((b'V' as u64) << 8) | nr
}
const V4L2_BUF_TYPE_VIDEO_OUTPUT: u32 = 2;
const V4L2_FIELD_NONE: u32 = 1;
const V4L2_EVENT_PRI_CLIENT_USAGE: u32 = 0x0800_0000 + 0x08E0_0000 + 1;
const V4L2_EVENT_SUB_FL_SEND_INITIAL: u32 = 1;

#[repr(C)]
#[derive(Clone, Copy)]
struct PixFormat {
    width: u32,
    height: u32,
    pixelformat: u32,
    field: u32,
    bytesperline: u32,
    sizeimage: u32,
    colorspace: u32,
    private: u32,
    flags: u32,
    ycbcr_enc: u32,
    quantization: u32,
    xfer_func: u32,
}
#[repr(C)]
union FormatUnion {
    pix: PixFormat,
    raw: [u8; 200],
    _align: u64,
}
#[repr(C)]
struct Format {
    kind: u32,
    fmt: FormatUnion,
}
#[repr(C)]
struct EventSubscription {
    kind: u32,
    id: u32,
    flags: u32,
    reserved: [u32; 5],
}
#[repr(C)]
union EventData {
    raw: [u8; 64],
    _align: i64,
}
#[repr(C)]
struct Event {
    kind: u32,
    data: EventData,
    pending: u32,
    sequence: u32,
    timestamp: libc::timespec,
    id: u32,
    reserved: [u32; 8],
}

pub fn cam_open(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let path = cpath(&arg_str(vm, args, 0, "camOpen")?)?;
    let width = arg_num(vm, args, 1, 1280.0) as u32;
    let height = arg_num(vm, args, 2, 720.0) as u32;
    let fd = unsafe { libc::open(path.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC | libc::O_NONBLOCK) };
    if fd < 0 {
        return Err(os_error("camOpen"));
    }
    let nv12 = u32::from_le_bytes(*b"NV12");
    let mut f = Format {
        kind: V4L2_BUF_TYPE_VIDEO_OUTPUT,
        fmt: FormatUnion { raw: [0; 200] },
    };
    f.fmt.pix = PixFormat {
        width,
        height,
        pixelformat: nv12,
        field: V4L2_FIELD_NONE,
        bytesperline: width,
        sizeimage: width * height * 3 / 2,
        colorspace: 0,
        private: 0,
        flags: 0,
        ycbcr_enc: 0,
        quantization: 0,
        xfer_func: 0,
    };
    let s_fmt = ioc(3, 5, std::mem::size_of::<Format>() as u64);
    if unsafe { libc::ioctl(fd, s_fmt as _, &mut f) } < 0 {
        let e = os_error("camOpen: the loopback camera refused the NV12 format");
        unsafe { libc::close(fd) };
        return Err(e);
    }
    let got = unsafe { f.fmt.pix };
    if got.width != width || got.height != height || got.pixelformat != nv12 {
        unsafe { libc::close(fd) };
        return Err("camOpen: the loopback camera changed the format".into());
    }
    Ok(BxValue::new_number(fd as f64))
}

pub fn cam_subscribe(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let mut sub = EventSubscription { kind: V4L2_EVENT_PRI_CLIENT_USAGE, id: 0, flags: V4L2_EVENT_SUB_FL_SEND_INITIAL, reserved: [0; 5] };
    let req = ioc(1, 90, std::mem::size_of::<EventSubscription>() as u64);
    if unsafe { libc::ioctl(fd, req as _, &mut sub) } < 0 {
        return Err(os_error("camSubscribe"));
    }
    Ok(BxValue::new_null())
}

pub fn cam_readers(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let mut ev: Event = unsafe { std::mem::zeroed() };
    let req = ioc(2, 89, std::mem::size_of::<Event>() as u64);
    if unsafe { libc::ioctl(fd, req as _, &mut ev) } < 0 {
        return Ok(BxValue::new_null());
    }
    if ev.kind != V4L2_EVENT_PRI_CLIENT_USAGE {
        return Ok(BxValue::new_null());
    }
    let raw = unsafe { ev.data.raw };
    let count = u32::from_ne_bytes([raw[0], raw[1], raw[2], raw[3]]);
    Ok(BxValue::new_number(count as f64))
}

pub fn cam_black(vm: &mut dyn BxVM, args: &[BxValue]) -> Result<BxValue, String> {
    let fd = arg_num(vm, args, 0, -1.0) as c_int;
    let w = arg_num(vm, args, 1, 1280.0) as usize;
    let h = arg_num(vm, args, 2, 720.0) as usize;
    let mut frame = vec![16u8; w * h];
    frame.resize(w * h * 3 / 2, 128);
    let n = unsafe { libc::write(fd, frame.as_ptr() as *const c_void, frame.len()) };
    if n < 0 {
        return Err(os_error("camBlack"));
    }
    Ok(BxValue::new_null())
}

pub fn register_bifs() -> HashMap<String, BxNativeFunction> {
    let mut m: HashMap<String, BxNativeFunction> = HashMap::new();
    m.insert("ioOpen".into(), io_open);
    m.insert("ioConnect".into(), io_connect);
    m.insert("ioListen".into(), io_listen);
    m.insert("ioAccept".into(), io_accept);
    m.insert("ioSpawn".into(), io_spawn);
    m.insert("ioWait".into(), io_wait);
    m.insert("ioRead".into(), io_read);
    m.insert("ioWrite".into(), io_write);
    m.insert("ioFill".into(), io_fill);
    m.insert("ioTakeLine".into(), io_take_line);
    m.insert("ioTakeBytes".into(), io_take_bytes);
    m.insert("ioTakeAll".into(), io_take_all);
    m.insert("ioMove".into(), io_move);
    m.insert("ioClose".into(), io_close);
    m.insert("ioReap".into(), io_reap);
    m.insert("ioKill".into(), io_kill);
    m.insert("camOpen".into(), cam_open);
    m.insert("camSubscribe".into(), cam_subscribe);
    m.insert("camReaders".into(), cam_readers);
    m.insert("camBlack".into(), cam_black);
    m
}
