fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // ONNX Runtime (the `conformer` feature) and whisper.cpp use `@available(...)`,
    // which needs clang's compiler runtime; rustc links with `-nodefaultlibs`.
    // `src-tauri/build.rs` does the same for the desktop app.
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("apple-darwin") || std::env::var_os("CARGO_FEATURE_CONFORMER").is_none() {
        return;
    }
    let Ok(output) = std::process::Command::new("clang").arg("--print-runtime-dir").output() else { return };
    let dir = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !dir.is_empty() && std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
        println!("cargo:rustc-link-search=native={dir}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}
