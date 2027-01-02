//! BIP174/371 and ADR 0004 boundaries from one fixed, unsigned example.
#[cfg(test)]
mod tests {
    use bitcoin_hashes::sha256;
    use wallet_core::policy::{check, Limit, MoneyLimit, Refusal, MAX_FEE, MAX_MONEY};
    use wallet_core::psbt::{MapRef, Pair, Psbt, PsbtError};
    use wallet_core::script::OutputKind;
    use wallet_core::tx::TxError;

    // One 100,000-sat P2WPKH input with both UTXO records. Two P2WPKH
    // payments of 60,000 and 39,000 sats. No signature or ownership claim.
    const BASE_VECTOR_HEX: &str = "70736274ff0100710200000001eb4f00d9f5e1c14d053ffd25381965e0902620e7f2ab97e67a6c04b0b28cc62c0000000000fdffffff0260ea00000000000016001422222222222222222222222222222222222222225898000000000000160014333333333333333333333333333333333333333300000000000100520200000001aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa0700000000ffffffff01a086010000000000160014751e76e8199196d454941c45d1b3a323f1433bd60000000001011fa086010000000000160014751e76e8199196d454941c45d1b3a323f1433bd622060279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f8179818d34db33f5400008000000080000000800000000000000000000022020279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f8179818d34db33f540000800000008000000080010000000000000000";

    fn hex_vector() -> Vec<u8> {
        BASE_VECTOR_HEX
            .as_bytes()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
            .collect()
    }

    #[test]
    fn base_vector_and_all_no_panic_mutations() {
        let base = hex_vector();
        assert_eq!(base.len(), 364);
        let checked = check(&base).expect("base vector is accepted");
        assert_eq!(checked.spent(), 100_000);
        assert_eq!(checked.fee(), 1_000);
        let payments: Vec<_> = checked.payments().collect();
        assert_eq!(payments.len(), 2);
        assert_eq!(payments[0].index, 0);
        assert_eq!(payments[0].amount, 60_000);
        assert_eq!(payments[1].index, 1);
        assert_eq!(payments[1].amount, 39_000);

        for (payment, tag) in payments.iter().zip([0x22, 0x33]) {
            assert_eq!(payment.kind, OutputKind::P2wpkh);
            assert_eq!(payment.script, [vec![0, 20], vec![tag; 20]].concat());
        }
        for end in 0..=base.len() {
            let _ = check(&base[..end]);
        }
        let mut substitutions = 0;
        let mut changed = base.clone();
        for (position, &original) in base.iter().enumerate() {
            for replacement in 0u8..=255 {
                if replacement != original {
                    changed[position] = replacement;
                    let _ = check(&changed);
                    substitutions += 1;
                }
            }
            changed[position] = original;
        }
        assert_eq!(substitutions, 92_820);
    }

    // An independent wire builder. Offsets in the base are fixed and the exact
    // round trip below guards them against accidental drift.
    type Field = (u64, Vec<u8>, Vec<u8>);
    type Fields = Vec<Field>;

    #[derive(Clone)]
    struct Example {
        global: Fields,
        inputs: Vec<Fields>,
        outputs: Vec<Fields>,
    }

    fn size(out: &mut Vec<u8>, n: u64) {
        match n {
            0..=252 => out.push(n as u8),
            253..=65535 => {
                out.push(253);
                out.extend((n as u16).to_le_bytes());
            }
            65536..=0xffff_ffff => {
                out.push(254);
                out.extend((n as u32).to_le_bytes());
            }
            _ => {
                out.push(255);
                out.extend(n.to_le_bytes());
            }
        }
    }

    fn blob(out: &mut Vec<u8>, bytes: &[u8]) {
        size(out, bytes.len() as u64);
        out.extend(bytes);
    }

    impl Example {
        fn base() -> Self {
            let b = hex_vector();
            Self {
                global: vec![(0, vec![], b[8..121].to_vec())],
                inputs: vec![vec![
                    (0, vec![], b[125..207].to_vec()),
                    (1, vec![], b[210..241].to_vec()),
                    (6, b[243..276].to_vec(), b[277..301].to_vec()),
                ]],
                outputs: vec![
                    vec![],
                    vec![(2, b[305..338].to_vec(), b[339..363].to_vec())],
                ],
            }
        }

