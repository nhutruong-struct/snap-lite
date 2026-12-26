//! Just enough of D-Bus for the driver: questions to the desktop, and answers about the scene to those who read the screen to people
//! who cannot see it. The app speaks it itself in `platform/linux/bus`, and so does this, in fewer lines.

use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::Duration;

const CALL: u8 = 1;
const RETURN: u8 = 2;
const ERROR: u8 = 3;

pub const BUS: &str = "org.freedesktop.DBus";
pub const BUS_PATH: &str = "/org/freedesktop/DBus";

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Byte(u8),
    Bool(bool),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F64(f64),
    Text(String),
    Path(String),
    Signature(String),
    /// The signature of its entries, and the entries.
    List(String, Vec<Value>),
    Struct(Vec<Value>),
    Pair(Box<Value>, Box<Value>),
    Variant(Box<Value>),
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<u32> for Value {
    fn from(number: u32) -> Self {
        Self::U32(number)
    }
}

impl Value {
    pub fn signature(&self) -> String {
        match self {
            Self::Byte(_) => "y".into(),
            Self::Bool(_) => "b".into(),
            Self::I16(_) => "n".into(),
            Self::U16(_) => "q".into(),
            Self::I32(_) => "i".into(),
            Self::U32(_) => "u".into(),
            Self::I64(_) => "x".into(),
            Self::U64(_) => "t".into(),
            Self::F64(_) => "d".into(),
            Self::Text(_) => "s".into(),
            Self::Path(_) => "o".into(),
            Self::Signature(_) => "g".into(),
            Self::List(of, _) => format!("a{of}"),
            Self::Struct(fields) => format!("({})", fields.iter().map(Self::signature).collect::<String>()),
            Self::Pair(key, value) => format!("{{{}{}}}", key.signature(), value.signature()),
            Self::Variant(_) => "v".into(),
        }
    }

    fn plain(&self) -> &Self {
        match self {
            Self::Variant(inner) => inner.plain(),
            other => other,
        }
    }

    pub fn text(&self) -> Option<&str> {
        match self.plain() {
            Self::Text(t) | Self::Path(t) | Self::Signature(t) => Some(t),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<i64> {
        match *self.plain() {
            Self::Byte(n) => Some(n.into()),
            Self::Bool(n) => Some(n.into()),
            Self::I16(n) => Some(n.into()),
            Self::U16(n) => Some(n.into()),
            Self::I32(n) => Some(n.into()),
            Self::U32(n) => Some(n.into()),
            Self::I64(n) => Some(n),
            Self::U64(n) => i64::try_from(n).ok(),
            _ => None,
        }
    }

    pub fn entries(&self) -> &[Self] {
        match self.plain() {
            Self::List(_, all) | Self::Struct(all) => all,
            _ => &[],
        }
    }
}

fn alignment(kind: u8) -> usize {
    match kind {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 4,
    }
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }

    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.align(N);
        self.0.extend(bytes);
    }

    fn signature(&mut self, text: &str) {
        self.0.push(text.len() as u8);
        self.0.extend(text.as_bytes());
        self.0.push(0);
    }

    fn value(&mut self, value: &Value) {
        match value {
            Value::Byte(n) => self.0.push(*n),
            Value::Bool(on) => self.put(u32::from(*on).to_le_bytes()),
            Value::I16(n) => self.put(n.to_le_bytes()),
            Value::U16(n) => self.put(n.to_le_bytes()),
            Value::I32(n) => self.put(n.to_le_bytes()),
            Value::U32(n) => self.put(n.to_le_bytes()),
            Value::I64(n) => self.put(n.to_le_bytes()),
            Value::U64(n) => self.put(n.to_le_bytes()),
            Value::F64(n) => self.put(n.to_le_bytes()),
            Value::Text(t) | Value::Path(t) => {
                self.put((t.len() as u32).to_le_bytes());
                self.0.extend(t.as_bytes());
                self.0.push(0);
            }
            Value::Signature(t) => self.signature(t),
            Value::List(of, all) => {
                self.put(0u32.to_le_bytes());
                let length = self.0.len() - 4;
                self.align(alignment(of.as_bytes()[0]));
                let start = self.0.len();
                all.iter().for_each(|v| self.value(v));
                let bytes = (self.0.len() - start) as u32;
                self.0[length..length + 4].copy_from_slice(&bytes.to_le_bytes());
            }
            Value::Struct(fields) => {
                self.align(8);
                fields.iter().for_each(|v| self.value(v));
            }
            Value::Pair(key, value) => {
                self.align(8);
                self.value(key);
                self.value(value);
            }
            Value::Variant(inner) => {
                self.signature(&inner.signature());
                self.value(inner);
            }
        }
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
    is_big_endian: bool,
}

/// The first complete type of a signature, and the rest.
fn split(signature: &str) -> Option<(&str, &str)> {
    let bytes = signature.as_bytes();
    let mut at = 0;
    while *bytes.get(at)? == b'a' {
        at += 1;
    }
    let mut open = 0;
    loop {
        match bytes.get(at)? {
            b'(' | b'{' => open += 1,
            b')' | b'}' => open -= 1,
            _ => {}
        }
        at += 1;
        if open == 0 {
            return Some(signature.split_at(at));
        }
    }
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.at = self.at.next_multiple_of(N);
        let mut bytes: [u8; N] = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        if self.is_big_endian {
            bytes.reverse();
        }
        Some(bytes)
    }

