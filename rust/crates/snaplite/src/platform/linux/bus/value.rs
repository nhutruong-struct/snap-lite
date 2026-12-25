//! What D-Bus messages are made of, and how it is written into bytes.

/// Everything that SnapLite says or hears.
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
    /// Which of the files that came with the message.
    File(u32),
    /// A list of bytes, such as a picture.
    Bytes(Vec<u8>),
    /// The signature of its entries, and the entries.
    List(String, Vec<Value>),
    Struct(Vec<Value>),
    /// An entry of a dictionary, which is a list of them.
    Pair(Box<Value>, Box<Value>),
    Variant(Box<Value>),
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

impl From<bool> for Value {
    fn from(on: bool) -> Self {
        Self::Bool(on)
    }
}

impl From<u32> for Value {
    fn from(number: u32) -> Self {
        Self::U32(number)
    }
}

impl From<i32> for Value {
    fn from(number: i32) -> Self {
        Self::I32(number)
    }
}

/// A dictionary of names with values of any kind, as most interfaces take their options.
pub fn options(entries: Vec<(&str, Value)>) -> Value {
    let pair = |(name, value): (&str, Value)| Value::Pair(Box::new(name.into()), Box::new(Value::Variant(Box::new(value))));
    Value::List("{sv}".into(), entries.into_iter().map(pair).collect())
}

