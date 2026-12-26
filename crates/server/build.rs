//! Puts the built web interface into the program.

use std::{
    env,
    error::Error,
    fmt::Write,
    fs, io,
    path::{Path, PathBuf},
};

const COMPRESSED: &str = "br";

fn main() -> Result<(), Box<dyn Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    println!("cargo::rerun-if-changed={}", root.display());
    if !root.join("index.html").is_file() {
        return Err("The web interface is missing. Run `tools/web build` first.".into());
    }
    let mut files = files_in(&root)?;
    files.sort();
    let table = table_of(&root, &files)?;
    let target = PathBuf::from(env::var("OUT_DIR")?).join("web_files.rs");
    Ok(fs::write(target, table)?)
}

fn files_in(folder: &Path) -> io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            files.extend(files_in(&path)?);
        } else {
            files.push(path);
        }
    }
    Ok(files)
}

fn table_of(root: &Path, files: &[PathBuf]) -> Result<String, Box<dyn Error>> {
    let mut table = String::from("static FILES: &[File] = &[\n");
    for file in files.iter().filter(|file| !is_compressed(file)) {
        let path = format!("/{}", file.strip_prefix(root)?.display());
        let plain = file.canonicalize()?;
        let compressed = PathBuf::from(format!("{}.{COMPRESSED}", plain.display()));
        let compressed = if compressed.is_file() {
            format!("Some({})", contents_of(&compressed))
        } else {
            "None".to_owned()
        };
        let plain = contents_of(&plain);
        writeln!(
            table,
            "File {{ path: {path:?}, plain: {plain}, compressed: {compressed} }},"
        )?;
    }
    table.push_str("];\n");
    Ok(table)
}

fn contents_of(file: &Path) -> String {
    let path = file.display().to_string();
    format!("include_bytes!({path:?})")
}

fn is_compressed(file: &Path) -> bool {
    file.extension().is_some_and(|kind| kind == COMPRESSED)
}
