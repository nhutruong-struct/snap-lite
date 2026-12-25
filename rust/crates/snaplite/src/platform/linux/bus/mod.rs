//! The bus on which the programs of a desktop talk to each other: the icon beside the clock, notifications, dialogs for files and
//! pictures of the screen all go over it. SnapLite needs little of D-Bus, so it speaks it itself.

pub mod value;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::rc::Rc;
use std::time::{Duration, Instant};

use value::{Reader, Value, Writer};

const CALL: u8 = 1;
const RETURN: u8 = 2;
const ERROR: u8 = 3;
const SIGNAL: u8 = 4;
const NO_REPLY_EXPECTED: u8 = 1;

/// The bus itself.
pub const BUS: &str = "org.freedesktop.DBus";
pub const BUS_PATH: &str = "/org/freedesktop/DBus";
/// The window manager of KDE.
pub const KWIN: &str = "org.kde.KWin";
/// How long programs have to answer. Those that ask the user something answer at once and tell the result later.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Debug, Default)]
pub struct Message {
    kind: u8,
    flags: u8,
    serial: u32,
    reply_to: u32,
    pub path: String,
    pub interface: String,
    pub member: String,
    pub sender: String,
    destination: String,
    error: String,
    signature: String,
    pub body: Vec<Value>,
    pub files: Vec<OwnedFd>,
}

impl Message {
    /// What an error says.
    fn why(&self) -> String {
        format!("{} {}", self.error, self.body.first().and_then(Value::text).unwrap_or_default())
    }
}

struct Connection {
    stream: UnixStream,
    received: Vec<u8>,
    files: VecDeque<OwnedFd>,
    waiting: VecDeque<Message>,
    serial: u32,
    /// What the bus calls this program.
    name: String,
}

type SignalHandler = Rc<dyn Fn(&Message)>;
/// Returns the answer to a call, or `None` when there is no such method.
type CallHandler = Rc<dyn Fn(&Message) -> Option<Vec<Value>>>;
type AnswerHandler = Box<dyn FnOnce(Result<Vec<Value>, String>)>;

struct Listener {
    id: u64,
    path: String,
    interface: String,
    member: String,
    handler: SignalHandler,
}

thread_local! {
    static CONNECTION: RefCell<Option<Connection>> = const { RefCell::new(None) };
    static LISTENERS: RefCell<Vec<Listener>> = const { RefCell::new(Vec::new()) };
    static OBJECTS: RefCell<HashMap<String, CallHandler>> = RefCell::default();
    /// Who waits for the answers to which calls.
    static ASKED: RefCell<HashMap<u32, AnswerHandler>> = RefCell::default();
    static LAST_ID: Cell<u64> = const { Cell::new(0) };
}

// ---- the connection

/// To the bus of the session. Without it everything that needs it is left out. Every thread has a connection of its own.
pub fn connect() -> Result<(), String> {
    if CONNECTION.with_borrow(Option::is_some) {
        return Ok(());
    }
    connect_to(&addresses())
}

/// To another bus, instead of the one that this thread talked over before.
pub fn connect_to(addresses: &[String]) -> Result<(), String> {
    let connection = Connection::open(addresses).map_err(|e| e.to_string())?;
    CONNECTION.set(Some(connection));
    let name = call(BUS, BUS_PATH, BUS, "Hello", vec![])?;
    with(|c| c.name = name.first().and_then(Value::text).unwrap_or_default().to_owned());
    Ok(())
}

fn with<R>(use_it: impl FnOnce(&mut Connection) -> R) -> Option<R> {
    CONNECTION.with_borrow_mut(|c| c.as_mut().map(use_it))
}

pub fn fd() -> Option<RawFd> {
    with(|c| c.stream.as_raw_fd())
}

/// What the bus calls this program, such as ":1.42".
pub fn own_name() -> String {
    with(|c| c.name.clone()).unwrap_or_default()
}

/// Where the bus of the session may be.
fn addresses() -> Vec<String> {
    let named = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
    let mut all: Vec<String> = named.split(';').filter(|a| !a.is_empty()).map(str::to_owned).collect();
    if let Ok(folder) = std::env::var("XDG_RUNTIME_DIR") {
        all.push(format!("unix:path={folder}/bus"));
    }
    all
}

