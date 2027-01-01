//! Fixture integrity check for the pinned Bitcoin Knots PSBT vectors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects
)]

use bitcoin_hashes::sha256;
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
    if !text.len().is_multiple_of(4) {
        return None;
    }
    for (i, group) in text.as_bytes().as_chunks::<4>().0.iter().enumerate() {
        let last = i + 1 == text.len() / 4;
        let a = value(group[0])?;
        let b = value(group[1])?;
        out.push(a << 2 | b >> 4);
        if last && group[2..] == *b"==" && b & 15 == 0 {
            break;
        }
        let c = value(group[2])?;
        out.push(b << 4 | c >> 2);
        if last && group[3] == b'=' && c & 3 == 0 {
            break;
        }
        out.push(c << 6 | value(group[3])?);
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

fn check_prefixes(raw: &[u8]) {
    for end in 0..=raw.len() {
        let _ = check(&raw[..end]);
    }
}

#[test]
fn invalid_knots_vectors_are_refused() {
    let invalid = json_string_array("invalid");
    assert_eq!(invalid.len(), 41);
    for (index, text) in invalid.iter().enumerate() {
        if index == 18 {
            assert!(decode_base64(text).is_none());
            continue;
        }
        let raw = decode_base64(text).expect("invalid PSBT, valid base64");
        assert!(check(&raw).is_err(), "accepted invalid[{index}]");
        check_prefixes(&raw);
    }
    // Each nested array is [payload, diagnostic]. Only the first element is data.
    let with_msg = json_string_array("invalid_with_msg");
    assert_eq!(with_msg.len(), 4);
    for pair in with_msg.as_chunks::<2>().0 {
        let raw = decode_base64(&pair[0]).expect("invalid_with_msg payload");
        assert!(check(&raw).is_err(), "accepted invalid vector: {}", pair[1]);
        check_prefixes(&raw);
    }
}

#[test]
fn valid_knots_vectors_parse_except_the_zero_input_case() {
    let valid = json_string_array("valid");
    assert_eq!(valid.len(), 20);
    let mut failures = Vec::new();
    for (index, text) in valid.iter().enumerate() {
        let raw = decode_base64(text).expect("valid vector must decode");
        check_prefixes(&raw);
        let parsed = Psbt::parse(&raw);
        if index == 5 {
            assert_eq!(
                parsed.unwrap_err(),
                wallet_core::psbt::PsbtError::UnsignedTx(TxError::NoInputsOrWitnessFormat)
            );
        } else if let Err(error) = parsed {
            failures.push((index, error));
        }
    }
    assert!(failures.is_empty(), "unexpected refusals: {failures:?}");
}

#[test]
fn workflow_vector_psbts_also_survive_every_prefix() {
    // The pinned workflow examples mix PSBTs with other strings. Only
    // decode PSBT payloads and fail if any expected occurrence disappears.
    for (section, expected) in [
        ("creator", 1),
        ("signer", 12),
        ("combiner", 6),
        ("finalizer", 2),
        ("extractor", 1),
    ] {
        let entries = json_string_array(section);
        let payloads: Vec<_> = entries.iter().filter(|s| s.starts_with("cHNidP")).collect();
        assert_eq!(payloads.len(), expected, "{section}");
        for text in payloads {
            let bytes = decode_base64(text).expect("workflow PSBT");
            assert!(bytes.starts_with(b"psbt\xff"));
            check_prefixes(&bytes);
        }
    }
}
