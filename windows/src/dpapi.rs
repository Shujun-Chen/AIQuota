//! Windows DPAPI 加解密。
//!
//! 与 Python 版 usage_widget.py 完全兼容：
//!   - 附加熵固定为 b"DSH-Usage-Widget/config/v1"
//!   - 磁盘格式 "dpapi:v1:" + base64(密文)
//! 因此同一个 config.json 可以被 Python 版与 Rust 版互换读写。

use base64::Engine;
use std::ffi::c_void;
use windows::Win32::Foundation::LocalFree;
use windows::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

pub const DPAPI_PREFIX: &str = "dpapi:v1:";
const DPAPI_ENTROPY: &[u8] = b"DSH-Usage-Widget/config/v1";
const DPAPI_DESCRIPTION: &str = "DSH usage widget config";

/// 配置安全错误：消息只含固定文案 + 系统错误码，绝不含明文、密文或 Base64。
#[derive(Debug, Clone)]
pub struct ConfigSecurityError(pub String);

impl std::fmt::Display for ConfigSecurityError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

fn make_blob(data: &[u8]) -> (CRYPT_INTEGER_BLOB, Vec<u8>) {
    if data.is_empty() {
        return (CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() }, Vec::new());
    }
    let mut buf = data.to_vec();
    let blob = CRYPT_INTEGER_BLOB {
        cbData: buf.len() as u32,
        pbData: buf.as_mut_ptr(),
    };
    (blob, buf)
}

/// 加密一段字节。
pub fn dpapi_protect(plain: &[u8]) -> Result<Vec<u8>, ConfigSecurityError> {
    let (in_blob, in_buf) = make_blob(plain);
    let (ent_blob, ent_buf) = make_blob(DPAPI_ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    let desc: Vec<u16> = DPAPI_DESCRIPTION.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        CryptProtectData(
            &in_blob,
            windows::core::PCWSTR(desc.as_ptr()),
            Some(&ent_blob),
            None::<*const c_void>,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| ConfigSecurityError(format!("凭据加密失败（error={}）", e.code().0)))?;
    }
    let data = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as *mut _)));
    }
    drop(in_buf);
    drop(ent_buf);
    Ok(data)
}

/// 解密一段字节。
pub fn dpapi_unprotect(cipher: &[u8]) -> Result<Vec<u8>, ConfigSecurityError> {
    let (in_blob, in_buf) = make_blob(cipher);
    let (ent_blob, ent_buf) = make_blob(DPAPI_ENTROPY);
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(
            &in_blob,
            None,
            Some(&ent_blob),
            None::<*const c_void>,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut out,
        )
        .map_err(|e| ConfigSecurityError(format!("凭据解密失败（error={}）", e.code().0)))?;
    }
    let data = unsafe { std::slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    unsafe {
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(out.pbData as *mut _)));
    }
    drop(in_buf);
    drop(ent_buf);
    Ok(data)
}

/// 明文 → 磁盘格式字符串。
pub fn encode_secret(clear: &str) -> Result<String, ConfigSecurityError> {
    let protected = dpapi_protect(clear.as_bytes())?;
    let b64 = base64::engine::general_purpose::STANDARD.encode(protected);
    Ok(format!("{}{}", DPAPI_PREFIX, b64))
}

/// 磁盘格式字符串 → 明文。
pub fn decode_secret(value: &str) -> Result<String, ConfigSecurityError> {
    if !value.starts_with(DPAPI_PREFIX) {
        return Err(ConfigSecurityError("配置含无法识别的凭据版本".into()));
    }
    let body = &value[DPAPI_PREFIX.len()..];
    if body.is_empty() {
        return Err(ConfigSecurityError("凭据密文为空".into()));
    }
    let raw = base64::engine::general_purpose::STANDARD
        .decode(body.as_bytes())
        .map_err(|_| ConfigSecurityError("凭据密文 Base64 无效".into()))?;
    let clear = dpapi_unprotect(&raw)?;
    String::from_utf8(clear).map_err(|_| ConfigSecurityError("凭据解密结果编码无效".into()))
}