        fn wire(&self) -> Vec<u8> {
            let mut out = b"psbt\xff".to_vec();
            for map in std::iter::once(&self.global)
                .chain(&self.inputs)
                .chain(&self.outputs)
            {
                for (kind, data, value) in map {
                    let mut key = vec![];
                    size(&mut key, *kind);
                    key.extend(data);
                    blob(&mut out, &key);
                    blob(&mut out, value);
                }
                out.push(0);
            }
            out
        }

        fn tx(&mut self) -> &mut Vec<u8> {
            &mut self.global[0].2
        }
        fn previous(&mut self) -> &mut Vec<u8> {
            &mut self.inputs[0][0].2
        }
        fn witness_utxo(&mut self) -> &mut Vec<u8> {
            &mut self.inputs[0][1].2
        }

        fn accepted(&self) {
            check(&self.wire()).unwrap();
        }
        fn refuses(&self, why: Refusal) {
            assert_eq!(check(&self.wire()).unwrap_err(), why);
        }
        fn malformed(&self, why: PsbtError) {
            assert_eq!(Psbt::parse(&self.wire()).unwrap_err(), why);
        }

        // Repeat the original input/output templates with matching map counts.
        // Witness-only inputs let amount tests vary one value without changing a txid.
        fn counts(n: u8, m: u8) -> Self {
            let mut e = Self::base();
            let tx = e.tx().clone();
            let mut bytes = tx[..4].to_vec();
            bytes.push(n);
            for i in 0..n {
                let mut input = tx[5..46].to_vec();
                input[0] ^= i;
                bytes.extend(input);
            }
            bytes.push(m);
            for _ in 0..m {
                bytes.extend(&tx[47..78]);
            }
            bytes.extend([0; 4]);
            *e.tx() = bytes;
            e.inputs = vec![vec![e.inputs[0][1].clone()]; usize::from(n)];
            e.outputs = vec![vec![]; usize::from(m)];
            e
        }
    }

    fn with_witness(tx: &[u8], stacks: &[u8]) -> Vec<u8> {
        let lock = tx.len().checked_sub(4).unwrap();
        [&tx[..4], &[0, 1], &tx[4..lock], stacks, &tx[lock..]].concat()
    }

    #[test]
    fn previous_transaction_witness_framing_and_outpoint() {
        let mut e = Example::base();
        assert_eq!(e.wire(), hex_vector());
        e.accepted();
        let legacy = e.previous().clone();
        // Only the witness serialization changes. The outpoint stays identical.
        for stack in [&[1, 0][..], &[2, 1, 0xaa, 2, 0xbb, 0xcc]] {
            *e.previous() = with_witness(&legacy, stack);
            e.accepted();
        }
        let bad = PsbtError::BadValue {
            map: MapRef::Input(0),
            key_type: 0,
        };
        // Stack count, item length, missing item, noncanonical framing or oversized item.
        for stack in [
            &[0][..],
            &[],
            &[253],
            &[253, 1, 0, 0],
            &[1, 253, 0, 0],
            &[1, 253],
            &[2, 0],
            &[1, 9, 0],
            &[1, 254, 1, 0, 0, 2],
        ] {
            *e.previous() = with_witness(&legacy, stack);
            e.malformed(bad);
        }
        let valid = with_witness(&legacy, &[1, 0]);
        for flag in [0, 2, 3, 255] {
            *e.previous() = valid.clone();
            e.previous()[5] = flag; // flag only
            e.malformed(bad);
        }
        *e.previous() = valid.clone();
        e.previous().push(0); // suffix after lock time
        e.malformed(bad);
        *e.previous() = valid.clone();
        e.previous().pop(); // short lock time
        e.malformed(bad);
        *e.previous() = valid.clone();
        e.previous().splice(6..7, [253, 1, 0]); // equivalent, noncanonical input count
        e.malformed(bad);
        *e.previous() = valid;
        let mismatch = PsbtError::PreviousTxMismatch { input: 0 };
        e.tx()[5] ^= 1; // claimed hash
        e.malformed(mismatch);
        e.tx()[5] ^= 1;
        e.tx()[37] = 1; // one beyond the last previous output
        e.malformed(mismatch);
        e.tx()[37] = 0;
        for pos in [0, 11] {
            // witness amount, then script payload
            e.witness_utxo()[pos] ^= 1;
            Psbt::parse(&e.wire()).unwrap();
            e.refuses(Refusal::PreviousTxMismatch { input: 0 });
            e.witness_utxo()[pos] ^= 1;
        }
        e.accepted();
        *e.tx() = with_witness(e.tx(), &[1, 0]); // global unsigned tx remains legacy only
        e.malformed(PsbtError::UnsignedTx(TxError::NoInputsOrWitnessFormat));
    }

