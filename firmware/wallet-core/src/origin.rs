//! Inspect a single mainnet BIP84 origin claim after [`crate::policy::check`].
//!
//! The host can invent the fingerprint, path, key and script together. These
//! checks establish only the encoding, path shape and key hash match. They
//! neither validate the curve point nor derive a key from a trusted seed.
//! Never use a claim to infer ownership, hide a payment or authorize signing.

use crate::policy::Checked;
use crate::psbt::{Map, Pair};
use crate::tx::spent_output;
use bitcoin_hashes::hash160;

/// Untrusted BIP174 metadata for a claimed `m/84'/0'/0'/branch/index` path.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Claim {
    /// Raw master fingerprint bytes in wire order.
    pub fingerprint: [u8; 4],
    /// Compressed public key encoding supplied by the host.
    pub public_key: [u8; 33],
    /// Claimed branch (0 or 1). Even branch 1 cannot establish change.
    pub branch: u32,
    /// Claimed address number below 100,000.
    pub index: u32,
}

/// Why inspection of the requested input or output failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// No map at the requested transaction index.
    IndexOutOfRange,
    /// An input must have a BIP32 derivation.
    MissingInputClaim,
    /// The requested map has more than one BIP32 derivation.
    MultipleClaims,
    /// The key lacks a compressed prefix or has the wrong length.
    InvalidKeyEncoding,
    /// The path falls outside ADR 0004's mainnet account, branch or index rules.
    InvalidPath,
    /// The claim requires a native P2WPKH script.
    NotP2wpkh,
    /// The witness program differs from HASH160 of the supplied key.
    KeyMismatch,
}

/// Inspect only the zero-based input's claim against its witness UTXO.
pub fn input(checked: &Checked<'_>, index: usize) -> Result<Claim, Error> {
    let map = checked.psbt().input(index).ok_or(Error::IndexOutOfRange)?;
    let pair = derivation(map, 0x06)?.ok_or(Error::MissingInputClaim)?;
    let utxo = map
        .get(0x01)
        .and_then(spent_output)
        .ok_or(Error::NotP2wpkh)?;
    inspect(pair, utxo.script_pubkey)
}

/// Inspect only the zero-based output's claim against its transaction script.
/// Returns `Ok(None)` if the output map has no BIP32 derivation.
pub fn output(checked: &Checked<'_>, index: usize) -> Result<Option<Claim>, Error> {
    let psbt = checked.psbt();
    let map = psbt.output(index).ok_or(Error::IndexOutOfRange)?;
    let Some(pair) = derivation(map, 0x02)? else {
        return Ok(None);
    };
    let output = psbt
        .tx()
        .outputs()
        .nth(index)
        .ok_or(Error::IndexOutOfRange)?;
    inspect(pair, output.script_pubkey).map(Some)
}

// The parser already rules out duplicate full keys. Distinct keys of this
// type are ambiguous even when exactly one would match the script.
fn derivation(map: Map<'_>, kind: u64) -> Result<Option<Pair<'_>>, Error> {
    let mut pairs = map.pairs().filter(|pair| pair.key_type == kind);
    let first = pairs.next();
    if pairs.next().is_some() {
        return Err(Error::MultipleClaims);
    }
    Ok(first)
}

fn inspect(pair: Pair<'_>, script: &[u8]) -> Result<Claim, Error> {
    let public_key: [u8; 33] = pair
        .key_data
        .try_into()
        .map_err(|_| Error::InvalidKeyEncoding)?;
    if !matches!(public_key, [0x02 | 0x03, ..]) {
        return Err(Error::InvalidKeyEncoding);
    }

    // BIP174 encodes the path as little-endian BIP32 child numbers.
    let ([fingerprint, purpose, coin, account, branch, index], []) = pair.value.as_chunks::<4>()
    else {
        return Err(Error::InvalidPath);
    };
    const HARDENED: u32 = 1 << 31;
    let prefix = [*purpose, *coin, *account].map(u32::from_le_bytes);
    let branch = u32::from_le_bytes(*branch);
    let index = u32::from_le_bytes(*index);
    if prefix != [HARDENED | 84, HARDENED, HARDENED] || branch > 1 || index >= 100_000 {
        return Err(Error::InvalidPath);
    }

    let [0x00, 0x14, program @ ..] = script else {
        return Err(Error::NotP2wpkh);
    };
    if program != hash160::Hash::hash(&public_key).as_byte_array() {
        return Err(Error::KeyMismatch);
    }

    Ok(Claim {
        fingerprint: *fingerprint,
        public_key,
        branch,
        index,
    })
}
