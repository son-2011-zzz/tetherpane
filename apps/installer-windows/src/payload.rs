use std::{
    fs::File,
    io::{self, Read, Write},
    path::Path,
};

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};

include!(concat!(env!("OUT_DIR"), "/payload.rs"));

const GZIP: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/tetherpane_payload.gz"));

pub fn extract(mut output: impl Write) -> io::Result<()> {
    let written = io::copy(&mut GzDecoder::new(GZIP).take(LENGTH + 1), &mut output)?;
    if written != LENGTH {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Payload size mismatch",
        ));
    }
    output.flush()
}

pub fn verify(path: &Path) -> io::Result<()> {
    let mut file = File::open(path)?;
    let mut sha = Sha256::new();
    let length = io::copy(&mut file, &mut sha)?;
    if length != LENGTH || format!("{:x}", sha.finalize()) != SHA256 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Payload SHA-256 mismatch",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_gzip_round_trips_to_expected_bytes() {
        let mut bytes = Vec::new();
        extract(&mut bytes).unwrap();
        assert_eq!(bytes.len() as u64, LENGTH);
        if IS_STUB {
            assert_eq!(bytes, b"TetherPane installer test payload\n");
        } else {
            assert!(bytes.starts_with(b"MZ"));
        }
        assert_eq!(format!("{:x}", Sha256::digest(bytes)), SHA256);
    }

    #[test]
    fn rejects_same_size_corruption() {
        let mut bytes = Vec::new();
        extract(&mut bytes).unwrap();
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), &bytes).unwrap();
        verify(file.path()).unwrap();
        bytes[0] ^= 1;
        std::fs::write(file.path(), bytes).unwrap();
        assert_eq!(
            verify(file.path()).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
    }
}