/// Undoes the escaping of characters by their number, such as %20 for a space.
pub fn unescape(text: &str) -> Vec<u8> {
    let (bytes, mut found, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let number = text.get(at + 1..at + 3).filter(|_| bytes[at] == b'%').and_then(|hex| u8::from_str_radix(hex, 16).ok());
        found.push(number.unwrap_or(bytes[at]));
        at += if number.is_some() { 3 } else { 1 };
    }
    found
}

fn open_address(address: &str) -> Option<UnixStream> {
    use std::os::unix::ffi::OsStringExt;
    let parts = address.strip_prefix("unix:")?;
    let value = |name: &str| parts.split(',').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(unescape);
    if let Some(path) = value("path") {
        return UnixStream::connect(std::ffi::OsString::from_vec(path)).ok();
    }
    UnixStream::connect_addr(&SocketAddr::from_abstract_name(value("abstract")?).ok()?).ok()
}

impl Connection {
    fn open(addresses: &[String]) -> std::io::Result<Self> {
        let none = || std::io::Error::new(std::io::ErrorKind::NotFound, "there is no session bus");
        let mut stream = addresses.iter().find_map(|a| open_address(a)).ok_or_else(none)?;
        stream.set_read_timeout(Some(PATIENCE))?;
        // The system tells the other side who is at this end; the number only has to agree.
        // SAFETY: this cannot fail.
        let user: String = unsafe { libc::getuid() }.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes())?;
        if !read_line(&mut stream)?.starts_with("OK") {
            return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the session bus refused"));
        }
        stream.write_all(b"NEGOTIATE_UNIX_FD\r\n")?;
        read_line(&mut stream)?; // files are only needed for videos on Wayland
        stream.write_all(b"BEGIN\r\n")?;
        stream.set_read_timeout(None)?;
        Ok(Self { stream, received: Vec::new(), files: VecDeque::new(), waiting: VecDeque::new(), serial: 0, name: String::new() })
    }

    fn send(&mut self, m: &Message) -> std::io::Result<u32> {
        self.serial += 1;
        let mut body = Writer::default();
        m.body.iter().for_each(|v| body.value(v));
        let signature: String = m.body.iter().map(Value::signature).collect();
        let texts = [
            (1, Value::Path(m.path.clone())),
            (2, Value::Text(m.interface.clone())),
            (3, Value::Text(m.member.clone())),
            (4, Value::Text(m.error.clone())),
            (6, Value::Text(m.destination.clone())),
            (8, Value::Signature(signature)),
        ];
        let field = |(code, value): (u8, Value)| Value::Struct(vec![Value::Byte(code), Value::Variant(Box::new(value))]);
        let mut fields: Vec<Value> = texts.into_iter().filter(|(_, v)| v.text() != Some("")).map(field).collect();
        if m.reply_to != 0 {
            fields.push(field((5, m.reply_to.into())));
        }
        if !m.files.is_empty() {
            fields.push(field((9, (m.files.len() as u32).into())));
        }
        let mut all = Writer(vec![b'l', m.kind, m.flags, 1]);
        all.value(&Value::U32(body.0.len() as u32));
        all.value(&Value::U32(self.serial));
        all.value(&Value::List("(yv)".into(), fields));
        all.align(8);
        all.0.extend(body.0);
        let sent = self.send_files(&all.0, &m.files)?;
        self.stream.write_all(&all.0[sent..])?;
        Ok(self.serial)
    }

    /// Files go with the first bytes of a message. Returns how many bytes that were.
    fn send_files(&mut self, bytes: &[u8], files: &[OwnedFd]) -> std::io::Result<usize> {
        let Some(file) = files.first() else { return Ok(0) }; // never more than one
        let mut control = [0u64; 4];
        let mut part = libc::iovec { iov_base: bytes.as_ptr().cast_mut().cast(), iov_len: bytes.len() };
        // SAFETY: a header without names; there is room for one file, and everything lives until the call returns.
        let sent = unsafe {
            let mut header: libc::msghdr = std::mem::zeroed();
            header.msg_iov = &mut part;
            header.msg_iovlen = 1;
            header.msg_control = control.as_mut_ptr().cast();
            header.msg_controllen = libc::CMSG_SPACE(size_of::<RawFd>() as u32) as _;
            let first = libc::CMSG_FIRSTHDR(&header);
            (*first).cmsg_level = libc::SOL_SOCKET;
            (*first).cmsg_type = libc::SCM_RIGHTS;
            (*first).cmsg_len = libc::CMSG_LEN(size_of::<RawFd>() as u32) as _;
            libc::CMSG_DATA(first).cast::<RawFd>().write_unaligned(file.as_raw_fd());
            libc::sendmsg(self.stream.as_raw_fd(), &header, libc::MSG_NOSIGNAL)
        };
        usize::try_from(sent).map_err(|_| std::io::Error::last_os_error())
    }

    /// Reads what is there, without waiting. Returns false when the bus is gone.
    fn receive(&mut self) -> bool {
        let mut bytes = [0u8; 16 * 1024];
        loop {
            let mut control = [0u64; 32];
            let mut part = libc::iovec { iov_base: bytes.as_mut_ptr().cast(), iov_len: bytes.len() };
            // SAFETY: a header without names; everything it points to lives until the call returns.
            let count = unsafe {
                let mut header: libc::msghdr = std::mem::zeroed();
                header.msg_iov = &mut part;
                header.msg_iovlen = 1;
                header.msg_control = control.as_mut_ptr().cast();
                header.msg_controllen = size_of_val(&control) as _;
                let count = libc::recvmsg(self.stream.as_raw_fd(), &mut header, libc::MSG_DONTWAIT | libc::MSG_CMSG_CLOEXEC);
                let mut next = if count > 0 { libc::CMSG_FIRSTHDR(&header) } else { std::ptr::null_mut() };
                while !next.is_null() {
                    if (*next).cmsg_level == libc::SOL_SOCKET && (*next).cmsg_type == libc::SCM_RIGHTS {
                        let length = (*next).cmsg_len as usize - libc::CMSG_LEN(0) as usize;
                        let files = libc::CMSG_DATA(next).cast::<RawFd>();
                        self.files.extend((0..length / 4).map(|i| OwnedFd::from_raw_fd(files.add(i).read_unaligned())));
                    }
                    next = libc::CMSG_NXTHDR(&header, next);
                }
                count
            };
            match count {
                0 => return false,
                1.. => self.received.extend(&bytes[..count as usize]),
                _ => return std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock,
            }
            while let Some((message, length)) = read_message(&self.received, &mut self.files) {
                self.received.drain(..length);
                self.waiting.push_back(message);
            }
        }
    }
}

