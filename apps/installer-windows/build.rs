use std::{
    env, fs,
    io::{self, Write},
    path::PathBuf,
};

use flate2::{write::GzEncoder, Compression};
use sha2::{Digest, Sha256};

const ICON: &str = "../desktop-windows/assets/tetherpane.ico";
const STUB: &[u8] = b"TetherPane installer test payload\n";

fn main() -> io::Result<()> {
    println!("cargo:rerun-if-env-changed=TETHERPANE_APP_EXE");
    println!("cargo:rerun-if-env-changed=TETHERPANE_INSTALLER_ALLOW_STUB");
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=tetherpane-setup.manifest");

    let workspace = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    let candidates = match env::var_os("TETHERPANE_APP_EXE") {
        Some(path) => vec![workspace.join(path)],
        None => vec![
            workspace.join("target/release/TetherPane.exe"),
            workspace.join("dist/TetherPane.exe"),
        ],
    };
    let mut payload = None;
    for path in candidates {
        println!("cargo:rerun-if-changed={}", path.display());
        match fs::read(path) {
            Ok(bytes) if is_app_executable(&bytes) => {
                payload = Some(bytes);
                break;
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    if payload.is_none()
        && env::var("PROFILE").as_deref() == Ok("release")
        && env::var("TETHERPANE_INSTALLER_ALLOW_STUB").as_deref() != Ok("1")
    {
        panic!("No valid TetherPane.exe for the installer. Run `cargo build --release -p tetherpane-desktop` first or set TETHERPANE_APP_EXE to that executable.");
    }
    let is_stub = payload.is_none();
    let payload = payload.as_deref().unwrap_or(STUB);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let mut gzip = GzEncoder::new(
        fs::File::create(out.join("tetherpane_payload.gz"))?,
        Compression::default(),
    );
    gzip.write_all(payload)?;
    gzip.finish()?;
    fs::write(
        out.join("payload.rs"),
        format!(
            "pub const LENGTH: u64 = {};\npub const SHA256: &str = \"{:x}\";\npub const IS_STUB: bool = {is_stub};\n",
            payload.len(),
            Sha256::digest(payload),
        ),
    )?;

    if env::var_os("CARGO_CFG_WINDOWS").is_some() {
        winresource::WindowsResource::new()
            .set_icon(ICON)
            .set_manifest_file("tetherpane-setup.manifest")
            .set("ProductName", "TetherPane Setup")
            .set("FileDescription", "TetherPane Windows Installer")
            .set("CompanyName", "TetherPane")
            .compile()?;
    }
    Ok(())
}

fn is_app_executable(bytes: &[u8]) -> bool {
    if bytes.len() < 1_000_000 || !bytes.starts_with(b"MZ") {
        return false;
    }
    let offset = u32::from_le_bytes(bytes[0x3c..0x40].try_into().unwrap()) as usize;
    bytes
        .get(offset..)
        .is_some_and(|header| header.starts_with(b"PE\0\0"))
}
