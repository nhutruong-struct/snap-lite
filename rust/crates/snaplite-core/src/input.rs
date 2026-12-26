//! Keys and mouse pointers, without the numbers that each system has for them.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A capital letter or a digit, as printed on the key.
    Char(char),
    /// F1 to F24.
    F(u8),
    Escape,
    Enter,
    Space,
    Backspace,
    Delete,
    Insert,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    PrintScreen,
    Pause,
    ScrollLock,
}

/// What is held down with a key. `command` is the key for shortcuts: Ctrl on Windows and Linux, ⌘ on a Mac.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub command: bool,
    pub shift: bool,
}

impl Held {
    pub const NONE: Held = Held { command: false, shift: false };
    pub const COMMAND: Held = Held { command: true, shift: false };
    pub const SHIFT: Held = Held { command: false, shift: true };
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Cursor {
    #[default]
    Arrow,
    /// None at all, where SnapLite paints one itself.
    None,
    Cross,
    Hand,
    Move,
    SizeNS,
    SizeWE,
    /// From the top left to the bottom right.
    SizeNWSE,
    SizeNESW,
    Text,
}
