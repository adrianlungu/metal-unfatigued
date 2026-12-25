// Exports every function GlideVK does (exports.txt). Each one is a jump to
// GlideVK's own, except those the mod replaces, which src/glide.rs defines.
use std::fmt::Write;

const REPLACED: [(&str, &str); 3] = [
    ("grSstWinOpen", "mu_win_open"),
    ("grBufferSwap", "mu_buffer_swap"),
    ("grClipWindow", "mu_clip_window"),
];

fn main() {
    println!("cargo:rerun-if-changed=exports.txt");
    let var = |name| std::env::var(name).unwrap();
    let out = var("OUT_DIR");
    let names: Vec<_> = include_str!("exports.txt").lines().collect();

    let mut def = String::from("EXPORTS\n");
    let mut code = String::new();
    for (index, name) in names.iter().enumerate() {
        let plain = name.trim_start_matches('_').split('@').next().unwrap();
        match REPLACED.iter().find(|(replaced, _)| *replaced == plain) {
            Some((_, ours)) => writeln!(def, "    {name} = {ours}").unwrap(),
            None => {
                writeln!(def, "    {name} = mu_forward_{index}").unwrap();
                writeln!(
                    code,
                    ".globl _mu_forward_{index}\n_mu_forward_{index}:\n\
                     cmp dword ptr [_MU_TARGETS + {at}], 0\n jne 2f\n\
                     pushad\n call _mu_resolve\n popad\n\
                     2: jmp dword ptr [_MU_TARGETS + {at}]",
                    at = index * 4
                )
                .unwrap();
            }
        }
    }
    let list: String = names.iter().map(|name| format!("c\"{name}\",")).collect();
    std::fs::write(format!("{out}/forward.s"), code).unwrap();
    std::fs::write(
        format!("{out}/names.rs"),
        format!("pub static NAMES: [&CStr; {}] = [{list}];\n", names.len()),
    )
    .unwrap();
    let path = format!("{out}/exports.def");
    std::fs::write(&path, def).unwrap();
    if var("CARGO_CFG_TARGET_OS") == "windows" {
        println!("cargo:rustc-cdylib-link-arg={path}");
    }
}
