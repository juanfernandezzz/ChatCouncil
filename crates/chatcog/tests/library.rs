//! Loads the example library as a program that is not written in Rust would, and unloads it twice: nothing of the
//! engine may stay behind. It opens a window, so `cargo test -p chatcog --lib --test tasks` leaves it out.

#[cfg(windows)]
#[path = "library/windows.rs"]
mod windows_library;

#[cfg(windows)]
fn main() {
    std::process::exit(windows_library::correr());
}

#[cfg(not(windows))]
fn main() {
    println!("library: the pages are only for Windows, nothing was checked here");
}
