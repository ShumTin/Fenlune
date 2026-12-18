use std::fmt::Write as _;
use std::io;
use std::ptr::null;

use windows_sys::Win32::Security::Cryptography::{BCRYPT_SHA256_ALGORITHM, CryptHashCertificate2};

pub(super) fn digest(bytes: &[u8]) -> io::Result<String> {
    let mut hash = [0u8; 32];
    let mut size = hash.len() as u32;
    let length = u32::try_from(bytes.len()).map_err(|_| io::Error::other("待校验的内容过大。"))?;
    let ok = unsafe {
        CryptHashCertificate2(
            BCRYPT_SHA256_ALGORITHM,
            0,
            null(),
            bytes.as_ptr(),
            length,
            hash.as_mut_ptr(),
            &mut size,
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut hex = String::with_capacity(64);
    for byte in hash {
        write!(&mut hex, "{byte:02x}").unwrap();
    }
    Ok(hex)
}
