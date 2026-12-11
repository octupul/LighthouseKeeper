#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod windows_app;

#[cfg(windows)]
fn main() {
    windows_app::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("The Lighthouse Keeper tray app currently supports Windows only.");
    std::process::exit(1);
}
