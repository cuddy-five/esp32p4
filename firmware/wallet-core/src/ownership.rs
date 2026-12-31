//! Match a policy-checked PSBT against a separately trusted mainnet BIP84 account.
//!
//! Matching establishes correspondence with public keys and host-supplied scripts.
//! It cannot establish private-key possession, whether an outpoint exists or is
//! unspent, or permission to sign. Every payment remains visible.

use crate::origin::{self, Claim};
use crate::policy::Checked;
use bip32::{ChildNumber, ExtendedKeyAttrs, XPub};
use k256::ecdsa::VerifyingKey;

/// A public reference for `m/84'/0'/0'` and its master fingerprint.
pub struct Account {
    key: XPub,
    master_fingerprint: [u8; 4],
}

/// Why the supplied account reference could not be decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountError {
    /// Incorrect payload length, version, depth or account number.
    InvalidHeader,
    /// The account key is not a compressed secp256k1 point.
    InvalidPoint,
}

/// Why a position failed to match the trusted account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// The claim, path or witness script failed the existing origin checks.
    Origin(origin::Error),
    /// The claimed master fingerprint differs from the trusted one.
    FingerprintMismatch,
    /// The claimed key is not a valid secp256k1 point.
    InvalidPoint,
    /// Public child derivation failed at the exact branch or index.
    DerivationFailed,
    /// The complete claimed key differs from the derived key.
    KeyMismatch,
    /// A previous output already matched the change branch.
    SecondChange,
}

/// The first refusal, with its zero-based transaction position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Input refused.
    Input {
        /// Position in the input list.
        index: usize,
        /// Reason for refusal.
        cause: Cause,
    },
    /// Output refused.
    Output {
        /// Position in the output list.
        index: usize,
        /// Reason for refusal.
        cause: Cause,
    },
}

/// All inputs and every claimed output matched for this exact message.
pub struct Report<'a, 'bytes> {
    checked: &'a Checked<'bytes>,
    change_index: Option<usize>,
}

impl<'a, 'bytes> Report<'a, 'bytes> {
    /// The original checked message, including every payment.
    #[must_use]
    pub fn checked(&self) -> &'a Checked<'bytes> {
        self.checked
    }

    /// Zero-based position of the sole verified branch-1 candidate, if any.
    #[must_use]
    pub fn change_index(&self) -> Option<usize> {
        self.change_index
    }
}

impl Account {
    /// Decode a 78-byte mainnet account zpub payload (no Base58 or checksum).
    ///
    /// Authenticate both arguments locally, independently of the PSBT and its
    /// sender. The payload alone cannot prove ancestry, network, integrity or
    /// trust. Its parent fingerprint identifies the coin-type node, whereas
    /// `master_fingerprint` must come from the root.
    pub fn from_trusted_zpub(
        payload: &[u8],
        master_fingerprint: [u8; 4],
    ) -> Result<Self, AccountError> {
        // BIP84 version, depth 3, parent fingerprint and big-endian child 0'.
        // Avoid the generic extended-key import, which accepts private versions.
        let [0x04, 0xb2, 0x47, 0x46, 3, a, b, c, d, 0x80, 0, 0, 0, body @ ..] = payload else {
            return Err(AccountError::InvalidHeader);
        };
        let (chain_code, point) = body
            .split_first_chunk::<32>()
            .ok_or(AccountError::InvalidHeader)?;
        let point: &[u8; 33] = point.try_into().map_err(|_| AccountError::InvalidHeader)?;
        let public_key = compressed_point(point).ok_or(AccountError::InvalidPoint)?;
        let attrs = ExtendedKeyAttrs {
            depth: 3,
            parent_fingerprint: [*a, *b, *c, *d],
            child_number: ChildNumber(ChildNumber::HARDENED_FLAG),
            chain_code: *chain_code,
        };
        Ok(Self {
            key: XPub::new(public_key, attrs),
            master_fingerprint,
        })
    }

    /// Check all positions before returning a report. Only a claimed and
    /// verified branch-1 output can be the change candidate.
    ///
    /// `Checked` bounds the PSBT at 16 inputs and 16 outputs. `origin` rejects
    /// ambiguity before derivation, so at most 32 keys need matching and at
    /// most 64 public child derivations run. No storage grows with the PSBT.
    pub fn inspect<'a, 'bytes>(
        &self,
        checked: &'a Checked<'bytes>,
    ) -> Result<Report<'a, 'bytes>, Error> {
        let tx = checked.psbt().tx();
        for index in 0..tx.input_count() {
            let refuse = |cause| Error::Input { index, cause };
            let claim = origin::input(checked, index).map_err(|err| refuse(Cause::Origin(err)))?;
            self.match_claim(&claim).map_err(refuse)?;
        }

        let mut change_index = None;
        for index in 0..tx.output_count() {
            let refuse = |cause| Error::Output { index, cause };
            let Some(claim) =
                origin::output(checked, index).map_err(|err| refuse(Cause::Origin(err)))?
            else {
                continue;
            };
            self.match_claim(&claim).map_err(refuse)?;
            if claim.branch == 1 && change_index.replace(index).is_some() {
                return Err(refuse(Cause::SecondChange));
            }
        }
        Ok(Report {
            checked,
            change_index,
        })
    }

    // Only called after origin has bound this key to the full native P2WPKH
    // script and checked the exact path. Never try a neighboring child.
    fn match_claim(&self, claim: &Claim) -> Result<(), Cause> {
        if claim.fingerprint != self.master_fingerprint {
            return Err(Cause::FingerprintMismatch);
        }
        compressed_point(&claim.public_key).ok_or(Cause::InvalidPoint)?;
        let branch = public_child(&self.key, claim.branch)?;
        let derived = public_child(&branch, claim.index)?;
        if derived.to_bytes() != claim.public_key {
            return Err(Cause::KeyMismatch);
        }
        Ok(())
    }
}

fn public_child(parent: &XPub, index: u32) -> Result<XPub, Cause> {
    ChildNumber::new(index, false)
        .and_then(|number| parent.derive_child(number))
        .map_err(|_| Cause::DerivationFailed)
}

fn compressed_point(bytes: &[u8; 33]) -> Option<VerifyingKey> {
    if !matches!(bytes, [2 | 3, ..]) {
        return None;
    }
    VerifyingKey::from_sec1_bytes(bytes).ok()
}
