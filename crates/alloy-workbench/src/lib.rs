//! What the programs that work beside the code share: the command lines and the
//! desktop app.
//!
//! Each of them is a front end. It reads a catalogue on one computer, and mostly
//! a codebase too, and talks to no server. This library finds both, reads the
//! catalogue at a commit through the user's cache or as its files are on disk,
//! saves edits to the files of both, finds an intent by what a person typed,
//! and reads the settings a person wrote. It also says how the answer of
//! a command leaves the program. How an intent stands, and which projects a
//! codebase has, is for `alloy-graph` to say. What a front end does, prints and
//! shows is for the front end itself.
//!
//! What it takes from outside goes through a [`computer::Computer`], which a front end
//! passes in.
mod answer;
mod author;
pub mod catalogue;
mod common;
pub mod computer;
mod error;
pub mod names;
pub mod session;
pub mod settings;

pub use answer::{Answer, Printed, finish};
pub use common::{Common, Folder, Folders, Places};
pub use error::{Error, SettingsProblem};
pub use names::{NameError, Names, key};
pub use session::{Edit, Reading, Session};
pub use settings::Settings;