    #[test]
    fn every_previous_input_needs_a_stack_and_only_the_selected_output_matters() {
        let mut e = Example::base();
        let mut tx = e.previous().clone();
        let input = tx[5..46].to_vec();
        tx[4] = 2;
        tx.splice(5..5, input);
        tx[87] = 2;
        tx.splice(88..88, [0; 9]); // extra empty first output
        let txid = sha256::Hash::hash(sha256::Hash::hash(&tx).as_ref()).to_byte_array();
        e.tx()[5..37].copy_from_slice(&txid);
        e.tx()[37] = 1;
        *e.previous() = tx.clone();
        e.accepted();
        for stacks in [&[0, 1, 0][..], &[1, 0, 0]] {
            *e.previous() = with_witness(&tx, stacks);
            e.accepted();
        }
        for stacks in [&[0, 0][..], &[1, 0]] {
            // all empty or last stack omitted
            *e.previous() = with_witness(&tx, stacks);
            e.malformed(PsbtError::BadValue {
                map: MapRef::Input(0),
                key_type: 0,
            });
        }
    }

    #[test]
    fn every_map_preserves_pair_order_and_full_keys() {
        let mut e = Example::counts(2, 2);
        e.global.push((1, vec![0; 78], vec![1, 2, 3, 4]));
        for (n, map) in std::iter::once(&mut e.global)
            .chain(&mut e.inputs)
            .chain(&mut e.outputs)
            .enumerate()
        {
            map.push((0xfc, vec![1, 42, 3], vec![n as u8]));
            map.push((u64::MAX, vec![], vec![3, 2, 1]));
            map.push((0xfc, vec![1, 42, 4], vec![]));
            map.push((0x0200_0001, vec![n as u8], vec![4, 5]));
        }
        let raw = e.wire();
        let psbt = Psbt::parse(&raw).unwrap();
        let maps = [
            psbt.global(),
            psbt.input(0).unwrap(),
            psbt.input(1).unwrap(),
            psbt.output(0).unwrap(),
            psbt.output(1).unwrap(),
        ];
        let expected = std::iter::once(&e.global)
            .chain(&e.inputs)
            .chain(&e.outputs);
        for (map, fields) in maps.into_iter().zip(expected) {
            let pairs = fields.iter().map(|(kind, data, value)| Pair {
                key_type: *kind,
                key_data: data,
                value,
            });
            assert!(map.pairs().eq(pairs));
        }
    }

