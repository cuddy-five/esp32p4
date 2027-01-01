//! Public account matching with complete synthetic PSBT v0 messages.
#[cfg(test)]
mod tests {
    use wallet_core::origin;
    use wallet_core::ownership::{Account, AccountError, Cause, Error};
    use wallet_core::policy::check;

    // bitcoin/bips @ ada341963ab3916e74c98e6de4ba48babc024a75, BIP84 lines 71–90.
    // Decoded account zpub without checksum, and fingerprint of the root public
    // key (the account's *parent* fingerprint is 7ef32bdb).
    const ZPUB: &str = concat!(
        "04b24746037ef32bdb80000000",
        "4a53a0ab21b9dc95869c4e92a161194e03c0ef3ff5014ac692f433c4765490fc",
        "02707a62fdacc26ea9b63b1c197906f56ee0180d0bcf1966e1a2da34f5f3a09a9b"
    );
    const MASTER: [u8; 4] = [0x73, 0xc5, 0xda, 0x0a];

    #[derive(Clone, Copy)]
    struct Coin {
        key: &'static str,
        script: &'static str,
        fingerprint: [u8; 4],
        branch: u32,
        index: u32,
    }

    // Published public keys and witness programs from the BIP84 addresses.
    const RECEIVE: Coin = Coin {
        key: "0330d54fd0dd420a6e5f8d3624f5f3482cae350f79d5f0753bf5beef9c2d91af3c",
        script: "0014c0cebcd6c3d3ca8c75dc5ec62ebe55330ef910e2",
        fingerprint: MASTER,
        branch: 0,
        index: 0,
    };
    const NEXT: Coin = Coin {
        key: "03e775fd51f0dfb8cd865d9ff1cca2a158cf651fe997fdc9fee9c1d3b5e995ea77",
        script: "00149c90f934ea51fa0f6504177043e0908da6929983",
        index: 1,
        ..RECEIVE
    };
    const CHANGE: Coin = Coin {
        key: "03025324888e429ab8e3dbaf1f7802648b9cd01e9b418485c5fa4c1b9b5700e1a6",
        script: "00143e34985dca6fddc9fb369940e4c7d8e2873f529c",
        branch: 1,
        ..RECEIVE
    };

    // Independent Python HMAC-SHA512 and OpenSSL secp256k1 derivation at
    // m/84'/0'/0'/branch/index. Boundary cases use BIP84's example, the
    // foreign account uses BIP32 test vector 1.
    const LAST_RECEIVE: Coin = Coin {
        key: "0243fce79a20b8acf4c565acf0450c9a7ca89eb6067afabaa03ce2547011dde3e7",
        script: "001425d4579d858002eefb0101193f23a17dddf914e9",
        index: 99_999,
        ..RECEIVE
    };
    const LAST_CHANGE: Coin = Coin {
        key: "038fa4fa0323cc63a6ac2ff60f0804835225529ce709d9afd70fac68bdb6e47534",
        script: "0014e634316000f9aa2a2202c79ccb8217de40e4e966",
        index: 99_999,
        ..CHANGE
    };
    const FOREIGN: Coin = Coin {
        key: "02ce3088b423b443a7dd03ffc917961c43df41b50a5627e1af31a2fd65c57be50a",
        script: "00140f0d117a87e7e06468b90afbdb72c3ef66072da6",
        fingerprint: [0x34, 0x42, 0x19, 0x3e],
        ..RECEIVE
    };
    // 02 || ff * 32 and the actual witness program for those invalid bytes.
    const INVALID: Coin = Coin {
        key: "02ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
        script: "00142914980c04dec23ab03cfcd610adf39d62d7c5fb",
        ..RECEIVE
    };

