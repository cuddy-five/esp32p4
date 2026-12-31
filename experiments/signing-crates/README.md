# Signing crate trial

This standalone package tests one candidate combination for
[ADR 0004](../../docs/decisions/0004-first-signing-scope.md#what-follows).
It accepts no external input. It signs a fixed synthetic digest with a publicly
known example key. Never use these examples for funds. The owner still decides
which crates, if any, to use in firmware.

## Reproduce

Run here with the existing Rust 1.97.0 toolchain, rustfmt, Clippy and the
`riscv32imafc-unknown-none-elf` target installed. The first fetch can use the
network. Subsequent checks use the locked package cache.

```sh
export RUSTUP_TOOLCHAIN=1.97.0
export CARGO_TARGET_DIR="${TMPDIR:-/tmp}/astra-trial-target"
target=riscv32imafc-unknown-none-elf
cargo fetch --locked
cargo fmt --all --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked
cargo tree --offline --locked --target "$target" -e features
cargo rustc --offline --locked --release --target "$target" -- -C link-arg=--entry=0
elf="$CARGO_TARGET_DIR/$target/release/signing-crates-trial"
size "$elf"
nm -C "$elf" | grep signing_crates_trial
```

The host harness runs the checks. The bare-metal ELF links the same code
without a global allocator. The zero entry point marks this ELF as a link-only
artifact. Confirm the probe and its code survive linking
and inspect the target dependency tree for `alloc` or `std`. There is no
startup code or board memory map. Do not flash this link probe.

## Expected results

- [BIP39](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0039.mediawiki)
  and [Trezor v0.21, English vector 0](https://github.com/trezor/python-mnemonic/blob/v0.21/vectors.json).
  Generate the mnemonic from 128 bits of zero entropy. Check its English word
  indices and SHA-256 of the binary seed with the specified ASCII passphrase.
  The expected checksum comes from Python `hashlib.sha256(bytes.fromhex(vector[2])).hexdigest()`.
- [BIP32 vector 1](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0032.mediawiki).
  Generate the counting pattern and compare the complete extended public key at
  `m/0'/1`.
- [BIP84](https://github.com/bitcoin/bips/blob/ada341963ab3916e74c98e6de4ba48babc024a75/bip-0084.mediawiki).
  Use the same zero entropy and an empty passphrase. Compare compressed keys
  for `m/84'/0'/0'/0/0` and `m/84'/0'/0'/1/0`.
- Sign 32 bytes of `0x42` twice with the receive key. Check determinism,
  low S, verification and rejection after a one-bit digest change or key swap.
  The expected compact signature (big-endian r followed by s) was computed
  independently using Python hashlib/HMAC for derivation and cryptography
  50.0.0 with OpenSSL 4.0.1 for deterministic ECDSA over a prehashed SHA-256
  digest, then normalized to low S. This is a local fixture.

## Feature choices and limits

Each direct dependency disables default features. The pinned crate sources
document [bip39 3.0.0](https://docs.rs/crate/bip39/3.0.0/source/src/lib.rs)
without `std`, [bip32 0.6.1](https://docs.rs/crate/bip32/0.6.1/source/src/lib.rs)
with the pure Rust `secp256k1` backend, and
[k256 0.14.0](https://docs.rs/crate/k256/0.14.0/source/src/lib.rs) with `ecdsa`.
The trial uses `XPrv` with individual child numbers to avoid heap paths.
The [bip32 hardened feature](https://docs.rs/crate/bip32/0.6.1/source/src/private_key.rs)
also enables wiping shared HMAC outputs on drop. The mnemonic uses bip39's
`zeroize` feature and seed arrays use `Zeroizing`. These measures do not
establish that all copies are erased.

[k256 security notes](https://docs.rs/crate/k256/0.14.0/source/README.md)
exclude CPUs with variable-time multiplication. ESP32-P4 CPU multiplication
timing remains unverified. Peripheral guarantees cannot settle this.
The trial provides no device, stack, entropy, PSBT policy, Knots interoperability
or security review evidence. Those checks remain separate.