    #[test]
    fn framing_and_map_boundaries() {
        let base = Example::base();
        base.accepted();
        let raw = base.wire();
        let mut wrong = raw.clone();
        wrong[4] ^= 1; // magic
        assert_eq!(Psbt::parse(&wrong).unwrap_err(), PsbtError::BadMagic);
        let mut extra = raw.clone();
        extra.push(0); // one extra separator
        assert_eq!(Psbt::parse(&extra).unwrap_err(), PsbtError::TrailingBytes);
        // Change only the global key length encoding. At MAX_SIZE the key is
        // truncated, whereas MAX_SIZE+1 fails before any key bytes are read.
        for (length, error) in [
            (&[253, 1, 0][..], PsbtError::NonCanonicalSize),
            (&[254, 0, 0, 0, 2], PsbtError::Truncated),
            (&[254, 1, 0, 0, 2], PsbtError::OversizedLength),
        ] {
            let bytes = [&raw[..5], length, &raw[6..]].concat();
            assert_eq!(Psbt::parse(&bytes).unwrap_err(), error);
        }
        // Nonminimal key type, then a truncated key type.
        for (key, err) in [
            (&[3, 253, 0, 0][..], PsbtError::NonCanonicalSize),
            (&[1, 253], PsbtError::Truncated),
        ] {
            let bytes = [&raw[..5], key, &raw[7..]].concat();
            assert_eq!(Psbt::parse(&bytes).unwrap_err(), err);
        }
        for map in [MapRef::Global, MapRef::Input(0), MapRef::Output(1)] {
            let mut e = base.clone();
            let fields = match map {
                MapRef::Global => &mut e.global,
                MapRef::Input(i) => &mut e.inputs[i],
                MapRef::Output(i) => &mut e.outputs[i],
            };
            let mut other = fields[0].clone();
            other.2.push(0); // value differs, full key repeats
            fields.push(other);
            e.malformed(PsbtError::DuplicateKey(map));
        }

        let mut e = base.clone();
        e.global.clear(); // omit unsigned tx
        e.malformed(PsbtError::NoUnsignedTx);
        let mut e = base.clone();
        e.global.push((0xfb, vec![], vec![0; 4]));
        e.accepted();
        e.global[1].2[0] = 1; // version
        e.refuses(Refusal::NotVersion0);
        let mut e = base.clone();
        e.tx().splice(41..42, [1, 0]); // nonempty scriptSig
        e.refuses(Refusal::ScriptSigNotEmpty { input: 0 });
        let mut e = base.clone();
        e.tx().pop(); // incomplete lock time
        e.malformed(PsbtError::UnsignedTx(TxError::Truncated));
        // Remove one required map at a time, ending at the previous separator.
        for (end, map) in [
            (122, MapRef::Input(0)),
            (302, MapRef::Output(0)),
            (303, MapRef::Output(1)),
        ] {
            assert_eq!(
                Psbt::parse(&raw[..end]).unwrap_err(),
                PsbtError::MissingMap(map)
            );
        }
    }

    #[test]
    fn resource_limits_are_inclusive() {
        let mut e = Example::base();
        // An opaque field takes five bytes of framing here.
        let padding = 65_536usize
            .checked_sub(e.wire().len())
            .unwrap()
            .checked_sub(5)
            .unwrap();
        e.global.push((0x77, vec![], vec![0; padding]));
        assert_eq!(e.wire().len(), 65_536);
        e.accepted();
        e.global[1].2.push(0); // one more payload byte
        e.refuses(Refusal::OverLimit(Limit::Bytes));
        let mut raw = e.wire();
        raw[0] = 0; // size takes priority over magic
        assert_eq!(Psbt::parse(&raw).unwrap_err(), PsbtError::TooLarge);

        Example::counts(16, 16).accepted();
        for (n, m, limit) in [(17, 16, Limit::Inputs), (16, 17, Limit::Outputs)] {
            let mut e = Example::counts(n, m); // one extra input or output
            e.refuses(Refusal::OverLimit(limit));
            e.inputs.clear();
            e.outputs.clear(); // even with all maps missing, reject the count first
            e.refuses(Refusal::OverLimit(limit));
        }
    }

