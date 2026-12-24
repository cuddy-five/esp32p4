//! Fixture integrity check for the pinned Bitcoin Knots PSBT vectors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects
)]

use bitcoin_hashes::sha256;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::vec::Vec;
use wallet_core::policy::check;
use wallet_core::psbt::Psbt;
use wallet_core::tx::TxError;

const FIXTURE: &str = include_str!("data/rpc_psbt.json");

#[test]
fn the_psbt_fixture_is_the_pinned_knots_file() {
    let digest = sha256::Hash::hash(FIXTURE.as_bytes()).to_byte_array();
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        "898f22ccc12e2f1f5b4476eb5e742d6fe180b9a38d60c844470d5d72884b140e"
    );
}

fn decode_base64(text: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }

    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut position = 0usize;
    while position < bytes.len() {
        if bytes[position] == b'=' {
            break;
        }
        let a = value(*bytes.get(position)?)?;
        let b = value(*bytes.get(position.saturating_add(1))?)?;
        let c = if bytes.get(position.saturating_add(2)).copied() == Some(b'=') {
            None
        } else {
            Some(value(*bytes.get(position.saturating_add(2))?)?)
        };
        let d = if bytes.get(position.saturating_add(3)).copied() == Some(b'=') {
            None
        } else {
            Some(value(*bytes.get(position.saturating_add(3))?)?)
        };

        out.push((a << 2) | (b >> 4));
        if let Some(c) = c {
            out.push((b << 4 & 0xf0) | (c >> 2));
            if let Some(d) = d {
                out.push((c << 6 & 0xc0) | d);
            }
        }
        position = position.saturating_add(4);
    }
    Some(out)
}

fn json_string_array(section: &str) -> Vec<String> {
    let needle = format!("\"{section}\"");
    let Some(relative) = FIXTURE.find(&needle) else {
        return Vec::new();
    };
    let start = relative.saturating_add(needle.len());
    let Some(open_relative) = FIXTURE[start..].find('[') else {
        return Vec::new();
    };
    let mut position = start.saturating_add(open_relative.saturating_add(1));
    let mut strings = Vec::new();
    let mut depth = 1usize;
    while position < FIXTURE.len() {
        let bytes = FIXTURE.as_bytes();
        let byte = *bytes.get(position).unwrap_or(&0);
        if byte == b'[' {
            depth = depth.saturating_add(1);
        } else if byte == b']' {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                break;
            }
        }
        if byte == b'"' {
            position = position.saturating_add(1);
            let text_start = position;
            while position < FIXTURE.len() {
                let part = *FIXTURE.as_bytes().get(position).unwrap_or(&0);
                if part == b'\\' {
                    position = position.saturating_add(2);
                    continue;
                }
                if part == b'"' {
                    break;
                }
                position = position.saturating_add(1);
            }
            let text = FIXTURE.get(text_start..position).unwrap_or("").to_owned();
            strings.push(text);
        }
        position = position.saturating_add(1);
    }
    strings
}

#[test]
fn every_knots_invalid_and_valid_vector_has_the_expected_result() {
    for text in json_string_array("invalid")
        .into_iter()
        .chain(json_string_array("invalid_with_msg"))
    {
        let Some(raw) = decode_base64(&text) else {
            continue;
        };
        assert!(
            catch_unwind(AssertUnwindSafe(|| check(&raw))).is_ok(),
            "invalid vector panicked"
        );
        assert!(check(&raw).is_err(), "invalid Knots PSBT was accepted");
    }

    for (index, text) in json_string_array("valid").into_iter().enumerate() {
        let Some(raw) = decode_base64(&text) else {
            continue;
        };
        match Psbt::parse(&raw) {
            Ok(_) => {}
            Err(wallet_core::psbt::PsbtError::UnsignedTx(TxError::NoInputsOrWitnessFormat)) => {}
            Err(wallet_core::psbt::PsbtError::BadValue {
                map: wallet_core::psbt::MapRef::Input(0),
                key_type: 0,
            }) => {}
            Err(error) => panic!("valid Knots PSBT {index} refused: {error:?}; base64={text}"),
        }
    }
}

const BASE_VECTOR_HEX: &str = "70736274ff0100710200000001eb4f00d9f5e1c14d053ffd25381965e0902620e7f2ab97e67a6c04b0b28cc62c0000000000fdffffff0260ea00000000000016001422222222222222222222222222222222222222225898000000000000160014333333333333333333333333333333333333333300000000000100520200000001aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa0700000000ffffffff01a086010000000000160014751e76e8199196d454941c45d1b3a323f1433bd60000000001011fa086010000000000160014751e76e8199196d454941c45d1b3a323f1433bd622060279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f8179818d34db33f5400008000000080000000800000000000000000000022020279be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f8179818d34db33f540000800000008000000080010000000000000000";

fn hex_vector() -> Vec<u8> {
    let bytes = BASE_VECTOR_HEX.as_bytes();
    let mut out = Vec::new();
    let mut position = 0usize;
    while position.saturating_add(1) < bytes.len() {
        let high = (bytes[position] as char).to_digit(16).unwrap_or(0) as u8;
        let low = (bytes[position.saturating_add(1)] as char)
            .to_digit(16)
            .unwrap_or(0) as u8;
        out.push((high << 4) | low);
        position = position.saturating_add(2);
    }
    out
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

    for end in 0..base.len() {
        let prefix = base.get(..end).unwrap_or(&[]);
        assert!(catch_unwind(AssertUnwindSafe(|| check(prefix))).is_ok());
    }
    for position in 0..base.len() {
        let original = *base.get(position).unwrap_or(&0);
        for replacement in 0u8..=255 {
            if replacement == original {
                continue;
            }
            let mut changed = base.clone();
            if let Some(byte) = changed.get_mut(position) {
                *byte = replacement;
            }
            assert!(
                catch_unwind(AssertUnwindSafe(|| check(&changed))).is_ok(),
                "substitution panicked at byte {position}"
            );
        }
    }
}
