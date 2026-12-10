//! Produce redistributable HLF files from the upstream templates, including
//! the title index normally constructed by Far's mkhlf.awk.
use std::{env, fs, path::PathBuf};

fn main() {
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let far = PathBuf::from("old/far");
    println!("cargo:rerun-if-changed=old/far/vbuild.m4");
    let build = fs::read_to_string(far.join("vbuild.m4")).unwrap();
    let version = format!("3.0.{}.0", build.trim());
    for lang in ["Eng", "Rus", "Ger", "Pol", "Hun", "Ukr", "Cze", "Sky"] {
        let name = format!("Far{lang}.hlf");
        let input = far.join(format!("{name}.m4"));
        println!("cargo:rerun-if-changed={}", input.display());
        let raw = fs::read_to_string(input).unwrap();
        let (_, text) = raw.split_once('\n').expect("Far help template header");
        let text = text
            .replace("M4_MACRO_GET(FULLVERSION)", &version)
            .replace("M4_MACRO_GET(COPYRIGHTYEAR)", "2026");
        let mut index = Vec::new();
        let mut lines = text.lines().peekable();
        while let Some(line) = lines.next() {
            let Some(id) = line.strip_prefix('@') else {
                continue;
            };
            if id.contains('=') || id == "Index" {
                continue;
            }
            let Some(title) = lines
                .peek()
                .and_then(|l| l.strip_prefix('$'))
                .map(|t| t.trim_start_matches([' ', '^', '#']).trim_end_matches('#'))
            else {
                continue;
            };
            index.push((title, id));
        }
        index.sort_by_key(|(t, _)| t.to_lowercase());
        let links = index
            .iter()
            .map(|(title, id)| format!(" ~{title}~@{id}@"))
            .collect::<Vec<_>>()
            .join("\n");
        fs::write(out.join(name), text.replace("<%INDEX%>", &links)).unwrap();
    }
}
