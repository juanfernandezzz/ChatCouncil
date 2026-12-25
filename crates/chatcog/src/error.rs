//! What can go wrong in the engine, one variant per cause; each program writes its own texts.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

/// Why something in the engine failed. The Display text is for logs, not for the person.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Windows, the browser or the file system refused; carries their own message.
    System { message: String },
    /// The other side of a wait went away without answering.
    Dropped,
    /// The answer of this wait was already taken.
    AlreadyTaken,
    /// The page did not finish loading in time.
    NavigateTimeout { url: String, wait: Duration },
    /// The page did not finish reloading in time.
    ReloadTimeout { wait: Duration },
    /// The address signs out, so it was not opened.
    SignOutBlocked { url: String },
    /// A script got no answer in time.
    ScriptTimeout { wait: Duration },
    /// The page script did not finish an operation in time.
    OperationTimeout { operation: String, wait: Duration },
    /// The page script has no such operation.
    UnknownOperation { operation: String },
    /// The page script could not be loaded in the page.
    PageScriptNotLoaded { answer: String },
    /// One of the scripts that go with the page script could not be loaded.
    ScriptNotLoaded { script: String, answer: String },
    /// The page script did not take a request.
    RequestRejected { answer: String },
    /// The page script could not read a request as JSON.
    RequestNotJson { message: String },
    /// One of the scripts that go with the page script was asked for something it does not do.
    RequestUnknown { operation: String },
    /// The page script no longer knows a request.
    RequestLost { id: String },
    /// The page script answered something that is not JSON.
    AnswerNotJson { answer: String },
    /// An exception in the page, with its own message.
    Page { message: String },
    /// The page script was gone when it was time to send; nothing was sent.
    SendWithoutPageScript,
    /// The page script was gone when it was time to read.
    ReadWithoutPageScript,
    /// The page script did not say whether it wrote the text.
    WriteUnconfirmed { answer: String },
    /// The page script did not say whether it sent the message.
    SendUnconfirmed { answer: String },
    /// The page shows its own failure instead of an answer.
    PageFailure { shown: String },
    /// The person's message was not found, so there is no telling where the answer starts.
    UserMessageNotFound,
    /// The report is in an iframe that could not be read.
    ReportUnreadable { id: String, frame: String },
    /// The iframe gave no answer in time.
    FrameTimeout { wait: Duration },
    /// The iframe did not run the script.
    FrameScript { message: String },
    /// The iframe answered something that is not JSON.
    FrameNotJson { answer: String },
    /// A DevTools method got no answer in time.
    DevToolsTimeout { method: String, wait: Duration },
    /// The browser did not take a DevTools method.
    DevToolsCall { message: String },
    /// A DevTools method failed.
    DevTools { message: String },
    /// The picture of the page did not arrive in time.
    PreviewTimeout { wait: Duration },
    /// There is no memory stream for the picture of the page.
    PreviewStream,
    /// The picture of the page failed.
    Preview { message: String },
    /// Erasing the profile did not finish in time.
    ForgetTimeout { wait: Duration },
    /// Erasing the profile failed.
    Forget { message: String },
    /// Only allowed on a browser opened with test pages.
    TestPagesOnly,
    /// In a test, the page did not say its host in time.
    NoHost,
    /// In a test, sending is only allowed on the test pages.
    SendOnTestPagesOnly { host: String },
    /// The address has no scheme or no host.
    BadAddress { url: String },
    /// Only `https:` addresses and `about:blank` can be opened.
    AddressNotAllowed { url: String },
    /// There is no open panel with that id.
    PanelClosed,
    /// The new chat did not become empty, or did not stay so.
    ChatNotEmpty,
    /// The file to attach does not exist.
    FileMissing { path: PathBuf },
    /// The page has no composer to drop the files on.
    NoComposer,
    /// The folder for the files of an answer could not be created.
    Folder { path: PathBuf, message: String },
    /// Windows did not give the browser's command line.
    CommandLine { status: i32 },
}

// Solo lo usa lo que toca una página.
#[cfg(windows)]
impl Error {
    pub(crate) fn system(e: impl ToString) -> Error {
        Error::System {
            message: e.to_string(),
        }
    }

    /// The error of a failure code from a page script: `code` or `code:data`. Anything else is the page's own message.
    pub(crate) fn from_page(code: String) -> Error {
        let (name, data) = code.split_once(':').unwrap_or((&code, ""));
        let data = data.to_string();
        match name {
            "send-without-page-script" => Error::SendWithoutPageScript,
            "read-without-page-script" => Error::ReadWithoutPageScript,
            "user-message-not-found" => Error::UserMessageNotFound,
            "page-failure" => Error::PageFailure { shown: data },
            "unknown-operation" => Error::UnknownOperation { operation: data },
            "unknown-request" => Error::RequestLost { id: data },
            _ => Error::Page { message: code },
        }
    }