    #[test]
    fn payment_and_input_policy() {
        Example::counts(1, 1).accepted();
        Example::counts(1, 0).refuses(Refusal::NoOutputs); // output count
        let base = Example::base();
        base.accepted();
        let mut e = base.clone();
        e.inputs[0].remove(1); // witness UTXO
        e.refuses(Refusal::MissingSpentOutput { input: 0 });
        let mut e = base.clone();
        e.witness_utxo()[9] = 1; // spent script version
        e.refuses(Refusal::SpentOutputNotP2wpkh { input: 0 });
        let mut e = base.clone();
        e.inputs[0].push((3, vec![], 0x21u32.to_le_bytes().to_vec()));
        e.accepted();
        e.inputs[0][3].2[0] = 1; // hash type lacks UNIFIED
        e.refuses(Refusal::HashType { input: 0 });
        // Change only the first payment script, preserving the two amounts.
        for (kind, script) in [
            (OutputKind::P2wpkh, [vec![0, 20], vec![2; 20]].concat()),
            (OutputKind::P2wsh, [vec![0, 32], vec![3; 32]].concat()),
            (OutputKind::P2tr, [vec![0x51, 32], vec![4; 32]].concat()),
            (
                OutputKind::P2pkh,
                [vec![0x76, 0xa9, 20], vec![5; 20], vec![0x88, 0xac]].concat(),
            ),
            (
                OutputKind::P2sh,
                [vec![0xa9, 20], vec![6; 20], vec![0x87]].concat(),
            ),
        ] {
            let mut e = base.clone();
            let mut replacement = vec![];
            blob(&mut replacement, &script);
            e.tx().splice(55..78, replacement);
            let raw = e.wire();
            let checked = check(&raw).unwrap();
            let first = checked.payments().next().unwrap();
            assert_eq!((first.kind, first.script), (kind, script.as_slice()));
            e.tx()[56] = 0x6a; // unsupported first opcode
            e.refuses(Refusal::UnsupportedOutput { output: 0 });
        }
    }

    #[test]
    fn signed_and_unsupported_input_fields() {
        let base = Example::base();
        base.accepted();
        // Add a single field to input zero of the accepted example.
        for (key_type, key_len, value) in [
            (2, 33, vec![1]),
            (7, 0, vec![]),
            (8, 0, vec![1, 0]),
            (0x13, 0, vec![0; 64]),
            (0x14, 64, vec![0; 65]),
        ] {
            let mut e = base.clone();
            e.inputs[0].push((key_type, vec![2; key_len], value));
            e.refuses(Refusal::AlreadySigned { input: 0 });
        }
        for (key_type, key_len, value) in [
            (4, 0, vec![]),
            (5, 0, vec![]),
            (10, 20, vec![1]),
            (11, 32, vec![1]),
            (12, 20, vec![1]),
            (13, 32, vec![1]),
            (0x15, 33, vec![0xc0]),
            (0x16, 32, vec![0; 5]),
            (0x17, 0, vec![0; 32]),
            (0x18, 0, vec![0; 32]),
        ] {
            let mut e = base.clone();
            e.inputs[0].push((key_type, vec![2; key_len], value));
            e.refuses(Refusal::UnsupportedField { input: 0, key_type });
        }
    }

    #[test]
    fn monetary_boundaries() {
        // Two witness-only inputs and two payments. Change exactly one amount
        // between each accepted limit and the first rejected value.
        fn amounts(a: u64, b: u64, c: u64, d: u64) -> Example {
            let mut e = Example::counts(2, 2);
            e.inputs[0][0].2[..8].copy_from_slice(&a.to_le_bytes());
            e.inputs[1][0].2[..8].copy_from_slice(&b.to_le_bytes());
            e.tx()[88..96].copy_from_slice(&c.to_le_bytes());
            e.tx()[119..127].copy_from_slice(&d.to_le_bytes());
            e
        }
        let max = MAX_MONEY;
        amounts(max, 0, max, 0).accepted();
        amounts(max + 1, 0, max, 0).refuses(Refusal::Money(MoneyLimit::Amount)); // input amount
        amounts(max, 0, max + 1, 0).refuses(Refusal::Money(MoneyLimit::Amount)); // output amount
        amounts(max, 1, max, 0).refuses(Refusal::Money(MoneyLimit::Total)); // input total
        amounts(max, 0, max, 1).refuses(Refusal::Money(MoneyLimit::Total)); // output total
        amounts(1, 1, 1, 1).accepted();
        amounts(1, 1, 1, 2).refuses(Refusal::Money(MoneyLimit::OutputsExceedInputs)); // paid
        amounts(MAX_FEE, 1, 1, 0).accepted();
        amounts(MAX_FEE, 1, 0, 0).refuses(Refusal::Money(MoneyLimit::Fee)); // fee
    }

