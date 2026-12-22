//! Sets the size of `inbx`'s main-thread stack on Windows.

/// A debug build's `main` overflows Windows's default stack, most likely in
/// clap's derived builder for `Cmd`, so take the size Linux gives it. Set here,
/// not in `.cargo/config.toml`: Cargo ignores that file's `rustflags` when
/// `RUSTFLAGS` is set, as CI sets it.
const MAIN_STACK_BYTES: u32 = 8 * 1024 * 1024;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // The target's OS and env, not the host's, so cross builds are right.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    // `gnu` covers both `*-windows-gnu` and `*-windows-gnullvm`.
    let arg = if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        format!("/STACK:{MAIN_STACK_BYTES}")
    } else {
        format!("-Wl,--stack,{MAIN_STACK_BYTES}")
    };
    println!("cargo:rustc-link-arg-bins={arg}");
}
