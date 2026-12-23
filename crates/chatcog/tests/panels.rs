//! Checks the engine on real pages, in a plain Win32 window. It opens windows and takes a few minutes:
//! `cargo test -p chatcog --lib --test tasks` runs everything else.

#[cfg(windows)]
#[path = "panels/windows.rs"]
mod windows_pages;

#[cfg(windows)]
fn main() {
    std::process::exit(windows_pages::correr());
}

#[cfg(not(windows))]
fn main() {
    println!("panels: the pages are only for Windows, nothing was checked here");
}
