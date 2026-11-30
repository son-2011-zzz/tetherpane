use std::{env, io};

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-changed=assets/tetherpane.ico");
    println!("cargo:rerun-if-changed=assets/tetherpane.manifest");
    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon("assets/tetherpane.ico")
            .set_manifest_file("assets/tetherpane.manifest")
            .set("ProductName", "TetherPane")
            .set("FileDescription", "TetherPane Desktop App")
            .set("CompanyName", "TetherPane")
            .set("LegalCopyright", "Copyright (c) 2026 TetherPane")
            .compile()?;
    }
    Ok(())
}
