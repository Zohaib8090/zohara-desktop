//! The library that makes a window a bar must be loaded before the Wayland client library, or bars come up as ordinary
//! windows (gtk4-layer-shell's own rule). Naming it here, for the program itself, puts it first.
fn main() {
    println!("cargo::rustc-link-lib=dylib=gtk4-layer-shell");
    println!("cargo::rerun-if-changed=build.rs");
}
