//! The debug host as its own executable, for the integration tests: what
//! `fennec.exe debug-host` runs, without the app around it.

#[cfg(windows)]
fn main() {
    std::process::exit(fennec_debug::host::run());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("the debug host is Windows only");
    std::process::exit(2);
}