    /// The error of a request that was not taken: `error:code:data`. `raw` is the answer as it came.
    pub(crate) fn from_request(answer: Option<&str>, raw: String) -> Error {
        let code = answer.and_then(|a| a.strip_prefix("error:"));
        match code.and_then(|c| c.split_once(':')) {
            Some(("not-json", m)) => Error::RequestNotJson { message: m.into() },
            Some(("unknown-operation", o)) => Error::RequestUnknown {
                operation: o.into(),
            },
            _ => Error::RequestRejected { answer: raw },
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::System { message } | Error::Page { message } => f.write_str(message),
            Error::Dropped => f.write_str("the wait ended without an answer"),
            Error::AlreadyTaken => f.write_str("the answer was already taken"),
            Error::NavigateTimeout { url, wait } => {
                write!(f, "{url} did not load in {wait:?}")
            }
            Error::ReloadTimeout { wait } => write!(f, "the page did not reload in {wait:?}"),
            Error::SignOutBlocked { url } => write!(f, "{url} signs out: it was not opened"),
            Error::ScriptTimeout { wait } => write!(f, "a script got no answer in {wait:?}"),
            Error::OperationTimeout { operation, wait } => {
                write!(f, "page script, {operation}: no result in {wait:?}")
            }
            Error::UnknownOperation { operation } | Error::RequestUnknown { operation } => {
                write!(f, "the page script has no operation {operation}")
            }
            Error::PageScriptNotLoaded { answer } => {
                write!(f, "the page script did not load: {answer}")
            }
            Error::ScriptNotLoaded { script, answer } => {
                write!(f, "{script} did not load: {answer}")
            }
            Error::RequestRejected { answer } => {
                write!(f, "the page script did not take the request: {answer}")
            }
            Error::RequestNotJson { message } => {
                write!(f, "the page script could not read the request: {message}")
            }
            Error::RequestLost { id } => write!(f, "the page script does not know request {id}"),
            Error::AnswerNotJson { answer } => {
                write!(
                    f,
                    "the page script answered something that is not JSON: {answer}"
                )
            }
            Error::SendWithoutPageScript => {
                f.write_str("the page script is not loaded: nothing was sent")
            }
            Error::ReadWithoutPageScript => {
                f.write_str("the page script is not loaded: nothing was read")
            }
            Error::WriteUnconfirmed { answer } => {
                write!(f, "the page script did not confirm the text: {answer}")
            }
            Error::SendUnconfirmed { answer } => {
                write!(f, "the page script did not confirm the sending: {answer}")
            }
            Error::PageFailure { shown } => {
                write!(f, "the page shows \"{shown}\" instead of the answer")
            }
            Error::UserMessageNotFound => f.write_str("the person's message was not found"),
            Error::ReportUnreadable { id, frame } => {
                write!(
                    f,
                    "{id}: the report is in an iframe ({frame}) that could not be read"
                )
            }
            Error::FrameTimeout { wait } => write!(f, "the iframe gave no answer in {wait:?}"),
            Error::FrameScript { message } => {
                write!(f, "the iframe did not run the script: {message}")
            }
            Error::FrameNotJson { answer } => {
                write!(
                    f,
                    "the iframe answered something that is not JSON: {answer}"
                )
            }
            Error::DevToolsTimeout { method, wait } => {
                write!(f, "DevTools {method} got no answer in {wait:?}")
            }
            Error::DevToolsCall { message } => {
                write!(f, "the browser did not take the DevTools method: {message}")
            }
            Error::DevTools { message } => write!(f, "DevTools failed: {message}"),
            Error::PreviewTimeout { wait } => {
                write!(f, "the picture of the page did not arrive in {wait:?}")
            }
            Error::PreviewStream => f.write_str("no memory stream for the picture of the page"),
            Error::Preview { message } => {
                write!(f, "the picture of the page failed: {message}")
            }
            Error::ForgetTimeout { wait } => {
                write!(f, "the profile was not erased in {wait:?}")
            }
            Error::Forget { message } => write!(f, "the profile was not erased: {message}"),
            Error::TestPagesOnly => f.write_str("only allowed with test pages"),
            Error::NoHost => f.write_str("the page did not say its host"),
            Error::SendOnTestPagesOnly { host } => {
                write!(f, "a test only sends on the test pages, not on {host}")
            }
            Error::BadAddress { url } => write!(f, "{url} has no scheme or no host"),
            Error::AddressNotAllowed { url } => {
                write!(
                    f,
                    "{url} is neither https: nor about:blank: it was not opened"
                )
            }
            Error::PanelClosed => f.write_str("the panel is not open"),
            Error::ChatNotEmpty => f.write_str("the new chat did not stay empty"),
            Error::FileMissing { path } => write!(f, "{} does not exist", path.display()),
            Error::NoComposer => f.write_str("the page has no composer"),
            Error::Folder { path, message } => {
                write!(f, "{} could not be created: {message}", path.display())
            }
            Error::CommandLine { status } => {
                write!(f, "the browser's command line was not read: {status:#x}")
            }
        }
    }
}

impl std::error::Error for Error {}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_page_code_becomes_its_variant_and_the_rest_stays_as_the_page_said_it() {
        let de = |c: &str| Error::from_page(c.into());
        assert_eq!(de("user-message-not-found"), Error::UserMessageNotFound);
        assert_eq!(
            de("page-failure:Error: algo"),
            Error::PageFailure {
                shown: "Error: algo".into()
            }
        );
        let propio = "Failed to execute 'x': no";
        assert_eq!(
            de(propio),
            Error::Page {
                message: propio.into()
            }
        );
        assert_eq!(
            Error::from_request(Some("error:not-json:a: b"), String::new()),
            Error::RequestNotJson {
                message: "a: b".into()
            }
        );
        assert_eq!(
            Error::from_request(None, "undefined".into()),
            Error::RequestRejected {
                answer: "undefined".into()
            }
        );
    }
}