    fn hex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2));
        s.as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    fn account() -> Account {
        Account::from_trusted_zpub(&hex(ZPUB), MASTER).unwrap()
    }

    // CompactSize lengths for fields through the 16-by-16 unsigned tx.
    fn sized(value: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        if value.len() < 253 {
            bytes.push(value.len() as u8);
        } else {
            bytes.push(253);
            bytes.extend(u16::try_from(value.len()).unwrap().to_le_bytes());
        }
        bytes.extend(value);
        bytes
    }

    fn field(kind: u8, data: &[u8], value: &[u8]) -> Vec<u8> {
        let mut key = vec![kind];
        key.extend(data);
        [sized(&key), sized(value)].concat()
    }

    // A transaction script and the corresponding map's extra fields.
    type Entry = (&'static str, Vec<u8>);

    impl Coin {
        fn entry(self, kind: u8) -> Entry {
            let mut path = self.fingerprint.to_vec();
            path.extend(hex("540000800000008000000080"));
            path.extend(self.branch.to_le_bytes());
            path.extend(self.index.to_le_bytes());
            (self.script, field(kind, &hex(self.key), &path))
        }

        fn input(self) -> Entry {
            self.entry(6)
        }

        fn output(self) -> Entry {
            self.entry(2)
        }
    }

    fn txout(amount: u64, script: &str) -> Vec<u8> {
        let mut bytes = amount.to_le_bytes().to_vec();
        bytes.extend(sized(&hex(script)));
        bytes
    }

    fn psbt(inputs: &[Entry], outputs: &[Entry], globals: &[u8]) -> Vec<u8> {
        let mut tx = 2u32.to_le_bytes().to_vec();
        tx.push(inputs.len() as u8);
        for i in 0..inputs.len() {
            tx.extend([0xaa; 32]);
            tx.extend((i as u32).to_le_bytes());
            tx.push(0);
            tx.extend(u32::MAX.to_le_bytes());
        }
        tx.push(outputs.len() as u8);
        for (script, _) in outputs {
            tx.extend(txout(4_000, script));
        }
        tx.extend([0; 4]);

        let mut bytes = b"psbt\xff".to_vec();
        bytes.extend(field(0, &[], &tx));
        bytes.extend(globals);
        bytes.push(0);
        for (script, fields) in inputs {
            bytes.extend(field(1, &[], &txout(20_000, script)));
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
    fn only_decoded_mainnet_account_zero_public_payloads() {
        let bytes = hex(ZPUB);
        assert_eq!(bytes.len(), 78);
        for n in 0..78 {
            assert!(Account::from_trusted_zpub(&bytes[..n], MASTER).is_err());
        }
        let mut longer = bytes.clone();
        longer.push(0);
        assert!(Account::from_trusted_zpub(&longer, MASTER).is_err());

        for (range, replacement) in [
            (0..4, "0488b21e"), // xpub
            (0..4, "045f1cf6"), // vpub
            (0..4, "04b2430c"), // private version, still only public test bytes
            (4..5, "02"),
            (9..13, "00000000"),
            (9..13, "80000001"),
        ] {
            let mut bad = bytes.clone();
            bad[range].copy_from_slice(&hex(replacement));
            assert_eq!(
                Account::from_trusted_zpub(&bad, MASTER).err(),
                Some(AccountError::InvalidHeader)
            );
        }
        for point in [vec![0; 33], hex(INVALID.key)] {
            let mut bad = bytes.clone();
            bad[45..].copy_from_slice(&point);
            assert_eq!(
                Account::from_trusted_zpub(&bad, MASTER).err(),
                Some(AccountError::InvalidPoint)
            );
        }
    }

    #[test]
    fn host_global_xpub_cannot_replace_local_chain_code_or_fingerprint() {
        // The host supplies the very account that would make its input pass.
        let mut host = hex(ZPUB);
        host[..4].copy_from_slice(&hex("0488b21e"));
        let global = field(1, &host, &hex("73c5da0a540000800000008000000080"));
        let bytes = psbt(&[RECEIVE.input()], &[CHANGE.output()], &global);
        let checked = check(&bytes).unwrap();
        assert!(account().inspect(&checked).is_ok());

        let mut other = hex(ZPUB);
        other[13] ^= 1;
        let local = Account::from_trusted_zpub(&other, MASTER).unwrap();
        assert_eq!(
            local.inspect(&checked).err(),
            Some(Error::Input {
                index: 0,
                cause: Cause::KeyMismatch
            })
        );
        let parent = [0x7e, 0xf3, 0x2b, 0xdb];
        let local = Account::from_trusted_zpub(&hex(ZPUB), parent).unwrap();
        assert_eq!(
            local.inspect(&checked).err(),
            Some(Error::Input {
                index: 0,
                cause: Cause::FingerprintMismatch
            })
        );
    }

    #[test]
    fn matching_vectors_keep_every_payment_and_the_original_checked_bytes() {
        let unclaimed = (CHANGE.script, vec![]);
        let bytes = psbt(
            &[RECEIVE.input(), NEXT.input(), CHANGE.input()],
            &[unclaimed.clone(), CHANGE.output(), NEXT.output()],
            &[],
        );
        let checked = check(&bytes).unwrap();
        let report = account().inspect(&checked).unwrap();
        assert_eq!(report.change_index(), Some(1));
        assert!(std::ptr::eq(report.checked(), &checked));
        let payments: Vec<_> = report
            .checked()
            .payments()
            .map(|p| (p.index, p.amount, p.script.to_vec()))
            .collect();
        assert_eq!(
            payments,
            [
                (0, 4_000, hex(CHANGE.script)),
                (1, 4_000, hex(CHANGE.script)),
                (2, 4_000, hex(NEXT.script))
            ]
        );

        let bytes = psbt(&[CHANGE.input()], &[unclaimed, RECEIVE.output()], &[]);
        let checked = check(&bytes).unwrap();
        assert_eq!(account().inspect(&checked).unwrap().change_index(), None);
        assert_eq!(checked.payments().count(), 2);
    }

    fn refusal(inputs: &[Entry], outputs: &[Entry]) -> Option<Error> {
        let bytes = psbt(inputs, outputs, &[]);
        account().inspect(&check(&bytes).unwrap()).err()
    }

    #[test]
    fn any_foreign_input_refuses_the_whole_transaction() {
        for (coin, cause) in [
            (FOREIGN, Cause::FingerprintMismatch),
            (
                Coin {
                    fingerprint: MASTER,
                    ..FOREIGN
                },
                Cause::KeyMismatch,
            ),
        ] {
            for index in [0, 1] {
                let mut inputs = [RECEIVE.input(), NEXT.input()];
                inputs[index] = coin.input();
                assert_eq!(
                    refusal(&inputs, &[CHANGE.output()]),
                    Some(Error::Input { index, cause })
                );
            }
        }
    }

    #[test]
    fn malformed_or_inconsistent_claims_fail_even_after_a_valid_change() {
        for (coin, cause) in [
            (
                Coin {
                    fingerprint: [0x73, 0xc5, 0xda, 0x0b],
                    ..RECEIVE
                },
                Cause::FingerprintMismatch,
            ),
            (Coin { index: 0, ..NEXT }, Cause::KeyMismatch),
            (
                Coin {
                    branch: 1,
                    ..RECEIVE
                },
                Cause::KeyMismatch,
            ),
            (
                Coin {
                    script: RECEIVE.script,
                    ..CHANGE
                },
                Cause::Origin(origin::Error::KeyMismatch),
            ),
            (INVALID, Cause::InvalidPoint),
            (
                Coin {
                    key: "04ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff",
                    ..INVALID
                },
                Cause::Origin(origin::Error::InvalidKeyEncoding),
            ),
            (
                Coin {
                    branch: 2,
                    ..CHANGE
                },
                Cause::Origin(origin::Error::InvalidPath),
            ),
            (
                Coin {
                    index: 100_000,
                    ..CHANGE
                },
                Cause::Origin(origin::Error::InvalidPath),
            ),
            (
                Coin {
                    index: 1 << 31,
                    ..RECEIVE
                },
                Cause::Origin(origin::Error::InvalidPath),
            ),
        ] {
            assert_eq!(
                refusal(&[NEXT.input(), coin.input()], &[CHANGE.output()]),
                Some(Error::Input { index: 1, cause })
            );
            assert_eq!(
                refusal(&[NEXT.input()], &[CHANGE.output(), coin.output()]),
                Some(Error::Output { index: 1, cause })
            );
        }
    }

    #[test]
    fn legacy_payment_cannot_be_claimed_as_native_change() {
        let legacy = "76a9143e34985dca6fddc9fb369940e4c7d8e2873f529c88ac";
        let bytes = psbt(&[RECEIVE.input()], &[(legacy, vec![])], &[]);
        assert_eq!(
            account()
                .inspect(&check(&bytes).unwrap())
                .unwrap()
                .change_index(),
            None
        );
        assert_eq!(
            refusal(&[RECEIVE.input()], &[(legacy, CHANGE.output().1)]),
            Some(Error::Output {
                index: 0,
                cause: Cause::Origin(origin::Error::NotP2wpkh)
            })
        );
    }

    #[test]
    fn required_inputs_and_unambiguous_claims() {
        let missing = (RECEIVE.script, vec![]);
        assert_eq!(
            refusal(&[NEXT.input(), missing], &[CHANGE.output()]),
            Some(Error::Input {
                index: 1,
                cause: Cause::Origin(origin::Error::MissingInputClaim)
            })
        );
        let ambiguous = |kind| {
            (
                CHANGE.script,
                [CHANGE.entry(kind).1, RECEIVE.entry(kind).1].concat(),
            )
        };
        let cause = Cause::Origin(origin::Error::MultipleClaims);
        assert_eq!(
            refusal(&[NEXT.input(), ambiguous(6)], &[CHANGE.output()]),
            Some(Error::Input { index: 1, cause })
        );
        assert_eq!(
            refusal(&[NEXT.input()], &[CHANGE.output(), ambiguous(2)]),
            Some(Error::Output { index: 1, cause })
        );
    }

    #[test]
    fn second_change_fails_at_its_own_position() {
        for (outputs, index) in [
            ([CHANGE.output(), CHANGE.output(), RECEIVE.output()], 1),
            ([NEXT.output(), LAST_CHANGE.output(), CHANGE.output()], 2),
        ] {
            assert_eq!(
                refusal(&[NEXT.input()], &outputs),
                Some(Error::Output {
                    index,
                    cause: Cause::SecondChange
                })
            );
        }
    }

    #[test]
    fn maximum_claims_boundary_indices_opaque_fields_and_last_position_failures() {
        let opaque = field(0xfc, &[1, 42, 0], &[6, 2, 0xff]);
        let mut inputs = vec![LAST_CHANGE.input(); 16];
        let mut outputs = vec![LAST_RECEIVE.output(); 16];
        inputs[0].1.extend(&opaque);
        outputs[0].1.extend(&opaque);
        outputs[15] = LAST_CHANGE.output();
        let bytes = psbt(&inputs, &outputs, &opaque);
        let checked = check(&bytes).unwrap();
        let report = account().inspect(&checked).unwrap();
        assert_eq!(report.change_index(), Some(15));
        assert_eq!(report.checked().payments().count(), 16);
        assert!(report.checked().psbt().bytes() == bytes);

        outputs[15] = Coin {
            branch: 1,
            ..LAST_RECEIVE
        }
        .output();
        assert_eq!(
            refusal(&inputs, &outputs),
            Some(Error::Output {
                index: 15,
                cause: Cause::KeyMismatch
            })
        );
        inputs[15] = Coin {
            fingerprint: MASTER,
            ..FOREIGN
        }
        .input();
        assert_eq!(
            refusal(&inputs, &outputs),
            Some(Error::Input {
                index: 15,
                cause: Cause::KeyMismatch
            })
        );
    }
}
