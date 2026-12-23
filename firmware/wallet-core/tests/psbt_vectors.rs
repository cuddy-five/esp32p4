//! Fixture integrity check for the pinned Bitcoin Knots PSBT vectors.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use bitcoin_hashes::sha256;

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
