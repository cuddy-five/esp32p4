//! Hardware-independent wallet logic for the ESP32-P4 signer.
//!
//! * [`tx`] reads a serialized transaction without copying it.
//! * [`sighash`] computes the fork's unified signature hash: the 32 bytes a
//!   signature commits to.
//! * [`psbt`] reads PSBT version 0 structure.
//! * [`script`] classifies the output script kinds the signer accepts.
//! * [`policy`] applies the first-signer policy.
//! * [`origin`] inspects untrusted mainnet BIP84 claims one at a time.
//! * [`ownership`] matches all claims against a separately trusted public account.
//!
//! Nothing here holds a private key or signs. The crate is `no_std` and uses no heap,
//! so the same code runs on the chip and in host tests. Every function that
//! reads outside data returns an error instead of panicking.
//! [`policy::check`] is the only entry point a signer may use; [`psbt::Psbt::parse`]
//! checks structure alone and does not apply the signing policy.
#![no_std]

pub mod origin;
pub mod ownership;
pub mod policy;
pub mod psbt;
pub mod script;
pub mod sighash;
pub mod tx;
