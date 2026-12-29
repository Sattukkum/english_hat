use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::protocol::{Result, INTERNAL};

pub(super) fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| INTERNAL)?;
    Ok(bytes)
}

pub(super) fn digest(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

pub(super) fn session_id() -> Result<String> {
    Ok(format!("s-{}", URL_SAFE_NO_PAD.encode(random::<16>()?)))
}

const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

pub(super) fn join_code() -> Result<String> {
    Ok(random::<6>()?
        .iter()
        .map(|byte| ALPHABET[usize::from(*byte & 31)] as char)
        .collect())
}

pub(super) fn valid_code(code: &str) -> bool {
    code.len() == 6 && code.bytes().all(|byte| ALPHABET.contains(&byte))
}

pub(super) fn issue_token() -> Result<(String, [u8; 32])> {
    let bytes = random::<32>()?;
    Ok((URL_SAFE_NO_PAD.encode(bytes), digest(&bytes)))
}

pub(super) fn verifies(hash: &[u8; 32], token: &str) -> bool {
    if token.len() != 43 {
        return false;
    }
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(token) else {
        return false;
    };
    bytes.len() == 32 && bool::from(hash.ct_eq(&digest(&bytes)))
}
