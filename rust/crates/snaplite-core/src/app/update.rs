//! What there is to know about a newer version: what GitHub says about the latest release, which of its files is the one for a system,
//! and whether a file is the one that was meant. Asking, loading and replacing the program are up to the app.

use std::fmt::Write as _;

/// Where the user is with an update, as the page about the app shows it. Versions are written as in `2.1.0`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Update {
    /// Nobody has asked yet.
    #[default]
    Unknown,
    Checking,
    /// This is the latest version.
    Newest,
    Found(String),
    /// It was found, but SnapLite cannot end now, because it is recording or a capture is open.
    Busy(String),
    Loading(String),
    /// The program belongs to the system, whose installer has the package now.
    Handed(String),
    Offline,
    /// There is a newer version, which the user has to install.
    ByHand(String),
    /// What was loaded is not what it should be.
    Damaged,
}

impl Update {
    /// Whether something goes on, so that a click has to wait.
    pub fn is_working(&self) -> bool {
        matches!(self, Self::Checking | Self::Loading(_))
    }
}

/// Major, minor and patch.
pub type Version = [u32; 3];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseFile {
    pub name: String,
    /// In lower case. Files without one cannot be checked, so they are not listed at all.
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub files: Vec<ReleaseFile>,
}

pub fn text_of([major, minor, patch]: Version) -> String {
    format!("{major}.{minor}.{patch}")
}