fn read_line(stream: &mut UnixStream) -> std::io::Result<String> {
    let (mut line, mut byte) = (Vec::new(), [0]);
    while !line.ends_with(b"\r\n") {
        stream.read_exact(&mut byte)?;
        line.push(byte[0]);
    }
    Ok(String::from_utf8_lossy(&line).into_owned())
}

/// The first message in these bytes and how many of them it takes, once all of it is there.
fn read_message(bytes: &[u8], files: &mut VecDeque<OwnedFd>) -> Option<(Message, usize)> {
    let is_big_endian = *bytes.first()? == b'B';
    let mut reader = Reader { bytes, at: 4, is_big_endian };
    let (body, serial, fields) = (reader.number()? as usize, reader.number()?, reader.number()? as usize);
    let start = (16 + fields).next_multiple_of(8);
    let length = start + body;
    if bytes.len() < length {
        return None;
    }
    let mut m = Message { kind: bytes[1], flags: bytes[2], serial, ..Message::default() };
    let mut count = 0;
    let mut reader = Reader { bytes: &bytes[..start], at: 12, is_big_endian };
    for field in reader.all("a(yv)").iter().flat_map(|all| all[0].entries()) {
        let [code, value] = field.entries() else { continue };
        let text = || value.text().unwrap_or_default().to_owned();
        match code.number() {
            Some(1) => m.path = text(),
            Some(2) => m.interface = text(),
            Some(3) => m.member = text(),
            Some(4) => m.error = text(),
            Some(5) => m.reply_to = value.number().unwrap_or(0) as u32,
            Some(7) => m.sender = text(),
            Some(8) => m.signature = text(),
            Some(9) => count = value.number().unwrap_or(0) as usize,
            _ => {}
        }
    }
    let mut reader = Reader { bytes: &bytes[start..length], at: 0, is_big_endian };
    m.body = reader.all(&m.signature).unwrap_or_default();
    m.files = files.drain(..count.min(files.len())).collect();
    Some((m, length))
}

