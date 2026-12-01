fn main() {
    // libgtk4-layer-shell.so must appear before libwayland-client.so in DT_NEEDED
    // so its Wayland symbol interposition works without LD_PRELOAD.
    println!(
        "cargo:rustc-link-arg-bins=-Wl,--push-state,--no-as-needed,-lgtk4-layer-shell,--pop-state"
    );
}
