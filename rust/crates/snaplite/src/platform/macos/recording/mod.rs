//! Videos and GIFs of the screen. The app that waits in the menu bar only starts a recorder, a second process of the same program,
//! and talks to it: nothing of video is in its memory.

mod audio;
#[cfg(test)]
mod bench;
mod clicks;
mod converter;
pub mod countdown;
mod discard;
mod pointer;
pub mod recorder;
mod session;
mod source;
mod tip;
mod writer;
