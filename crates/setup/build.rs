// The setup program carries the mod and GlideVK inside it. scripts/build.sh
// builds the mod first and says where it is.
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-env-changed=UNFATIGUED_MOD");
    println!("cargo:rerun-if-changed=setup.rc");
    println!("cargo:rerun-if-changed=setup.manifest");
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    if var("CARGO_CFG_TARGET_OS") != "windows" {
        return;
    }
    let root = format!("{}/../..", var("CARGO_MANIFEST_DIR"));
    let the_mod = var("UNFATIGUED_MOD");
    assert!(!the_mod.is_empty(), "run scripts/build.sh");
    println!("cargo:rerun-if-env-changed=UNFATIGUED_GLIDEVK_FILE");
    let glidevk = match var("UNFATIGUED_GLIDEVK_FILE") {
        file if file.is_empty() => format!("{root}/vendor/glidevk.dll"),
        file => file,
    };
    for file in [&the_mod, &glidevk] {
        println!("cargo:rerun-if-changed={file}");
    }
    println!("cargo:rustc-env=UNFATIGUED_MOD={the_mod}");
    println!("cargo:rustc-env=UNFATIGUED_GLIDEVK={glidevk}");
    // Modern controls, and no administrator prompt for its name.
    let resource = format!("{}/setup.o", var("OUT_DIR"));
    let done = Command::new("i686-w64-mingw32-windres")
        .args(["setup.rc", "-O", "coff", "-o", &resource])
        .status();
    assert!(done.is_ok_and(|status| status.success()), "windres failed");
    println!("cargo:rustc-link-arg-bins={resource}");
}
