//! Which key was pressed when a program for typing Vietnamese has changed it, such as OpenKey.
//!
//! Such a program does not know that SnapLite wants a key and not a text. After `A` and `R`, in the order of Telex, it takes away the `R`,
//! and sends a backspace and an `ả` instead. Even a `W` alone comes as `ư`.

/// The letters that Telex makes: in each row the one without a tone, then those with the tones of [`TONES`]; and the key for the row.
const LETTERS: [(&str, Option<char>); 12] = [
    ("aàảãáạ", None),
    ("ăằẳẵắặ", Some('W')),
    ("âầẩẫấậ", Some('A')),
    ("eèẻẽéẹ", None),
    ("êềểễếệ", Some('E')),
    ("iìỉĩíị", None),
    ("oòỏõóọ", None),
    ("ôồổỗốộ", Some('O')),
    ("ơờởỡớợ", Some('W')),
    ("uùủũúụ", None),
    ("ưừửữứự", Some('W')),
    ("yỳỷỹýỵ", None),
];
const TONES: [char; 5] = ['F', 'R', 'X', 'S', 'J'];

/// The keys that a text needs besides its plain letters, those for tones first.
fn marks(text: &str) -> Vec<char> {
    let small: Vec<char> = text.chars().flat_map(char::to_lowercase).collect();
    let found = |c: char| LETTERS.iter().find_map(|(row, key)| Some((row.chars().position(|x| x == c)?, *key)));
    let tones = small.iter().filter_map(|&c| TONES.get(found(c)?.0.checked_sub(1)?).copied());
    let shapes = small.iter().filter_map(|&c| if c == 'đ' { Some('D') } else { found(c)?.1 });
    tones.chain(shapes).collect()
}

/// Finds the keys behind what comes instead of them.
#[derive(Default)]
pub struct Composed {
    before: Vec<char>,
}

impl Composed {
    /// The key that made this out of what was there: a capital letter. `None` if it has nothing to do with Vietnamese.
    pub fn key(&mut self, text: &str) -> Option<char> {
        let now = marks(text);
        let mut before = std::mem::replace(&mut self.before, now.clone());
        // What was there already did not come from this key.
        let is_new = |mark: &char| before.iter().position(|b| b == mark).map(|at| before.swap_remove(at)).is_none();
        let new: Vec<char> = now.iter().copied().filter(is_new).collect();
        // The same key once more takes the mark away and leaves the letter: `ả` and `R` is `ar`.
        let last = text.chars().next_back().filter(char::is_ascii_alphabetic).map(|c| c.to_ascii_uppercase());
        let is_undone = !before.is_empty() || now.is_empty();
        new.first().copied().or(last.filter(|_| is_undone)).or(now.first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What comes one after the other, and the keys behind it.
    fn keys(texts: &[&str]) -> String {
        let mut composed = Composed::default();
        texts.iter().map(|t| composed.key(t).unwrap_or('?')).collect()
    }

    #[test]
    fn a_tool_after_another_is_found() {
        assert_eq!(keys(&["ả"]), "R"); // arrow, box
        assert_eq!(keys(&["ẻ"]), "R"); // ellipse, box
        assert_eq!(keys(&["â", "ẩ"]), "AR");
        assert_eq!(keys(&["ả", "ẩ"]), "RA");
        assert_eq!(keys(&["Ả"]), "R");
    }

    #[test]
    fn the_same_key_again_takes_the_mark_away() {
        assert_eq!(keys(&["â", "aa"]), "AA");
        assert_eq!(keys(&["ả", "ar"]), "RR");
        assert_eq!(keys(&["â", "ẩ", "âr"]), "ARR");
        assert_eq!(keys(&["ư", "w"]), "WW");
    }

    #[test]
    fn after_a_click_it_begins_anew() {
        assert_eq!(keys(&["ả", "ả", "ê", "ê"]), "RREE");
    }

    #[test]
    fn a_tone_goes_to_the_letter_where_it_belongs() {
        assert_eq!(keys(&["ảl", "ál", "ươ"]), "RSW");
    }

    #[test]
    fn other_characters_are_no_key() {
        assert_eq!(keys(&["\u{202F}", "", "ф", "あ"]), "????");
    }

    #[test]
    fn every_letter_is_there_once() {
        let mut all: Vec<char> = LETTERS.iter().flat_map(|(row, _)| row.chars()).collect();
        assert_eq!(all.len(), 12 * 6);
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), 12 * 6);
    }
}