    // Override one field (or add it when absent). Every malformed encoding
    // must report the exact map and type, even when policy would refuse it.
    fn field(map: MapRef, kind: u64, key: &[u8], value: &[u8]) -> Result<(), PsbtError> {
        let mut e = Example::base();
        let fields = match map {
            MapRef::Input(i) => &mut e.inputs[i],
            MapRef::Output(i) => &mut e.outputs[i],
            MapRef::Global => &mut e.global,
        };
        fields.retain(|f| f.0 != kind);
        fields.push((kind, key.to_vec(), value.to_vec()));
        Psbt::parse(&e.wire()).map(|_| ())
    }

    #[test]
    fn recognized_fields_have_exact_key_and_value_shapes() {
        use MapRef::{Global, Input, Output};
        // Type, allowed key-data length, example of a well-formed value.
        let base = Example::base();
        for (map, key_type, len, value) in [
            (Global, 0, 0, base.global[0].2.clone()),
            (Global, 1, 78, vec![0; 12]),
            (Global, 0xfb, 0, vec![0; 4]),
            (Input(0), 0, 0, base.inputs[0][0].2.clone()),
            (Input(0), 1, 0, base.inputs[0][1].2.clone()),
            (Input(0), 2, 33, vec![1]),
            (Input(0), 3, 0, vec![0; 4]),
            (Input(0), 4, 0, vec![]),
            (Input(0), 5, 0, vec![]),
            (Input(0), 6, 65, vec![0; 8]),
            (Input(0), 7, 0, vec![]),
            (Input(0), 8, 0, vec![1, 0]),
            (Input(0), 10, 20, vec![]),
            (Input(0), 11, 32, vec![]),
            (Input(0), 12, 20, vec![]),
            (Input(0), 13, 32, vec![]),
            (Input(0), 0x13, 0, vec![0; 64]),
            (Input(0), 0x14, 64, vec![0; 65]),
            (Input(0), 0x17, 0, vec![0; 32]),
            (Input(0), 0x18, 0, vec![0; 32]),
            (Output(0), 0, 0, vec![]),
            (Output(0), 1, 0, vec![]),
            (Output(0), 2, 33, vec![0; 4]),
            (Output(0), 5, 0, vec![0; 32]),
        ] {
            let mut key = vec![2; len];
            field(map, key_type, &key, &value).unwrap();
            key.push(0); // one extra key byte
            assert_eq!(
                field(map, key_type, &key, &value),
                Err(PsbtError::BadKeyData { map, key_type })
            );
            key.pop();
            // Shorten only a fixed-size or structured value, leaving the key intact.
            if value.len() >= 2 {
                let mut short = value;
                if short.len() == 65 {
                    short.pop();
                } // both 64 and 65 are valid
                short.pop();
                let error = if map == Global && key_type == 0 {
                    PsbtError::UnsignedTx(TxError::Truncated)
                } else {
                    PsbtError::BadValue { map, key_type }
                };
                assert_eq!(field(map, key_type, &key, &short), Err(error));
            }
        }
        // Final scriptWitness count, item length, trailing byte.
        for value in [&[253, 1, 0, 0][..], &[1, 2, 1], &[1, 0, 1]] {
            assert_eq!(
                field(Input(0), 8, &[], value),
                Err(PsbtError::BadValue {
                    map: Input(0),
                    key_type: 8
                })
            );
        }
    }

