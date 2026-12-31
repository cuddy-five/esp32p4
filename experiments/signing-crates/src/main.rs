//! Public fixtures only. This executable takes no input and exposes no signing API.
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(target_os = "none", no_main)]

#[cfg(not(target_os = "none"))]
extern crate std;

use bip32::{ChildNumber, XPrv, XPub};
use bip39::Mnemonic;
use k256::{
    ecdsa::{
        signature::hazmat::{PrehashSigner, PrehashVerifier},
        Signature,
    },
    sha2::{Digest, Sha256},
};
use zeroize::Zeroizing;

#[derive(Debug)]
enum Failure {
    Mnemonic,
    SeedChecksum,
    Derivation,
    ExtendedPublicKey,
    ReceiveKey,
    ChangeKey,
    Signature,
    NotDeterministic,
    HighS,
    Verification,
    AcceptedTamper,
}

type Check = Result<(), Failure>;

fn check_hex(actual: &[u8], expected: &str, mismatch: Failure) -> Check {
    let mut bytes = [0u8; 64];
    match base16ct::lower::decode(expected, &mut bytes) {
        Ok(decoded) if decoded == actual => Ok(()),
        _ => Err(mismatch),
    }
}

// Trezor's first English vector. Compare a digest of the binary seed.
#[cfg_attr(test, test)]
fn bip39_english() -> Check {
    let words = Mnemonic::from_entropy(&[0; 16]).map_err(|_| Failure::Mnemonic)?;
    if !words
        .word_indices()
        .eq(core::iter::repeat_n(0, 11).chain([3]))
    {
        return Err(Failure::Mnemonic);
    }
    let seed = Zeroizing::new(words.to_seed_normalized("TREZOR"));
    check_hex(
        &Sha256::digest(seed.as_slice()),
        "c08dda51da02e763c64e8978ca31647b6b29cb0c28ef29c2633fad02bf3eb9a0",
        Failure::SeedChecksum,
    )
}

fn child(parent: &XPrv, index: u32, hardened: bool) -> Result<XPrv, Failure> {
    ChildNumber::new(index, hardened)
        .and_then(|number| parent.derive_child(number))
        .map_err(|_| Failure::Derivation)
}

// BIP32 vector 1, m/0'/1. Generate the public example's counting pattern.
#[cfg_attr(test, test)]
fn bip32_mixed_path() -> Check {
    let mut seed = Zeroizing::new([0u8; 16]);
    for (byte, value) in seed.iter_mut().zip(0u8..) {
        *byte = value;
    }
    let root = XPrv::new(&*seed).map_err(|_| Failure::Derivation)?;
    let node = child(&child(&root, 0, true)?, 1, false)?;
    let expected: XPub = "xpub6ASuArnXKPbfEwhqN6e3mwBcDTgzisQN1wXN9BJcM47sSikHjJf3UFHKkNAWbWMiGj7Wf5uMash7SyYq527Hqck2AxYysAA7xmALppuCkwQ"
        .parse().map_err(|_| Failure::ExtendedPublicKey)?;
    if node.public_key() != expected {
        return Err(Failure::ExtendedPublicKey);
    }
    Ok(())
}

#[cfg_attr(test, test)]
fn bip84_receive_change_and_ecdsa() -> Check {
    let words = Mnemonic::from_entropy(&[0; 16]).map_err(|_| Failure::Mnemonic)?;
    let seed = Zeroizing::new(words.to_seed_normalized(""));
    let mut account = XPrv::new(&*seed).map_err(|_| Failure::Derivation)?;
    for index in [84, 0, 0] {
        account = child(&account, index, true)?;
    }
    let receive = child(&child(&account, 0, false)?, 0, false)?;
    let change = child(&child(&account, 1, false)?, 0, false)?;
    check_hex(
        &receive.public_key().to_bytes(),
        "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        Failure::ReceiveKey,
    )?;
    check_hex(
        &change.public_key().to_bytes(),
        "03025324888e429ab8e3dbaf1f7802648b9cd01e9b418485c5fa4c1b9b5700e1a6",
        Failure::ChangeKey,
    )?;

    // Synthetic prehash. Never accept external bytes or a transaction.
    let prehash = [0x42; 32];
    let sign = || -> Result<Signature, Failure> {
        receive
            .private_key()
            .sign_prehash(&prehash)
            .map_err(|_| Failure::Signature)
    };
    let signature = sign()?;
    if signature != sign()? {
        return Err(Failure::NotDeterministic);
    }
    if signature != signature.normalize_s() {
        return Err(Failure::HighS);
    }
    check_hex(
        &signature.to_bytes(),
        concat!(
            "c2eaf4bb526e26f9616f9b4722731f81648f706467f14d4e9b9d13b84bd7d053",
            "6e28d30b2b7ee0a8dbfce5b8f37a01889fc927f223651881f4e24da8368afa19"
        ),
        Failure::Signature,
    )?;
    let public = receive.public_key();
    let verifier = public.public_key();
    verifier
        .verify_prehash(&prehash, &signature)
        .map_err(|_| Failure::Verification)?;
    let mut changed = prehash;
    *changed.first_mut().ok_or(Failure::Verification)? ^= 1;
    if verifier.verify_prehash(&changed, &signature).is_ok()
        || change
            .public_key()
            .public_key()
            .verify_prehash(&prehash, &signature)
            .is_ok()
    {
        return Err(Failure::AcceptedTamper);
    }
    Ok(())
}

#[cfg(not(test))]
fn main() -> Check {
    bip39_english()?;
    bip32_mixed_path()?;
    bip84_receive_change_and_ecdsa()
}

// Retain the same checks in a bare-metal link probe with no board runtime.
#[cfg(target_os = "none")]
#[used]
static PROBE: fn() -> Check = main;

#[cfg(target_os = "none")]
#[panic_handler]
fn panic_handler(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}
