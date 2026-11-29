use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

fn collect_python(dir: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    println!("cargo:rerun-if-changed={}", dir.display());
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let kind = entry.file_type()?;
        if kind.is_dir() && entry.file_name() != "__pycache__" {
            collect_python(&path, files)?;
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "py") {
            println!("cargo:rerun-if-changed={}", path.display());
            files.push(path);
        }
    }
    Ok(())
}

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=assets/tetherpane.ico");
    println!("cargo:rerun-if-changed=assets/tetherpane.manifest");
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/tetherpane.ico")
            .set_manifest_file("assets/tetherpane.manifest")
            .set("ProductName", "TetherPane")
            .set("FileDescription", "TetherPane Desktop Host & AI Bridge")
            .set("CompanyName", "TetherPane")
            .set("LegalCopyright", "Copyright (c) 2026 TetherPane")
            .compile()?;
    }

    let source = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .join("../voice-agent-bridge")
        .canonicalize()?;
    let mut files = Vec::new();
    collect_python(&source.join("tetherpane_bridge"), &mut files)?;
    files.sort();
    let mut generated = String::from("pub const BRIDGE_FILES: &[(&str, &[u8])] = &[\n");
    for path in files {
        let relative = path
            .strip_prefix(&source)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        generated.push_str(&format!("    ({relative:?}, include_bytes!({path:?})),\n"));
    }
    generated.push_str("];\n");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("embedded_bridge.rs"),
        generated,
    )
}
