//! Bundle the mdBook's indexed Markdown, not the generated website.

use std::{env, fs, path::PathBuf};

fn main() {
    let root = PathBuf::from("../docs/src");
    println!("cargo:rerun-if-changed=../docs/src");
    let index = fs::read_to_string(root.join("SUMMARY.md")).expect("read mdBook index");
    let mut chapters = Vec::new();
    for line in index
        .lines()
        .map(str::trim)
        .filter(|s| s.starts_with("- ["))
    {
        // The book uses one inline chapter link per bullet, sometimes with a trailing note.
        let (_, link) = line.split_once("](").expect("expected inline chapter link");
        let (path, _) = link.split_once(')').expect("unterminated chapter link");
        let id = path.strip_prefix("./").unwrap_or(path);
        assert!(
            std::path::Path::new(id)
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                && id.split('/').all(|part| !matches!(part, "" | "." | ".."))
                && !id.contains([':', '\\']),
            "invalid mdBook chapter: {id}"
        );
        let text = fs::read_to_string(root.join(id)).unwrap_or_else(|e| panic!("{id}: {e}"));
        chapters.push((id, text));
    }
    assert!(!chapters.is_empty(), "no chapters in mdBook index");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("chapters.rs"), format!("&{chapters:?}")).expect("write embedded manual");
}
