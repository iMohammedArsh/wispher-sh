fn main() {
    build_system_audio();
    link_clang_runtime();
    tauri_build::build()
}

/// The Core Audio process tap (call audio for meetings) is a small Objective-C
/// file: the API takes Objective-C objects and block callbacks.
fn build_system_audio() {
    const SOURCE: &str = "src/platform/macos/system_audio.m";
    println!("cargo:rerun-if-changed={SOURCE}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    cc::Build::new().file(SOURCE).flag("-fobjc-arc").compile("hams_system_audio");
    println!("cargo:rustc-link-lib=framework=CoreAudio");
    println!("cargo:rustc-link-lib=framework=Foundation");
}

/// whisper.cpp's Metal backend uses `@available(...)`. When the deployment
/// target is older than the SDK, clang lowers that to `__isPlatformVersionAtLeast`,
/// which lives in clang's compiler runtime. rustc links with `-nodefaultlibs`,
/// so pull that runtime in explicitly.
fn link_clang_runtime() {
    let target = std::env::var("TARGET").unwrap_or_default();
    // `@available` in the system audio tap needs it too, with or without whisper.
    if !target.contains("apple-darwin") {
        return;
    }
    let Ok(output) = std::process::Command::new("clang").arg("--print-runtime-dir").output() else { return };
    let dir = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !dir.is_empty() && std::path::Path::new(&dir).join("libclang_rt.osx.a").exists() {
        println!("cargo:rustc-link-search=native={dir}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}
