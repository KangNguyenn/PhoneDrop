fn main() {
    // Ensure libgtk4-layer-shell is placed as the FIRST DT_NEEDED entry in the
    // binary ahead of libgtk-4 and libwayland-client without turning off
    // --as-needed for all remaining libraries.
    println!("cargo:rustc-link-arg-bins=-Wl,--push-state,--no-as-needed");
    println!("cargo:rustc-link-arg-bins=-lgtk4-layer-shell");
    println!("cargo:rustc-link-arg-bins=-Wl,--pop-state");
    println!("cargo:rerun-if-changed=build.rs");
}
