//! ChatCOG drives the web pages of AI chats: it opens them, writes in them, reads their answers and sends only what a
//! person confirmed. It knows nothing about the app that uses it.

pub mod json;
pub mod specs;
pub mod text;

pub use text::Text;
