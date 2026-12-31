# BIP84 key derivation and ownership test brief

This is a handoff for Astra's next firmware task, not evidence that the wallet
can derive trusted keys or authorize signing. It covers the BIP84 origin
inspector merged in PR #46 and the acceptance tests needed before its claims
can be used for input ownership or change classification.

## What exists

[`origin.rs`](../../firmware/wallet-core/src/origin.rs#L45-L69) inspects one
PSBT map after `policy::check`. It checks origin-field cardinality, the exact
`m/84'/0'/0'/branch/index` path shape (`branch` 0 or 1; `index` below
100,000), compressed-key length/prefix, P2WPKH script form, and whether that
script's 20-byte program equals HASH160 of the supplied key. Input claims are
required; output claims are optional. It returns the host-supplied fingerprint,
key, branch and index. The exact checks are in
[`inspect`](../../firmware/wallet-core/src/origin.rs#L83-L117).

[`origin.rs` tests](../../firmware/wallet-core/tests/origin.rs#L86-L129)
construct PSBTs containing the published BIP84 receive and change public keys
and scripts. They cover valid claim parsing, path bounds and hardening,
malformed key encodings, script/key-hash mismatches, map-local multiple
claims, missing input claims, wrong script types, and that claimed change
remains visible in the payment list. The fingerprint is deliberately invented
(`d34db33f`) and accepted
([test fixture](../../firmware/wallet-core/tests/origin.rs#L25-L31)); the
generator-key case at index 99,999 also passes without deriving that key
([test](../../firmware/wallet-core/tests/origin.rs#L207-L218)). These tests
prove metadata and script consistency only.

Neither `origin` nor `policy::check` derives a key from a trusted seed,
authenticates a fingerprint, validates that the supplied bytes encode a curve
point, checks every transaction input for ownership, or enforces a
transaction-wide one-change-output rule. `origin::output` reports a claim; it
does not mark an output as change. A matching PSBT claim and `witness_utxo`
also do not prove that the outpoint exists, is unspent, or is current on-chain.
The host supplies these records; where a full previous transaction is present,
the parser/policy checks its consistency with the outpoint and witness UTXO.

## Acceptance matrix

Use only public vector material, synthetic PSBTs, and the accepted ADR 0004
limits. The expected result is a transaction-level ownership decision: all
inputs must be proven by independently derived keys or the transaction is
refused before any signing. A fingerprint is only a short identifier, never
proof of key ownership.

| Case | Public fixture or mutation | Required result | Existing coverage |
| --- | --- | --- | --- |
| Receive vector | BIP84 `m/84'/0'/0'/0/0`; public key `0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c`; address `bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu`; script `0014c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e2`. | Derive the exact public key from the test root/seed, compare it to the PSBT claim, and verify the witness program. Accept this input. | Parser/hash consistency only; no derivation. |
| Change vector | BIP84 `m/84'/0'/0'/1/0`; public key `03025324888e429ab8e3dbaf1f7802648b9cd01e9b418485c5fa4c1b9b5700e1a6`; address `bc1q8c6fshw2dlwun7ekn9qwf37cu2rn755upcp6el`; script `00143e34985dca6fddc9fb369940e4c7d8e2873f529c`. | Derive and compare as above. A single matching branch-1 output may be classified as change. | Parser/hash consistency only; no change classification. |
| Forged fingerprint | Start with the receive vector; change its four-byte master fingerprint from `73c5da0a` to `73c5da0b`, leaving path, public key and script valid. | Refuse the inconsistent origin and never treat the claimed fingerprint as authority. Separately, always compare the derived key: BIP32 fingerprints are only 32 bits and can collide. | Not covered; existing test accepts an invented fingerprint. |
| Wrong derived key, internally consistent claim | Claim receive path `.../0/0` but substitute the published BIP84 `.../0/1` key (`03e775fd51f0dfb8cd865d9ff1cca2a158cf651fe997fdc9fee9c1d3b5e995ea77`) and its matching address/script. | Refuse because the supplied key differs from the key derived at the claimed path, even though the supplied key and script match each other. | Not covered; current mismatch case only fails the key/script hash check. |
| Foreign input in a mixed transaction | Pair one valid receive input with a P2WPKH input derived at `m/84'/0'/0'/0/0` from BIP32 Test Vector 1's public test seed, with its own matching origin and witness UTXO. Fix the second root/path/key/script as an independent public-vector fixture before implementation. | Refuse the entire transaction; no input may be signed. Do not accept a host-asserted wallet fingerprint or path in place of derivation. | Not covered; no transaction-wide input ownership check. |
| Invalid curve point | Use compressed encoding `02` followed by 32 bytes of `ff` (an out-of-field x-coordinate), and set the synthetic P2WPKH witness program to HASH160 of those exact bytes. | Reject the point before it can be considered an owned key, even though its encoding length/prefix and script hash agree. | Not covered; current code checks only length/prefix and hash. |
| Missing or ambiguous input origin | Remove the derivation from one otherwise valid input, or add two distinct BIP32 derivations to that input map. | Refuse the entire transaction. | Map-local missing/multiple claims are covered; all-input refusal is not. |
| Two claimed change outputs | Put the valid branch-1/index-0 claim and script on two output positions. | Refuse the transaction under ADR 0004's one-change-output maximum, even though each claim independently derives correctly. | Not covered; no transaction-wide change count. |
| Multiple origins on one output | Add two distinct output derivations to one output map. | Refuse the ambiguous change claim; do not hide the output from payment review. | Map-local multiple claims are covered. |
| False change claim | Claim branch 1 for an output whose script does not match the derived branch-1 key, or whose claimed key is not the derived key. | Refuse the PSBT; never relabel a failed claim as change. | Parser-level script mismatch is covered; trusted derivation is not. |
| No output origin / receive-chain output | Leave an ordinary payment unclaimed, or attach a valid branch-0 origin. | Keep it visible as a payment; do not subtract it as change. | Payment visibility is covered; transaction-level classification is not. |

The BIP84 vector publishes the mnemonic, root/account extended keys, and the
receive/change public keys and addresses. For a seed-to-root test, use its
mnemonic with the empty BIP39 passphrase and check the resulting root public
key against the published vector. The expected master fingerprint
`73c5da0a` is derived from the published root public key using BIP32's
HASH160 key-identifier rule; it is not a fingerprint printed in the BIP84
vector. The foreign-root fixture must also be public test data, with its
expected derived key and script checked against an independent implementation
before it is frozen as a test oracle. Do not generate expected values solely
with the code under test.

## Prerequisites and boundaries for Astra

1. **Choose and review crypto crates before coding.** ADR 0004 leaves BIP32,
   BIP39 and secp256k1 crates undecided. Pin versions/features, verify `no_std`
   support for the actual target, and establish independent public-vector
   results. Resolve the repository rule against committing seeds/keys in tests
   before adding derivation fixtures; never use a real wallet secret.
2. **Define trusted derivation inputs.** Specify how a test/production seed
   becomes the master node, how the master fingerprint is computed, and how
   the device derives exactly `m/84'/0'/0'/c/i`. Validate curve points with
   the selected library. Compare each PSBT path and fingerprint with the
   trusted root, and compare the PSBT public key with the independently
   derived key; do not rely on the 32-bit fingerprint alone.
3. **Add an all-or-nothing ownership boundary.** Check every input against the
   derived key and its P2WPKH witness UTXO. Derive each output claim before
   classifying change, reject a false claim and a second change output, and
   keep all non-change outputs in the payment summary. A partial match must
   never permit partial signing.
4. **Keep ownership claims narrow.** This proves that a derived key matches
   the script supplied for an input; it does not prove the host's spent-output
   data is on-chain, unspent, or fresh. Do not claim those properties without
   a separately specified and tested source of chain evidence.
5. **Keep this task separate from signing and secret production.** ADR 0004
   specifies public test seeds for early derivation work, but production seed
   entry/generation, entropy, secret-memory lifetime and cleanup remain open.
   Add no signing behavior or dependency in this documentation task.

Suggested focused check after a firmware implementation:
`cargo test --manifest-path firmware/Cargo.toml -p wallet-core --locked`.
The full gate is `bash scripts/gates/firmware-check.sh`; it covers formatting,
Clippy, host tests and a RISC-V library build, not device behavior. See
`docs/runbooks/wallet-development.md` for the environment and evidence limits.

## Pinned technical references

- **BIP-32, BIP-39, BIP-84, BIP-141, BIP-173 and BIP-174:** pinned in
  [device-references Bitcoin standards](../../.github/skills/device-references/references/bitcoin-standards.md)
  at `bitcoin/bips` commit
  [`ada341963ab3916e74c98e6de4ba48babc024a75`](https://github.com/bitcoin/bips/tree/ada341963ab3916e74c98e6de4ba48babc024a75),
  checked 2026-11-03. BIP-84's test-vector section supplies the exact public
  keys and addresses above; BIP-32 defines key derivation and the 32-bit
  fingerprint; BIP-174 defines PSBT key-origin records; BIP-141 defines the
  P2WPKH script form; BIP-173 supplies address encoding/test vectors.
- **Accepted wallet policy:** [ADR 0004](../decisions/0004-first-signing-scope.md),
  accepted 2026-11-15. It fixes mainnet BIP84 paths, `branch` 0/1,
  `index < 100,000`, every-input-or-none ownership, and at most one re-derived
  change output.
- **Current parser and tests:** [`origin.rs`](../../firmware/wallet-core/src/origin.rs),
  [`origin.rs` integration tests](../../firmware/wallet-core/tests/origin.rs),
  and [`policy.rs`](../../firmware/wallet-core/src/policy.rs#L123-L179).
  `policy::check` enforces key-independent input and transaction constraints
  ([input loop](../../firmware/wallet-core/src/policy.rs#L194-L247)); PR #46
  merged the origin code as a consistency inspector only. Its review/evidence
  summary is [here](https://github.com/cuddy-five/esp32p4/pull/46).
