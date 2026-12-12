//! What the command lines that work beside the code share.
//!
//! Such a command line reads a codebase and a catalogue on one computer, and
//! talks to no server. This library finds both, reads the catalogue at a commit
//! through the user's cache, finds an intent by what a person typed, and reads
//! the settings a person wrote. It also says how an answer leaves the program. How an intent stands, and which ecosystems a
//! codebase belongs to, is for `alloy-graph` to say. What a command does and
//! prints is for the command line itself.
mod answer;
pub mod catalogue;
mod common;
pub mod names;
pub mod session;
pub mod settings;

pub use answer::{Answer, finish};
pub use common::Common;
pub use names::{Names, key};
pub use session::{Edit, Session};
pub use settings::Settings;