// ---- what other programs do for SnapLite

/// A call that is not made yet.
pub fn question(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
    let (path, interface, member, destination) = (path.into(), interface.into(), member.into(), to.into());
    Message { kind: CALL, path, interface, member, destination, body, ..Message::default() }
}

/// Calls a method of another program and waits for the answer.
pub fn call(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Result<Vec<Value>, String> {
    call_for_files(to, path, interface, member, body).map(|m| m.body)
}

/// The same for an answer that may bring files.
pub fn call_for_files(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Result<Message, String> {
    call_with_files(to, path, interface, member, body, vec![])
}

/// The same with a file for the other program, which [`Value::File`] stands for.
pub fn call_with_files(
    to: &str,
    path: &str,
    interface: &str,
    member: &str,
    body: Vec<Value>,
    files: Vec<OwnedFd>,
) -> Result<Message, String> {
    let gone = || format!("{member}: there is no session bus");
    let message = Message { files, ..question(to, path, interface, member, body) };
    let serial = with(|c| c.send(&message)).ok_or_else(gone)?.map_err(|e| format!("{member}: {e}"))?;
    drop(message); // the other program has the files now
    match wait_for(|m| m.reply_to == serial && matches!(m.kind, RETURN | ERROR), PATIENCE) {
        Some(m) if m.kind == RETURN => Ok(m),
        Some(m) => Err(format!("{member}: {}", m.why())),
        None if fd().is_none() => Err(gone()),
        None => Err(format!("{member}: no answer")),
    }
}

/// Waits for a message. Everything else that comes meanwhile is handled later.
fn wait_for(is_it: impl Fn(&Message) -> bool, patience: Duration) -> Option<Message> {
    let until = Instant::now() + patience;
    loop {
        let (is_there, found) = with(|c| (c.receive(), c.waiting.iter().position(&is_it).and_then(|i| c.waiting.remove(i))))?;
        if found.is_some() {
            return found;
        }
        if !is_there {
            CONNECTION.set(None);
            return None;
        }
        if !wait_until(until) {
            return None;
        }
    }
}

/// Waits for another program to call a method of an object that is there for nothing else, and returns what it says.
pub fn wait_for_call(path: &str, patience: Duration) -> Option<Vec<Value>> {
    let m = wait_for(|m| m.kind == CALL && m.path == path, patience)?;
    with(|c| c.send(&Message { kind: RETURN, reply_to: m.serial, destination: m.sender, ..Message::default() }));
    Some(m.body)
}

/// Until something comes. Returns false when it is too late for that.
fn wait_until(until: Instant) -> bool {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return false;
    }
    let mut source = libc::pollfd { fd: fd().unwrap_or(-1), events: libc::POLLIN, revents: 0 };
    // SAFETY: there is one.
    unsafe { libc::poll(&mut source, 1, left.as_millis() as i32 + 1) };
    true
}

/// Asks many things at once, which takes hardly longer than asking one of them. What is refused, or not answered in time, stays
/// empty.
pub fn call_all(questions: &[Message], patience: Duration) -> Vec<Vec<Value>> {
    /// So many that no program or bus finds it too much.
    const AT_ONCE: usize = 256;
    let mut all = vec![Vec::new(); questions.len()];
    let until = Instant::now() + patience;
    for (some, answers) in questions.chunks(AT_ONCE).zip(all.chunks_mut(AT_ONCE)) {
        let sent = with(|c| some.iter().map(|q| c.send(q)).collect::<Result<Vec<u32>, _>>());
        let Some(Ok(serials)) = sent else { break };
        let mut missing = serials.len();
        while missing > 0 {
            let is_there = with(|c| {
                let is_there = c.receive();
                for m in std::mem::take(&mut c.waiting) {
                    match serials.iter().position(|&s| s == m.reply_to).filter(|_| matches!(m.kind, RETURN | ERROR)) {
                        Some(i) => {
                            missing -= 1;
                            answers[i] = if m.kind == RETURN { m.body } else { Vec::new() };
                        }
                        None => c.waiting.push_back(m),
                    }
                }
                is_there
            });
            if missing > 0 && (is_there != Some(true) || !wait_until(until)) {
                return all;
            }
        }
    }
    all
}

/// Calls a method and goes on. `then` gets the answer, however long that takes: the program may have to be started first.
pub fn ask(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>, then: impl FnOnce(Result<Vec<Value>, String>) + 'static) {
    match with(|c| c.send(&question(to, path, interface, member, body))) {
        Some(Ok(serial)) => _ = ASKED.with_borrow_mut(|all| all.insert(serial, Box::new(then))),
        Some(Err(e)) => then(Err(format!("{member}: {e}"))),
        None => then(Err(format!("{member}: there is no session bus"))),
    }
}

/// Calls a method whose answer does not matter.
pub fn tell(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) {
    let message = Message { flags: NO_REPLY_EXPECTED, ..question(to, path, interface, member, body) };
    with(|c| c.send(&message));
}

pub fn property(of: &str, path: &str, interface: &str, name: &str) -> Option<Value> {
    let answer = call(of, path, "org.freedesktop.DBus.Properties", "Get", vec![interface.into(), name.into()]).ok()?;
    answer.first().map(|v| v.plain().clone())
}

/// Whether a program with that name is there.
pub fn is_there(name: &str) -> bool {
    call(BUS, BUS_PATH, BUS, "NameHasOwner", vec![name.into()]).is_ok_and(|a| a == [Value::Bool(true)])
}

/// Takes a name that others can call this program by. Returns false when another program has it.
pub fn take_name(name: &str) -> bool {
    const DO_NOT_QUEUE: u32 = 4;
    let answer = call(BUS, BUS_PATH, BUS, "RequestName", vec![name.into(), DO_NOT_QUEUE.into()]);
    answer.is_ok_and(|a| matches!(a.first().and_then(Value::number), Some(1 | 4)))
}

/// Hears a signal for as long as this lives.
pub struct Listening {
    id: u64,
    rule: String,
}

/// Tells whenever a program with that name comes or goes.
pub fn watch(name: &str, handler: impl Fn(bool) + 'static) -> Listening {
    let own = name.to_owned();
    let changed = move |m: &Message| {
        if let [name, _, owner] = &m.body[..]
            && name.text() == Some(&own)
        {
            handler(owner.text() != Some(""));
        }
    };
    listen_to(BUS_PATH, BUS, "NameOwnerChanged", &format!(",arg0='{name}'"), changed)
}

/// `path` may be empty, for all of them.
pub fn listen(path: &str, interface: &str, member: &str, handler: impl Fn(&Message) + 'static) -> Listening {
    listen_to(path, interface, member, "", handler)
}

fn listen_to(path: &str, interface: &str, member: &str, only: &str, handler: impl Fn(&Message) + 'static) -> Listening {
    let at = if path.is_empty() { String::new() } else { format!(",path='{path}'") };
    let rule = format!("type='signal',interface='{interface}',member='{member}'{at}{only}");
    let id = LAST_ID.get() + 1;
    LAST_ID.set(id);
    let listener = Listener { id, path: path.into(), interface: interface.into(), member: member.into(), handler: Rc::new(handler) };
    LISTENERS.with_borrow_mut(|all| all.push(listener));
    tell(BUS, BUS_PATH, BUS, "AddMatch", vec![Value::Text(rule.clone())]);
    Listening { id, rule }
}

impl Drop for Listening {
    fn drop(&mut self) {
        let gone = LISTENERS.with_borrow_mut(|all| all.iter().position(|l| l.id == self.id).map(|i| all.remove(i)));
        drop(gone);
        tell(BUS, BUS_PATH, BUS, "RemoveMatch", vec![Value::Text(self.rule.clone())]);
    }
}

// ---- what SnapLite does for other programs

/// Answers the calls to an object.
pub fn export(path: &str, handler: impl Fn(&Message) -> Option<Vec<Value>> + 'static) {
    OBJECTS.with_borrow_mut(|all| all.insert(path.into(), Rc::new(handler)));
}

pub fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) {
    let (path, interface, member) = (path.into(), interface.into(), member.into());
    let message = Message { kind: SIGNAL, path, interface, member, body, ..Message::default() };
    with(|c| c.send(&message));
}