    fn number(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    fn text(&mut self, length: usize) -> Option<String> {
        let text = self.bytes.get(self.at..self.at.checked_add(length + 1)?)?;
        self.at += length + 1;
        Some(String::from_utf8_lossy(&text[..length]).into_owned())
    }

    fn all(&mut self, signature: &str) -> Option<Vec<Value>> {
        let (mut values, mut rest) = (Vec::new(), signature);
        while !rest.is_empty() {
            let (first, others) = split(rest)?;
            values.push(self.value(first, 0)?);
            rest = others;
        }
        Some(values)
    }

    fn value(&mut self, signature: &str, depth: u32) -> Option<Value> {
        if depth > 32 {
            return None;
        }
        let inner = || signature.get(1..signature.len() - 1);
        Some(match signature.as_bytes()[0] {
            b'y' => Value::Byte(self.take::<1>()?[0]),
            b'b' => Value::Bool(self.number()? != 0),
            b'n' => Value::I16(i16::from_le_bytes(self.take()?)),
            b'q' => Value::U16(u16::from_le_bytes(self.take()?)),
            b'i' => Value::I32(i32::from_le_bytes(self.take()?)),
            b'u' | b'h' => Value::U32(self.number()?),
            b'x' => Value::I64(i64::from_le_bytes(self.take()?)),
            b't' => Value::U64(u64::from_le_bytes(self.take()?)),
            b'd' => Value::F64(f64::from_le_bytes(self.take()?)),
            b's' | b'o' => {
                let length = self.number()? as usize;
                let text = self.text(length)?;
                if signature == "o" { Value::Path(text) } else { Value::Text(text) }
            }
            b'g' => {
                let length = self.take::<1>()?[0] as usize;
                Value::Signature(self.text(length)?)
            }
            b'a' => {
                let (length, of) = (self.number()? as usize, &signature[1..]);
                self.at = self.at.next_multiple_of(alignment(*of.as_bytes().first()?));
                let end = self.at.checked_add(length).filter(|&end| end <= self.bytes.len())?;
                let mut all = Vec::new();
                while self.at < end {
                    all.push(self.value(of, depth + 1)?);
                }
                Value::List(of.into(), all)
            }
            b'(' => {
                self.at = self.at.next_multiple_of(8);
                let (mut fields, mut rest) = (Vec::new(), inner()?);
                while !rest.is_empty() {
                    let (first, others) = split(rest)?;
                    fields.push(self.value(first, depth + 1)?);
                    rest = others;
                }
                Value::Struct(fields)
            }
            b'{' => {
                self.at = self.at.next_multiple_of(8);
                let (key, value) = split(inner()?)?;
                Value::Pair(Box::new(self.value(key, depth + 1)?), Box::new(self.value(value, depth + 1)?))
            }
            b'v' => {
                let length = self.take::<1>()?[0] as usize;
                let kind = self.text(length)?;
                let (one, rest) = split(&kind)?;
                if !rest.is_empty() {
                    return None;
                }
                Value::Variant(Box::new(self.value(one, depth + 1)?))
            }
            _ => return None,
        })
    }
}

#[derive(Debug, Default)]
pub struct Message {
    kind: u8,
    serial: u32,
    reply_to: u32,
    pub path: String,
    pub interface: String,
    pub member: String,
    sender: String,
    destination: String,
    error: String,
    pub body: Vec<Value>,
}

/// The first message in these bytes and how many of them it takes, once all of it is there.
fn read_message(bytes: &[u8]) -> Option<(Option<Message>, usize)> {
    let is_big_endian = *bytes.first()? == b'B';
    let mut reader = Reader { bytes, at: 4, is_big_endian };
    let (body, serial, fields) = (reader.number()? as usize, reader.number()?, reader.number()? as usize);
    let start = (16 + fields).next_multiple_of(8);
    let length = start + body;
    if bytes.len() < length {
        return None;
    }
    let mut m = Message { kind: bytes[1], serial, ..Message::default() };
    let mut signature = String::new();
    let mut reader = Reader { bytes: &bytes[..start], at: 12, is_big_endian };
    let Some(all) = reader.all("a(yv)") else { return Some((None, length)) };
    for field in all.iter().flat_map(|all| all.entries()) {
        let [code, value] = field.entries() else { continue };
        let text = || value.text().unwrap_or_default().to_owned();
        match code.number() {
            Some(1) => m.path = text(),
            Some(2) => m.interface = text(),
            Some(3) => m.member = text(),
            Some(4) => m.error = text(),
            Some(5) => m.reply_to = value.number().unwrap_or(0) as u32,
            Some(7) => m.sender = text(),
            Some(8) => signature = text(),
            _ => {}
        }
    }
    let mut reader = Reader { bytes: &bytes[start..length], at: 0, is_big_endian };
    m.body = reader.all(&signature).unwrap_or_default();
    Some((Some(m), length))
}

fn question(to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
    let (path, interface, member, destination) = (path.into(), interface.into(), member.into(), to.into());
    Message { kind: CALL, path, interface, member, destination, body, ..Message::default() }
}

pub struct Bus {
    stream: UnixStream,
    received: Vec<u8>,
    serial: u32,
    /// What the bus calls this connection, such as ":1.42".
    pub name: String,
}

fn open_address(address: &str) -> Option<UnixStream> {
    let parts = address.strip_prefix("unix:")?;
    let value = |name: &str| parts.split(',').find_map(|p| p.strip_prefix(name)?.strip_prefix('=')).map(unescape);
    if let Some(path) = value("path") {
        return UnixStream::connect(path).ok();
    }
    UnixStream::connect_addr(&SocketAddr::from_abstract_name(value("abstract")?).ok()?).ok()
}

/// Undoes %20 and the like.
fn unescape(text: &str) -> String {
    let (bytes, mut found, mut at) = (text.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let number = text.get(at + 1..at + 3).filter(|_| bytes[at] == b'%').and_then(|hex| u8::from_str_radix(hex, 16).ok());
        found.push(number.unwrap_or(bytes[at]));
        at += if number.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&found).into_owned()
}

impl Bus {
    /// That of the session of the desktop.
    pub fn session() -> Option<Self> {
        let named = std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap_or_default();
        let runtime = std::env::var("XDG_RUNTIME_DIR").map(|folder| format!("unix:path={folder}/bus")).unwrap_or_default();
        Self::open(&format!("{named};{runtime}"))
    }

