use std::{fs, io, path::Path};

use avatar_folded_paper::GENOME_LEN;

pub fn genome(path: &Path) -> io::Result<[u8; GENOME_LEN]> {
    let text = fs::read_to_string(path)?;
    let hex = text.trim();
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("{}: expected {GENOME_LEN} bytes in hex", path.display()),
        )
    };
    if hex.len() != 2 * GENOME_LEN || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid());
    }
    let mut bytes = [0; GENOME_LEN];
    for (i, byte) in bytes.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).map_err(|_| invalid())?;
    }
    Ok(bytes)
}
