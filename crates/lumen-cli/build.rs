use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let output = Command::new("clang")
        .arg("--print-resource-dir")
        .output()
        .expect("clang is needed to link on macOS");
    let resources = String::from_utf8(output.stdout).expect("clang prints a UTF-8 path");
    println!(
        "cargo:rustc-link-arg-bins={}/lib/darwin/libclang_rt.osx.a",
        resources.trim()
    );
}