/// Exactly three numbers: this becomes a part of addresses and file names, so nothing else may get through.
pub fn version_of(text: &str) -> Option<Version> {
    let number = |part: &str| (part.len() <= 6 && part.bytes().all(|b| b.is_ascii_digit())).then(|| part.parse().ok()).flatten();
    let mut parts = text.split('.').map(number);
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

impl Release {
    /// Reads what GitHub answers when it is asked for the latest release.
    pub fn read(answer: &str) -> Option<Self> {
        let answer = Json::read(answer)?;
        let version = version_of(answer.get("tag_name")?.text()?.strip_prefix('v')?)?;
        let Json::List(files) = answer.get("assets")? else { return None };
        let file = |file: &Json| {
            let sha256 = file.get("digest")?.text()?.strip_prefix("sha256:")?.to_ascii_lowercase();
            let is_one = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
            is_one.then_some(ReleaseFile { name: file.get("name")?.text()?.to_owned(), sha256 })
        };
        Some(Self { version, files: files.iter().filter_map(file).collect() })
    }

    pub fn file(&self, name: &str) -> Option<&ReleaseFile> {
        self.files.iter().find(|f| f.name == name)
    }
}

/// As much of JSON as is needed to find a text in it.
#[derive(Debug, PartialEq)]
enum Json {
    Text(String),
    List(Vec<Json>),
    Object(Vec<(String, Json)>),
    /// Numbers, `true`, `false` and `null`, which nobody asks for.
    Other,
}

impl Json {
    /// How deep things may lie in each other. The answer of GitHub needs four.
    const DEPTH: usize = 32;

    fn read(text: &str) -> Option<Self> {
        let mut rest = text;
        let value = Self::value(&mut rest, Self::DEPTH)?;
        rest.trim_ascii().is_empty().then_some(value)
    }

    fn get(&self, name: &str) -> Option<&Self> {
        let Self::Object(all) = self else { return None };
        all.iter().find(|(n, _)| n == name).map(|(_, value)| value)
    }

    fn text(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    fn take(rest: &mut &str, sign: char) -> bool {
        let after = rest.trim_ascii_start().strip_prefix(sign);
        *rest = after.unwrap_or(rest);
        after.is_some()
    }

    fn value(rest: &mut &str, depth: usize) -> Option<Self> {
        let depth = depth.checked_sub(1)?;
        if Self::take(rest, '"') {
            return Self::string(rest).map(Self::Text);
        }
        if Self::take(rest, '[') {
            let mut all = Vec::new();
            if Self::take(rest, ']') {
                return Some(Self::List(all));
            }
            loop {
                all.push(Self::value(rest, depth)?);
                if !Self::take(rest, ',') {
                    return Self::take(rest, ']').then_some(Self::List(all));
                }
            }
        }
        if Self::take(rest, '{') {
            let mut all = Vec::new();
            if Self::take(rest, '}') {
                return Some(Self::Object(all));
            }
            loop {
                let name = Self::take(rest, '"').then(|| Self::string(rest)).flatten()?;
                if !Self::take(rest, ':') {
                    return None;
                }
                all.push((name, Self::value(rest, depth)?));
                if !Self::take(rest, ',') {
                    return Self::take(rest, '}').then_some(Self::Object(all));
                }
            }
        }
        let start = rest.trim_ascii_start();
        let end = start.find(|c: char| !(c.is_ascii_alphanumeric() || "+-.".contains(c))).unwrap_or(start.len());
        *rest = &start[end..];
        (end > 0).then_some(Self::Other)
    }

    /// Behind its first quotation mark.
    fn string(rest: &mut &str) -> Option<String> {
        let mut text = String::new();
        let mut letters = rest.chars();
        loop {
            match letters.next()? {
                '"' => break,
                '\\' => match letters.next()? {
                    'n' => text.push('\n'),
                    't' => text.push('\t'),
                    'r' => text.push('\r'),
                    'b' | 'f' => {}
                    // Halves of a pair become a sign for "unknown": no name of a file has any.
                    'u' => {
                        let code = letters.as_str().get(..4).and_then(|hex| u32::from_str_radix(hex, 16).ok())?;
                        text.push(char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER));
                        letters = letters.as_str()[4..].chars();
                    }
                    other => text.push(other),
                },
                letter => text.push(letter),
            }
        }
        *rest = letters.as_str();
        Some(text)
    }
}

/// The SHA-256 of what is in a file, in lower case.
pub fn sha256(data: &[u8]) -> String {
    // The first bits of the fractions of the cube roots of the first 64 primes.
    #[rustfmt::skip]
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut state: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut mix = |block: &[u8; 64]| {
        let mut w = [0u32; 64];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let t1 = h.wrapping_add(s1).wrapping_add((e & f) ^ (!e & g)).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let t2 = s0.wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(t1), c, b, a, t1.wrapping_add(t2));
        }
        for (sum, part) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *sum = sum.wrapping_add(part);
        }
    };
    let (whole, rest) = data.as_chunks();
    whole.iter().for_each(&mut mix);
    let mut end = rest.to_vec();
    end.push(0x80);
    end.resize(if end.len() > 56 { 120 } else { 56 }, 0);
    end.extend((data.len() as u64 * 8).to_be_bytes());
    end.as_chunks().0.iter().for_each(&mut mix);
    state.iter().fold(String::with_capacity(64), |mut text, part| {
        let _ = write!(text, "{part:08x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SUM: &str = "f59129a0f284c282579f993fdf0d6537b1c1190253bd36feba6e43619502fdac";

    #[test]
    fn the_answer_of_github_is_understood() {
        let answer = format!(
            r#"{{"id": 1, "tag_name": "v1.10.2", "draft": false, "body": "\"quoted\" \u1ea2nh \\ [x] {{y}}\r\n", "author": {{"id": -1.5e3}},
            "assets": [{{"name": "SnapLite-1.10.2-windows-x64.exe", "size": 2387456, "digest": "sha256:{}", "uploader": {{"login": "a"}}}},
            {{"name": "old.zip", "digest": null}}, {{"name": "odd.zip", "digest": "sha256:12"}}], "empty": [], "none": {{}}}}"#,
            SUM.to_uppercase()
        );
        let release = Release::read(&answer).unwrap();
        assert_eq!(release.version, [1, 10, 2]);
        assert_eq!(release.files.len(), 1, "a file that cannot be checked is not offered");
        assert_eq!(release.file("SnapLite-1.10.2-windows-x64.exe").unwrap().sha256, SUM);
        assert!(release.file("snaplite-1.10.2-windows-x64.exe").is_none());
    }

    #[test]
    fn anything_else_is_no_release() {
        for answer in [
            "",
            "<html>",
            "{",
            "[]",
            r#"{"message": "API rate limit exceeded"}"#,
            r#"{"tag_name": "v1.2.3"}"#,
            r#"{"tag_name": "v1.2.3", "assets": []} more"#,
            r#"{"tag_name": "v1.2/../3", "assets": []}"#,
            r#"{"tag_name": "\u12"#,
        ] {
            assert_eq!(Release::read(answer), None, "{answer}");
        }
        assert_eq!(Json::read(&"[".repeat(100_000)), None);
    }

    #[test]
    fn versions_are_compared_by_their_numbers() {
        assert!(version_of("2.10.0") > version_of("2.9.9"));
        assert_eq!(version_of("2.0.0").map(text_of).as_deref(), Some("2.0.0"));
        for text in ["2.0", "2.0.0.1", "2.0.0-beta", "2.0.+1", "", "..", "2.0.9999999", " 2.0.0"] {
            assert_eq!(version_of(text), None, "{text}");
        }
    }

    #[test]
    fn sums_are_those_of_the_standard() {
        assert_eq!(sha256(b""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(sha256(b"abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        let two_blocks = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(sha256(two_blocks), "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1");
        assert_eq!(sha256(&[b'a'; 1_000_000]), "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0");
    }
}