pub fn texts(all: &[&str]) -> Value {
    Value::List("s".into(), all.iter().map(|&t| t.into()).collect())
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
            Self::File(_) => "h".into(),
            Self::Bytes(_) => "ay".into(),
            Self::List(of, _) => format!("a{of}"),
            Self::Struct(fields) => format!("({})", fields.iter().map(Self::signature).collect::<String>()),
            Self::Pair(key, value) => format!("{{{}{}}}", key.signature(), value.signature()),
            Self::Variant(_) => "v".into(),
        }
    }

    // ---- what is inside

    /// The value itself, however many variants it is packed in.
    pub fn plain(&self) -> &Self {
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

    /// Of a dictionary.
    pub fn get(&self, name: &str) -> Option<&Self> {
        self.entries().iter().find_map(|entry| match entry {
            Self::Pair(key, value) if key.text() == Some(name) => Some(value.plain()),
            _ => None,
        })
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
pub struct Writer(pub Vec<u8>);

impl Writer {
    pub fn align(&mut self, to: usize) {
        self.0.resize(self.0.len().next_multiple_of(to), 0);
    }

    fn put<const N: usize>(&mut self, bytes: [u8; N]) {
        self.align(N);
        self.0.extend(bytes);
    }

    fn text(&mut self, text: &str) {
        self.put((text.len() as u32).to_le_bytes());
        self.0.extend(text.as_bytes());
        self.0.push(0);
    }

    fn signature(&mut self, text: &str) {
        self.0.push(text.len() as u8);
        self.0.extend(text.as_bytes());
        self.0.push(0);
    }

    pub fn value(&mut self, value: &Value) {
        match value {
            Value::Byte(n) => self.0.push(*n),
            Value::Bool(on) => self.put(u32::from(*on).to_le_bytes()),
            Value::I16(n) => self.put(n.to_le_bytes()),
            Value::U16(n) => self.put(n.to_le_bytes()),
            Value::I32(n) => self.put(n.to_le_bytes()),
            Value::U32(n) | Value::File(n) => self.put(n.to_le_bytes()),
            Value::I64(n) => self.put(n.to_le_bytes()),
            Value::U64(n) => self.put(n.to_le_bytes()),
            Value::F64(n) => self.put(n.to_le_bytes()),
            Value::Text(t) | Value::Path(t) => self.text(t),
            Value::Signature(t) => self.signature(t),
            Value::Bytes(bytes) => {
                self.put((bytes.len() as u32).to_le_bytes());
                self.0.extend(bytes);
            }
            Value::List(of, all) => {
                self.put(0u32.to_le_bytes());
                let length = self.0.len() - 4;
                self.align(alignment(of.as_bytes()[0])); // not part of the length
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

/// Reads what another program wrote, which may be anything: `None` when it is not what it says.
pub struct Reader<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
    pub is_big_endian: bool,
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
    pub fn align(&mut self, to: usize) {
        self.at = self.at.next_multiple_of(to);
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.align(N);
        let mut bytes: [u8; N] = self.bytes.get(self.at..self.at + N)?.try_into().ok()?;
        self.at += N;
        if self.is_big_endian {
            bytes.reverse();
        }
        Some(bytes)
    }

    fn slice(&mut self, length: usize) -> Option<&[u8]> {
        let found = self.bytes.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        Some(found)
    }

    pub fn number(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }

    /// With the zero after it.
    fn text(&mut self, length: usize) -> Option<String> {
        let text = self.slice(length.checked_add(1)?)?;
        Some(String::from_utf8_lossy(&text[..length]).into_owned())
    }

    pub fn all(&mut self, signature: &str) -> Option<Vec<Value>> {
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
            b'u' => Value::U32(self.number()?),
            b'x' => Value::I64(i64::from_le_bytes(self.take()?)),
            b't' => Value::U64(u64::from_le_bytes(self.take()?)),
            b'd' => Value::F64(f64::from_le_bytes(self.take()?)),
            b'h' => Value::File(self.number()?),
            b's' | b'o' => {
                let length = self.number()? as usize;
                let text = self.text(length)?;
                if signature == "o" { Value::Path(text) } else { Value::Text(text) }
            }
            b'g' => {
                let length = self.take::<1>()?[0] as usize;
                Value::Signature(self.text(length)?)
            }
            b'a' if signature == "ay" => {
                let length = self.number()? as usize;
                Value::Bytes(self.slice(length)?.to_vec())
            }
            b'a' => {
                let (length, of) = (self.number()? as usize, &signature[1..]);
                self.align(alignment(*of.as_bytes().first()?));
                let end = self.at.checked_add(length).filter(|&end| end <= self.bytes.len())?;
                let mut all = Vec::new();
                while self.at < end {
                    all.push(self.value(of, depth + 1)?);
                }
                Value::List(of.into(), all)
            }
            b'(' => {
                self.align(8);
                let (mut fields, mut rest) = (Vec::new(), inner()?);
                while !rest.is_empty() {
                    let (first, others) = split(rest)?;
                    fields.push(self.value(first, depth + 1)?);
                    rest = others;
                }
                Value::Struct(fields)
            }
            b'{' => {
                self.align(8);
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
            Value::Bytes(vec![1, 2, 3]),
            options(vec![("title", "x".into()), ("on", true.into()), ("list", texts(&["a", "bc"]))]),
            Value::List("(iiay)".into(), vec![Value::Struct(vec![1.into(), 2.into(), Value::Bytes(vec![9])])]),
            Value::List("{sv}".into(), vec![]),
            Value::Variant(Box::new(Value::Struct(vec![3u32.into(), Value::I64(-1)]))),
        ];
        let signature: String = all.iter().map(Value::signature).collect();
        assert_eq!(signature, "ybntdsogaya{sv}a(iiay)a{sv}v");
        let mut writer = Writer::default();
        all.iter().for_each(|v| writer.value(v));
        let mut reader = Reader { bytes: &writer.0, at: 0, is_big_endian: false };
        assert_eq!(reader.all(&signature), Some(all.clone()));
        assert_eq!(reader.at, writer.0.len());
        assert_eq!(all[9].get("title").and_then(Value::text), Some("x"));

        // Cut off anywhere, it is refused and nothing breaks.
        for length in 0..writer.0.len() {
            let mut reader = Reader { bytes: &writer.0[..length], at: 0, is_big_endian: false };
            assert_eq!(reader.all(&signature), None, "{length}");
        }
    }

    #[test]
    fn signatures_are_split_into_types() {
        assert_eq!(split("a{sv}as"), Some(("a{sv}", "as")));
        assert_eq!(split("(i(ss))u"), Some(("(i(ss))", "u")));
        for bad in ["a", "(i", ""] {
            assert_eq!(split(bad), None, "{bad}");
        }
    }
}
