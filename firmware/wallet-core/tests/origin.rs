//! Public BIP84 vectors and adversarial metadata in complete PSBT v0 messages.
#[cfg(test)]
mod tests {
    use wallet_core::origin::{input, output, Error};
    use wallet_core::policy::{check, Refusal};

    // bitcoin/bips @ ada341963ab3916e74c98e6de4ba48babc024a75, BIP84 lines
    // 77–90. The witness programs come from BIP173 decoding of the published
    // addresses, independently of the hash implementation under test.
    const RECEIVE: &str = "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c";
    // bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu
    const RECEIVE_SCRIPT: &str = "0014c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e2";
    const CHANGE: &str = "03025324888e429ab8e3dbaf1f7802648b9cd01e9b418485c5fa4c1b9b5700e1a6";
    // bc1q8c6fshw2dlwun7ekn9qwf37cu2rn755upcp6el
    const CHANGE_SCRIPT: &str = "00143e34985dca6fddc9fb369940e4c7d8e2873f529c";

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2));
        s.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    // Deliberately invented fingerprint followed by 84'/0'/0'/branch/index.
    fn path(branch: u32, index: u32) -> Vec<u8> {
        let mut bytes = hex("d34db33f540000800000008000000080");
        bytes.extend(branch.to_le_bytes());
        bytes.extend(index.to_le_bytes());
        bytes
    }

    // These small fixtures only need single-byte CompactSize lengths.
    fn size(n: usize) -> u8 {
        assert!(n < 253);
        n as u8
    }

    fn field(kind: u8, key: &[u8], value: &[u8]) -> Vec<u8> {
        let mut bytes = vec![size(key.len().checked_add(1).unwrap()), kind];
        bytes.extend(key);
        bytes.push(size(value.len()));
        bytes.extend(value);
        bytes
    }

    fn txout(amount: u64, script: &str) -> Vec<u8> {
        let mut bytes = amount.to_le_bytes().to_vec();
        let script = hex(script);
        bytes.push(size(script.len()));
        bytes.extend(script);
        bytes
    }

    // (scriptPubKey, additional map fields) for each input and output.
    fn psbt(inputs: &[(&str, Vec<u8>)], outputs: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let mut tx = 2u32.to_le_bytes().to_vec();
        tx.push(size(inputs.len()));
        for i in 0..inputs.len() {
            tx.extend([0xaa; 32]);
            tx.extend((i as u32).to_le_bytes());
            tx.push(0);
            tx.extend(u32::MAX.to_le_bytes());
        }
        tx.push(size(outputs.len()));
        for (script, _) in outputs {
            tx.extend(txout(4_000, script));
        }
        tx.extend([0; 4]);

        let mut bytes = b"psbt\xff".to_vec();
        bytes.extend(field(0, &[], &tx));
        bytes.push(0);
        for (script, fields) in inputs {
            bytes.extend(field(1, &[], &txout(10_000, script)));
            bytes.extend(fields);
            bytes.push(0);
        }
        for (_, fields) in outputs {
            bytes.extend(fields);
            bytes.push(0);
        }
        bytes
    }

    #[test]
    fn public_vectors_keep_untrusted_claims_and_all_payments() {
        let opaque = field(0xfc, &[1, 42, 0], &[0xff, 0x06, 0x02]);
        let bytes = psbt(
            &[
                (
                    RECEIVE_SCRIPT,
                    [opaque.clone(), field(6, &hex(RECEIVE), &path(0, 0))].concat(),
                ),
                (CHANGE_SCRIPT, field(6, &hex(CHANGE), &path(1, 0))),
            ],
            &[
                (
                    CHANGE_SCRIPT,
                    [field(2, &hex(CHANGE), &path(1, 0)), opaque].concat(),
                ),
                (RECEIVE_SCRIPT, field(2, &hex(RECEIVE), &path(0, 0))),
            ],
        );
        let checked = check(&bytes).unwrap();
        for (i, key, branch) in [(0, RECEIVE, 0), (1, CHANGE, 1)] {
            let claim = input(&checked, i).unwrap();
            assert_eq!(claim.fingerprint, [0xd3, 0x4d, 0xb3, 0x3f]);
            assert!(claim.public_key.as_slice() == hex(key));
            assert_eq!((claim.branch, claim.index), (branch, 0));
            assert!(output(&checked, 1 - i).unwrap() == Some(claim));
        }
        let payments: Vec<_> = checked
            .payments()
            .map(|p| (p.index, p.amount, p.script.to_vec()))
            .collect();
        assert_eq!(
            payments,
            [
                (0, 4_000, hex(CHANGE_SCRIPT)),
                (1, 4_000, hex(RECEIVE_SCRIPT))
            ]
        );
        assert_eq!(checked.psbt().bytes(), bytes);
        for i in [2, usize::MAX] {
            assert_eq!(input(&checked, i).err(), Some(Error::IndexOutOfRange));
            assert_eq!(output(&checked, i).err(), Some(Error::IndexOutOfRange));
        }
    }

    #[test]
    fn each_map_has_its_own_cardinality_and_field_type() {
        let ambiguous = |kind| {
            [
                field(kind, &hex(RECEIVE), &path(0, 0)),
                field(0x77, &[], &[]),
                field(kind, &hex(CHANGE), &path(1, 0)),
            ]
            .concat()
        };
        let bytes = psbt(
            &[(RECEIVE_SCRIPT, ambiguous(6)), (RECEIVE_SCRIPT, vec![])],
            &[
                (CHANGE_SCRIPT, ambiguous(2)),
                // Output type 6 is a tap tree, never an input origin.
                (RECEIVE_SCRIPT, field(6, &[], &[0, 0xc0, 1, 0x51])),
            ],
        );
        let checked = check(&bytes).unwrap();
        assert_eq!(input(&checked, 0).err(), Some(Error::MultipleClaims));
        assert_eq!(input(&checked, 1).err(), Some(Error::MissingInputClaim));
        assert_eq!(output(&checked, 0).err(), Some(Error::MultipleClaims));
        assert!(output(&checked, 1).unwrap().is_none());

        // Input type 2 is a partial signature, already refused by policy.
        let bytes = psbt(
            &[(RECEIVE_SCRIPT, field(2, &hex(RECEIVE), &path(0, 0)))],
            &[(CHANGE_SCRIPT, vec![])],
        );
        assert_eq!(
            check(&bytes).unwrap_err(),
            Refusal::AlreadySigned { input: 0 }
        );
    }

    fn rejects_both(key: &[u8], value: &[u8], expected: Error) {
        let bytes = psbt(
            &[(RECEIVE_SCRIPT, field(6, key, value))],
            &[(RECEIVE_SCRIPT, field(2, key, value))],
        );
        let checked = check(&bytes).unwrap();
        assert_eq!(input(&checked, 0).err(), Some(expected));
        assert_eq!(output(&checked, 0).err(), Some(expected));
    }

    #[test]
    fn exact_mainnet_path_and_hardening() {
        const HARD: u32 = 1 << 31;
        for (level, wrong) in [
            (1, 84),
            (1, HARD | 85),
            (2, 0),
            (2, HARD | 1),
            (3, 0),
            (3, HARD | 1),
            (4, 2),
            (4, HARD),
            (4, HARD | 1),
            (5, 100_000),
            (5, HARD),
            (5, u32::MAX),
        ] {
            let mut value = path(0, 0);
            value
                .as_chunks_mut::<4>()
                .0
                .get_mut(level)
                .unwrap()
                .copy_from_slice(&wrong.to_le_bytes());
            rejects_both(&hex(RECEIVE), &value, Error::InvalidPath);
        }
        let mut value = path(0, 0);
        rejects_both(&hex(RECEIVE), &value[..20], Error::InvalidPath);
        value.extend([0; 4]);
        rejects_both(&hex(RECEIVE), &value, Error::InvalidPath);
    }

    #[test]
    fn compressed_prefix_two_and_maximum_index_do_not_require_trusted_derivation() {
        // Public generator encoding and witness program from psbt_policy.rs.
        let key = hex("0279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798");
        let script = "0014751e76e8199196d454941c45d1b3a323f1433bd6";
        let bytes = psbt(
            &[(script, field(6, &key, &path(1, 99_999)))],
            &[(script, vec![])],
        );
        let claim = input(&check(&bytes).unwrap(), 0).unwrap();
        assert_eq!((claim.branch, claim.index), (1, 99_999));
    }

    #[test]
    fn invalid_encoding_and_wrong_program() {
        let mut key = hex(RECEIVE);
        key[0] = 4;
        rejects_both(&key, &path(0, 0), Error::InvalidKeyEncoding);
        rejects_both(&[2; 65], &path(0, 0), Error::InvalidKeyEncoding);
        key[0] = 2;
        rejects_both(&key, &path(0, 0), Error::KeyMismatch);
        rejects_both(&hex(CHANGE), &path(1, 0), Error::KeyMismatch);
    }

    #[test]
    fn a_last_byte_mismatch_only_affects_the_requested_map() {
        let altered = "0014c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e3";
        let claim = |kind| field(kind, &hex(RECEIVE), &path(0, 0));
        let bytes = psbt(
            &[(altered, claim(6)), (RECEIVE_SCRIPT, claim(6))],
            &[(RECEIVE_SCRIPT, claim(2)), (altered, claim(2))],
        );
        let checked = check(&bytes).unwrap();
        assert_eq!(input(&checked, 0).err(), Some(Error::KeyMismatch));
        assert!(input(&checked, 1).is_ok());
        assert!(output(&checked, 0).unwrap().is_some());
        assert_eq!(output(&checked, 1).err(), Some(Error::KeyMismatch));
    }

    #[test]
    fn a_matching_hash_in_a_different_script_cannot_support_a_claim() {
        let legacy = "76a914c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e288ac";
        let bytes = psbt(
            &[(RECEIVE_SCRIPT, vec![])],
            &[
                (legacy, field(2, &hex(RECEIVE), &path(0, 0))),
                (legacy, vec![]),
            ],
        );
        let checked = check(&bytes).unwrap();
        assert_eq!(output(&checked, 0).err(), Some(Error::NotP2wpkh));
        assert!(output(&checked, 1).unwrap().is_none());
        assert_eq!(checked.payments().count(), 2);
    }
}
