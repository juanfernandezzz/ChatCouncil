//! ChatCOG drives the web pages of AI chats: it opens them, writes in them, reads their answers and sends only what a
//! person confirmed. It knows nothing about the app that uses it.

mod error;
#[cfg(windows)]
mod gateway;
pub mod json;
#[cfg(windows)]
mod panel;
mod reply;
pub mod specs;
mod tasks;
pub mod text;
#[cfg(windows)]
mod windows;

pub use error::Error;
#[cfg(windows)]
pub use gateway::{Chat, Gateway, NotSent, PendingSend, SendOutcome};
#[cfg(windows)]
pub use panel::{
    AnswerFile, BROWSER_SWITCHES, Browser, BrowserOptions, ErrorEnvio, FileProblem, Finish,
    MAX_FILES, OPERACIONES, Origin, POLL_EVERY, PageState, Panel, PasteError, Pasted, Reading,
    SCRIPT_TIMEOUT, TEST_HOSTS, sondear,
};
pub use reply::{Reply, ReplySender, channel, shutdown, sleep};
pub use tasks::Tasks;
pub use text::{Text, join, only_adds_spaces};
#[cfg(windows)]
pub use wry::raw_window_handle;