    #[test]
    fn taproot_derivation_paths() {
        for (map, key_type) in [(MapRef::Input(0), 0x16), (MapRef::Output(0), 7)] {
            let key = [3; 32];
            let many = [vec![2], vec![7; 64], vec![8; 4], vec![9; 8]].concat();
            for value in [&[0; 5][..], &many] {
                field(map, key_type, &key, value).unwrap();
            }
            for len in [31, 33] {
                // x-only key length
                assert_eq!(
                    field(map, key_type, &vec![3; len], &many),
                    Err(PsbtError::BadKeyData { map, key_type })
                );
            }
            // Truncated count, nonminimal count, short hash, short fingerprint,
            // then each possible non-whole path element.
            for value in [
                &[253][..],
                &[253, 0, 0, 0, 0, 0, 0],
                &many[..64],
                &many[..68],
                &many[..70],
                &many[..71],
                &many[..72],
            ] {
                assert_eq!(
                    field(map, key_type, &key, value),
                    Err(PsbtError::BadValue { map, key_type })
                );
            }
        }
    }

    #[test]
    fn taproot_leaf_and_tree_grammar() {
        let map = MapRef::Input(0);
        for len in [33, 4129] {
            // control block endpoints, script then leaf version
            field(map, 0x15, &vec![0; len], &[0x51, 0xc0]).unwrap();
            field(map, 0x15, &vec![0; len], &[0xc0]).unwrap();
        }
        for len in [32, 34, 4130, 4161] {
            // control block size only
            assert_eq!(
                field(map, 0x15, &vec![0; len], &[0xc0]),
                Err(PsbtError::BadKeyData {
                    map,
                    key_type: 0x15
                })
            );
        }
        assert_eq!(
            field(map, 0x15, &[0; 33], &[]),
            Err(PsbtError::BadValue {
                map,
                key_type: 0x15
            })
        );
        let map = MapRef::Output(0);
        let single = [0, 0xc0, 1, 0x51];
        let tree = [2, 0xc0, 1, 1, 2, 0xc0, 1, 2, 1, 0xc0, 1, 3];
        field(map, 6, &[], &single).unwrap();
        field(map, 6, &[], &tree).unwrap();
        assert_eq!(
            field(map, 6, &[0], &tree),
            Err(PsbtError::BadKeyData { map, key_type: 6 })
        );
        let bad = Err(PsbtError::BadValue { map, key_type: 6 });
        // Keep the leaves but break DFS order. Also check every incomplete prefix.
        let reordered = [&tree[..4], &tree[8..], &tree[4..8]].concat();
        assert_eq!(field(map, 6, &[], &reordered), bad);
        for value in [&tree[..], &single] {
            for n in 0..value.len() {
                assert_eq!(field(map, 6, &[], &value[..n]), bad);
            }
        }
        // Noncanonical or truncated script length, too few bytes, trailing data.
        for value in [
            &[0, 0xc0, 253, 1, 0, 0x51][..],
            &[0, 0xc0, 253, 1],
            &[0, 0xc0, 2, 0x51],
            &[0, 0xc0, 1, 0x51, 0],
        ] {
            assert_eq!(field(map, 6, &[], value), bad);
        }
    }

    #[test]
    fn global_xpub_depth_matches_the_path() {
        let mut key = [0; 78];
        key[4] = 1;
        field(MapRef::Global, 1, &key, &[0; 8]).unwrap();
        for len in [4, 12] {
            // remove or add one path element
            assert_eq!(
                field(MapRef::Global, 1, &key, &vec![0; len]),
                Err(PsbtError::BadValue {
                    map: MapRef::Global,
                    key_type: 1
                })
            );
        }
    }

    #[test]
    fn unsigned_transaction_count_and_end_boundaries() {
        Example::base().accepted();
        for (count, error) in [
            (&[0][..], TxError::NoInputsOrWitnessFormat),
            (&[253, 1, 0], TxError::NonCanonicalSize),
            (&[254, 1, 0, 0, 2], TxError::OversizedLength),
        ] {
            let mut e = Example::base();
            e.tx().splice(4..5, count.iter().copied()); // input count only
            e.malformed(PsbtError::UnsignedTx(error));
        }
        let mut e = Example::base();
        e.tx().push(0); // byte after lock time inside the unsigned transaction
        e.malformed(PsbtError::UnsignedTx(TxError::TrailingBytes));
    }
}