/// Handles one message, if there is one. Returns whether there was.
pub fn dispatch() -> bool {
    let Some((is_there, message)) = with(|c| (c.receive(), c.waiting.pop_front())) else { return false };
    let Some(m) = message else {
        if !is_there {
            CONNECTION.set(None);
        }
        return false;
    };
    match m.kind {
        SIGNAL => {
            let fits = |l: &&Listener| l.member == m.member && l.interface == m.interface && (l.path.is_empty() || l.path == m.path);
            let handlers: Vec<SignalHandler> = LISTENERS.with_borrow(|all| all.iter().filter(fits).map(|l| l.handler.clone()).collect());
            handlers.iter().for_each(|h| h(&m));
        }
        CALL => {
            let handler = OBJECTS.with_borrow(|all| all.get(&m.path).cloned());
            let answer = handler.and_then(|h| h(&m));
            if m.flags & NO_REPLY_EXPECTED == 0 {
                let reply = match answer {
                    Some(body) => Message { kind: RETURN, body, ..Message::default() },
                    None => Message {
                        kind: ERROR,
                        error: "org.freedesktop.DBus.Error.UnknownMethod".into(),
                        body: vec!["SnapLite does not know that".into()],
                        ..Message::default()
                    },
                };
                with(|c| c.send(&Message { reply_to: m.serial, destination: m.sender.clone(), ..reply }));
            }
        }
        RETURN | ERROR => {
            if let Some(then) = ASKED.with_borrow_mut(|all| all.remove(&m.reply_to)) {
                then(if m.kind == RETURN { Ok(m.body) } else { Err(m.why()) });
            }
        }
        _ => {}
    }
    true
}

