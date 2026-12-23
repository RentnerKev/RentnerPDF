//! The ABI of the security module, which decrypts password-protected PDFs for
//! the viewer's reader: one file per instance. The host writes only the
//! returned input range and reads only the output range.

use std::cell::RefCell;

use super::status::Status;
use super::{MAX_FILE_BYTES, security, wipe};

/// Raised when the exports or their meaning change.
const ABI_VERSION: u32 = 1;
const MAX_PASSWORD_BYTES: usize = 4096;

#[derive(Default)]
struct Runtime {
    input: Vec<u8>,
    output: Vec<u8>,
}

struct SecretBytes(Vec<u8>);

impl Drop for SecretBytes {
    fn drop(&mut self) {
        wipe(&mut self.0);
    }
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_security_abi_version() -> u32 {
    ABI_VERSION
}

/// Allocates `len` bytes for a PDF and the password behind it. Returns their
/// address, or 0 when they exceed the limits or the memory.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_security_input(len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        *runtime = Runtime::default();
        let len = len as usize;
        if len == 0
            || len > MAX_FILE_BYTES + MAX_PASSWORD_BYTES
            || runtime.input.try_reserve_exact(len).is_err()
        {
            return 0;
        }
        runtime.input.resize(len, 0);
        runtime.input.as_mut_ptr() as u32
    })
}

/// Decrypts the input, whose last `password_len` bytes are the password. The
/// status is one of the reader's: `EncryptedPdf` stands for a wrong password.
#[unsafe(no_mangle)]
pub extern "C" fn rpdf_security_decrypt(password_len: u32) -> u32 {
    RUNTIME.with_borrow_mut(|runtime| {
        let mut file = std::mem::take(&mut runtime.input);
        let Some(file_len) = file.len().checked_sub(password_len as usize) else {
            return Status::NoInput as u32;
        };
        let password = SecretBytes(file[file_len..].to_vec());
        wipe(&mut file[file_len..]);
        file.truncate(file_len);
        if password.0.len() > MAX_PASSWORD_BYTES {
            return Status::Limit as u32;
        }
        let Ok(password) = std::str::from_utf8(&password.0) else {
            return Status::EncryptedPdf as u32;
        };
        match security::decrypt(file, password) {
            Ok(output) => {
                runtime.output = output;
                Status::Ok as u32
            }
            Err(error) => Status::from(error) as u32,
        }
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_security_output() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.output.as_ptr() as u32)
}

#[unsafe(no_mangle)]
pub extern "C" fn rpdf_security_output_len() -> u32 {
    RUNTIME.with_borrow(|runtime| runtime.output.len() as u32)
}
