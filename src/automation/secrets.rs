//! Windows DPAPI keeps the discovery token readable only by this Windows account.
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
pub fn crypt(bytes: &[u8], protect: bool) -> Result<Vec<u8>, String> {
    if bytes.len() > 8192 {
        return Err("Agent endpoint metadata is too large.".into());
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: input stays borrowed for the synchronous call; DPAPI owns output until LocalFree.
    unsafe {
        let ok = if protect {
            CryptProtectData(
                &input,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 {
            return Err("Windows could not protect or unlock the agent endpoint.".into());
        }
        let result = if output.cbData == 0 {
            Ok(Vec::new())
        } else if output.cbData <= 8192 && !output.pbData.is_null() {
            Ok(std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec())
        } else {
            Err("Agent endpoint metadata is too large.".into())
        };
        LocalFree(output.pbData.cast());
        result
    }
}
