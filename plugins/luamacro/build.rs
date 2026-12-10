use std::{collections::BTreeSet, env, fs, path::PathBuf};

fn main() {
    let lua = lua_src::Build::new().build(lua_src::Lua51);
    let upstream = PathBuf::from("../../old/plugins/luamacro");
    let lpeg = upstream.join("luafar/LPeg");
    let mut parser = cc::Build::new();
    parser
        .include(lua.include_dir())
        .include(&lpeg)
        .include("../include")
        .define("INT64", "int64_t")
        .define("UINT64", "uint64_t")
        .file(upstream.join("luafar/lf_bit64.c"))
        .warnings(false);
    for file in [
        "lpcap.c",
        "lpcode.c",
        "lpcset.c",
        "lpprint.c",
        "lptree.c",
        "lpvm.c",
    ] {
        parser.file(lpeg.join(file));
    }
    // Bind the exact enum values used by the pinned scripts from the public Far SDK.
    let mut flags = BTreeSet::new();
    for name in [
        "luamacro.lua",
        "utils.lua",
        "keymacro.lua",
        "api.lua",
        "mbrowser.lua",
    ] {
        let text = fs::read_to_string(upstream.join(name)).unwrap();
        for part in text.split("F.").skip(1) {
            let flag: String = part
                .chars()
                .take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_')
                .collect();
            if flag.len() > 1 {
                flags.insert(flag);
            }
        }
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(
        out.join("flags.inc"),
        flags
            .iter()
            .map(|s| format!("FLAG({s});\n"))
            .collect::<String>(),
    )
    .unwrap();
    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .include(lua.include_dir())
        .include(out)
        .include("../include")
        .include("../../old/plugins/common/unicode")
        .file("bridge.cpp")
        .compile("luafar_linux");
    parser.compile("upstream_lpeg");
    lua.print_cargo_metadata();
    println!("cargo:rerun-if-changed=bridge.cpp");
    println!("cargo:rerun-if-changed={}", upstream.display());
    println!("cargo:rerun-if-changed=../../old/plugins/common/unicode/plugin.hpp");
    println!("cargo:rerun-if-changed=../include");
}
