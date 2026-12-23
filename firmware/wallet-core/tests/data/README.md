# Test data

`unified_sighash.json` is copied unchanged from Bitcoin Knots
`v29.4.3.knots20260508`, commit `a7c4617524c334f542484bfef3919b9f12573840`,
path `src/test/data/unified_sighash.json`
(https://github.com/bitcoinknots/bitcoin/blob/a7c4617524c334f542484bfef3919b9f12573840/src/test/data/unified_sighash.json),
retrieved 2026-11-10.

- Git blob hash: `7f6c9685bf913cba28a334ff5b2bd1b447d44d56`, the hash recorded
  in the `device-references` skill (`references/fork-rules.md`). Check it with
  `git hash-object unified_sighash.json`.
- SHA-256: `5c5e95fc1ab8ef9ce6b3cb6e76b8c74a987d182ebd01d8e2b98b6d0fbb26f630`.
  The test `the_fixture_is_the_pinned_knots_file` fails if the file changes.
- License: MIT, copyright The Bitcoin Core developers and Bitcoin Developers
  (the `COPYING` file at that commit).

It holds 166 vectors: 76 bare or P2SH, 66 segwit v0, 12 taproot key path and
12 tapscript. None has an annex, an executed `OP_CODESEPARATOR`, or
`SIGHASH_SINGLE` without a matching output. Do not edit the file; to move to a
newer Knots release, replace it and update the hashes here and in the test.

`rpc_psbt.json` is copied unchanged from Bitcoin Knots
`v29.4.3.knots20260508`, commit `a7c4617524c334f542484bfef3919b9f12573840`,
path `test/functional/data/rpc_psbt.json`
(https://github.com/bitcoinknots/bitcoin/blob/a7c4617524c334f542484bfef3919b9f12573840/test/functional/data/rpc_psbt.json),
retrieved 2026-11-17.

- Git blob hash: `1ccc5e0ba0c1945f243dbedbcc6163b5a202a08d`. Check it with
  `git hash-object rpc_psbt.json`.
- SHA-256: `898f22ccc12e2f1f5b4476eb5e742d6fe180b9a38d60c844470d5d72884b140e`.
  The test `the_psbt_fixture_is_the_pinned_knots_file` fails if the file changes.
- License: MIT, copyright The Bitcoin Core developers and Bitcoin Developers
  (the `COPYING` file at that commit).