    /// That for screen readers, which only the one of the session knows.
    pub fn accessibility() -> Option<Self> {
        let answer = Self::session()?.call("org.a11y.Bus", "/org/a11y/bus", "org.a11y.Bus", "GetAddress", vec![]).ok()?;
        Self::open(answer.first()?.text()?)
    }

    fn open(addresses: &str) -> Option<Self> {
        let mut stream = addresses.split(';').find_map(open_address)?;
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
        // SAFETY: this cannot fail.
        let user: String = unsafe { libc::getuid() }.to_string().bytes().map(|b| format!("{b:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes()).ok()?;
        let (mut line, mut byte) = (Vec::new(), [0]);
        while !line.ends_with(b"\r\n") {
            stream.read_exact(&mut byte).ok()?;
            line.push(byte[0]);
        }
        if !line.starts_with(b"OK") {
            return None;
        }
        stream.write_all(b"BEGIN\r\n").ok()?;
        let mut bus = Self { stream, received: Vec::new(), serial: 0, name: String::new() };
        let hello = bus.call(BUS, BUS_PATH, BUS, "Hello", vec![]).ok()?;
        bus.name = hello.first()?.text()?.to_owned();
        Some(bus)
    }

    fn send(&mut self, m: &Message) -> Option<u32> {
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
            fields.push(field((5, Value::U32(m.reply_to))));
        }
        let mut all = Writer(vec![b'l', m.kind, 0, 1]);
        all.value(&Value::U32(body.0.len() as u32));
        all.value(&Value::U32(self.serial));
        all.value(&Value::List("(yv)".into(), fields));
        all.align(8);
        all.0.extend(body.0);
        self.stream.write_all(&all.0).ok()?;
        Some(self.serial)
    }

    /// Waits for the next message; `None` when the bus is gone, or says nothing for the time that [`Self::open`] set.
    pub fn next(&mut self) -> Option<Message> {
        loop {
            if let Some((message, length)) = read_message(&self.received) {
                self.received.drain(..length);
                match message {
                    Some(m) => return Some(m),
                    None => continue,
                }
            }
            let mut bytes = [0u8; 16 * 1024];
            match self.stream.read(&mut bytes) {
                Ok(0) | Err(_) => return None,
                Ok(count) => self.received.extend(&bytes[..count]),
            }
        }
    }

    /// Calls a method and waits for the answer. What comes meanwhile is not for this driver, which only asks or only answers.
    pub fn call(&mut self, to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Result<Vec<Value>, String> {
        let question = question(to, path, interface, member, body);
        let serial = self.send(&question).ok_or("the bus is gone")?;
        loop {
            let m = self.next().ok_or_else(|| format!("{to} does not answer {}", question.member))?;
            match m.kind {
                RETURN if m.reply_to == serial => return Ok(m.body),
                ERROR if m.reply_to == serial => {
                    return Err(format!("{} {}", m.error, m.body.first().and_then(Value::text).unwrap_or_default()));
                }
                _ => {}
            }
        }
    }

    /// Calls a method without waiting: the other side may ask something first, which only [`Self::serve`] answers.
    pub fn call_later(&mut self, to: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) {
        let _ = self.send(&question(to, path, interface, member, body));
    }

    /// Whether some program has taken that name.
    pub fn has_owner(&mut self, name: &str) -> bool {
        let answer = self.call(BUS, BUS_PATH, BUS, "NameHasOwner", vec![name.into()]);
        answer.ok().and_then(|a| a.first()?.number()).is_some_and(|n| n != 0)
    }

    /// Answers a call, unless it wants no answer.
    pub fn answer(&mut self, to: &Message, body: Option<Vec<Value>>) {
        if to.kind != CALL {
            return;
        }
        let (destination, reply_to) = (to.sender.clone(), to.serial);
        let answer = match body {
            Some(body) => Message { kind: RETURN, destination, reply_to, body, ..Message::default() },
            None => {
                let error = "org.freedesktop.DBus.Error.UnknownMethod".into();
                let body = vec![format!("{} {} is not known here", to.interface, to.member).as_str().into()];
                Message { kind: ERROR, destination, reply_to, error, body, ..Message::default() }
            }
        };
        let _ = self.send(&answer);
    }

    /// Waits for calls for ever.
    pub fn serve(&mut self, answer: impl Fn(&Message) -> Option<Vec<Value>>) {
        let _ = self.stream.set_read_timeout(None);
        while let Some(m) = self.next() {
            let body = answer(&m);
            self.answer(&m, body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let all = vec![
            Value::Byte(7),
            Value::Bool(true),
            Value::I16(-3),
            Value::U64(1 << 40),
            Value::F64(1.5),
            "Tiếng Việt".into(),
            Value::Path("/org/example".into()),
            Value::Signature("a{sv}".into()),
            Value::List("(iiii)".into(), vec![Value::Struct(vec![Value::I32(1), Value::I32(2), Value::I32(-3), Value::I32(4)])]),
            Value::List("{sv}".into(), vec![Value::Pair(Box::new("a".into()), Box::new(Value::Variant(Box::new(5u32.into()))))]),
            Value::Variant(Box::new(Value::Struct(vec![3u32.into(), Value::I64(-1)]))),
        ];
        let signature: String = all.iter().map(Value::signature).collect();
        assert_eq!(signature, "ybntdsoga(iiii)a{sv}v");
        let mut writer = Writer::default();
        all.iter().for_each(|v| writer.value(v));
        let mut reader = Reader { bytes: &writer.0, at: 0, is_big_endian: false };
        assert_eq!(reader.all(&signature), Some(all));
        for length in 0..writer.0.len() {
            let mut reader = Reader { bytes: &writer.0[..length], at: 0, is_big_endian: false };
            assert_eq!(reader.all(&signature), None, "{length}");
        }
    }
}