/// Answers questions about the properties of an object. `properties` gets the name of an interface.
pub fn answer_properties(m: &Message, properties: impl Fn(&str) -> Vec<(&'static str, Value)>) -> Option<Vec<Value>> {
    let [interface, rest @ ..] = &m.body[..] else { return None };
    let all = properties(interface.text()?);
    match m.member.as_str() {
        "GetAll" => Some(vec![value::options(all)]),
        "Get" => {
            let name = rest.first()?.text()?;
            all.into_iter().find(|p| p.0 == name).map(|p| vec![Value::Variant(Box::new(p.1))])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escaped_characters_are_read() {
        assert_eq!(unescape("/tmp/a%20b%C3%A9"), "/tmp/a bé".as_bytes());
        assert_eq!(unescape("100%"), b"100%");
        assert_eq!(unescape("%zz"), b"%zz");
    }

    #[test]
    fn a_message_is_only_read_when_all_of_it_is_there() {
        let (one, mut other) = UnixStream::pair().unwrap();
        let (files, waiting) = (VecDeque::new(), VecDeque::new());
        let mut c = Connection { stream: one, received: vec![], files, waiting, serial: 41, name: String::new() };
        let sent = Message {
            kind: SIGNAL,
            path: "/a/b".into(),
            interface: "org.example.Test".into(),
            member: "Changed".into(),
            body: vec!["text".into(), 5u32.into()],
            ..Message::default()
        };
        assert_eq!(c.send(&sent).unwrap(), 42);
        drop(c);
        let mut bytes = Vec::new();
        other.read_to_end(&mut bytes).unwrap();
        for length in 0..bytes.len() {
            assert!(read_message(&bytes[..length], &mut VecDeque::new()).is_none());
        }
        let (m, length) = read_message(&bytes, &mut VecDeque::new()).unwrap();
        assert_eq!((length, m.serial, m.path.as_str(), m.member.as_str()), (bytes.len(), 42, "/a/b", "Changed"));
        assert_eq!(m.body, sent.body);
    }
}
