//! A read-only PSBT v0 parser.
#![allow(missing_docs)]

use crate::tx::{Tx, TxError};
use bitcoin_hashes::{sha256, HashEngine as _};

pub const MAX_PSBT_BYTES: usize = 65_536;
pub const MAX_INPUTS: usize = 16;
pub const MAX_OUTPUTS: usize = 16;

const MAX_SIZE: u64 = 0x0200_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapRef {
    Global,
    Input(usize),
    Output(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PsbtError {
    TooLarge,
    BadMagic,
    Truncated,
    NonCanonicalSize,
    OversizedLength,
    DuplicateKey(MapRef),
    BadKeyData { map: MapRef, key_type: u64 },
    BadValue { map: MapRef, key_type: u64 },
    NoUnsignedTx,
    UnsignedTx(TxError),
    ScriptSigNotEmpty { input: usize },
    NotVersion0,
    TooManyInputs,
    TooManyOutputs,
    MissingMap(MapRef),
    PreviousTxMismatch { input: usize },
    TrailingBytes,
}

impl core::fmt::Display for PsbtError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::TooLarge => f.write_str("PSBT exceeds 65,536 bytes"),
            Self::BadMagic => f.write_str("bad PSBT magic"),
            Self::Truncated => f.write_str("PSBT is truncated"),
            Self::NonCanonicalSize => f.write_str("a PSBT compact size is not canonical"),
            Self::OversizedLength => f.write_str("a PSBT length is too large"),
            Self::DuplicateKey(map) => write!(f, "duplicate key in {map:?}"),
            Self::BadKeyData { map, key_type } => write!(f, "bad key data {key_type} in {map:?}"),
            Self::BadValue { map, key_type } => write!(f, "bad value {key_type} in {map:?}"),
            Self::NoUnsignedTx => f.write_str("missing unsigned transaction"),
            Self::UnsignedTx(error) => write!(f, "invalid unsigned transaction: {error}"),
            Self::ScriptSigNotEmpty { input } => write!(f, "input {input} has scriptSig"),
            Self::NotVersion0 => f.write_str("PSBT is not version 0"),
            Self::TooManyInputs => f.write_str("PSBT has too many inputs"),
            Self::TooManyOutputs => f.write_str("PSBT has too many outputs"),
            Self::MissingMap(map) => write!(f, "missing map {map:?}"),
            Self::PreviousTxMismatch { input } => {
                write!(f, "input {input} has a mismatched spent output")
            }
            Self::TrailingBytes => f.write_str("PSBT has trailing bytes"),
        }
    }
}
impl core::error::Error for PsbtError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair<'a> {
    pub key_type: u64,
    pub key_data: &'a [u8],
    pub value: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
pub struct Map<'a> {
    bytes: &'a [u8],
}

#[derive(Clone)]
pub struct Pairs<'a> {
    rest: &'a [u8],
}

impl<'a> Iterator for Pairs<'a> {
    type Item = Pair<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        let (key_type, key_data, value, rest, _) = read_pair(self.rest).ok()?;
        self.rest = rest;
        Some(Pair {
            key_type,
            key_data,
            value,
        })
    }
}

impl<'a> Map<'a> {
    pub fn pairs(&self) -> impl Iterator<Item = Pair<'a>> {
        Pairs { rest: self.bytes }
    }

    pub fn get(&self, key_type: u64) -> Option<&'a [u8]> {
        self.pairs()
            .find(|pair| pair.key_type == key_type && pair.key_data.is_empty())
            .map(|pair| pair.value)
    }

    pub fn contains(&self, key_type: u64) -> bool {
        self.pairs().any(|pair| pair.key_type == key_type)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Psbt<'a> {
    bytes: &'a [u8],
    tx: Tx<'a>,
    global: Map<'a>,
    inputs: [&'a [u8]; MAX_INPUTS],
    outputs: [&'a [u8]; MAX_OUTPUTS],
}

#[derive(Clone)]
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], PsbtError> {
        let (head, tail) = self.rest.split_at_checked(n).ok_or(PsbtError::Truncated)?;
        self.rest = tail;
        Ok(head)
    }

    fn compact_size(&mut self) -> Result<u64, PsbtError> {
        let first = *self.take(1)?.first().ok_or(PsbtError::Truncated)?;
        let (value, smallest) = match first {
            0xfd => {
                let b = self.take(2)?;
                let b: [u8; 2] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from(u16::from_le_bytes(b)), 0xfd)
            }
            0xfe => {
                let b = self.take(4)?;
                let b: [u8; 4] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from(u32::from_le_bytes(b)), 0x1_0000)
            }
            0xff => {
                let b = self.take(8)?;
                let b: [u8; 8] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from_le_bytes(b), 0x1_0000_0000)
            }
            small => (u64::from(small), 0),
        };
        if value < smallest {
            return Err(PsbtError::NonCanonicalSize);
        }
        if value > MAX_SIZE {
            return Err(PsbtError::OversizedLength);
        }
        Ok(value)
    }

    fn compact_key_type(&mut self) -> Result<u64, PsbtError> {
        let first = *self.take(1)?.first().ok_or(PsbtError::Truncated)?;
        let (value, smallest) = match first {
            0xfd => {
                let b = self.take(2)?;
                let b: [u8; 2] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from(u16::from_le_bytes(b)), 0xfd)
            }
            0xfe => {
                let b = self.take(4)?;
                let b: [u8; 4] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from(u32::from_le_bytes(b)), 0x1_0000)
            }
            0xff => {
                let b = self.take(8)?;
                let b: [u8; 8] = b.try_into().map_err(|_| PsbtError::Truncated)?;
                (u64::from_le_bytes(b), 0x1_0000_0000)
            }
            small => (u64::from(small), 0),
        };
        if value < smallest {
            return Err(PsbtError::NonCanonicalSize);
        }
        Ok(value)
    }
}

type PairParts<'a> = (u64, &'a [u8], &'a [u8], &'a [u8], &'a [u8]);

fn read_pair(bytes: &[u8]) -> Result<PairParts<'_>, PsbtError> {
    let mut reader = Reader { rest: bytes };
    let key_len = reader.compact_size()?;
    if key_len == 0 {
        return Err(PsbtError::Truncated);
    }
    let key_len = usize::try_from(key_len).map_err(|_| PsbtError::OversizedLength)?;
    let key = reader.take(key_len)?;
    let mut key_reader = Reader { rest: key };
    let key_type = key_reader.compact_key_type()?;
    let key_data = key_reader.rest;
    let value_len = reader.compact_size()?;
    let value_len = usize::try_from(value_len).map_err(|_| PsbtError::OversizedLength)?;
    let value = reader.take(value_len)?;
    Ok((key_type, key_data, value, reader.rest, key))
}

fn parse_map<'a>(mut rest: &'a [u8], map: MapRef) -> Result<(Map<'a>, &'a [u8]), PsbtError> {
    let start = rest;
    loop {
        let Some(&first) = rest.first() else {
            return Err(PsbtError::MissingMap(map));
        };
        if first == 0 {
            rest = rest.get(1..).ok_or(PsbtError::Truncated)?;
            break;
        }
        let (key_type, key_data, value, next, key_slice) = read_pair(rest)?;
        let mut previous = start;
        while previous.as_ptr() != rest.as_ptr() {
            let (_, _, _, after_previous, previous_key) = read_pair(previous)?;
            if previous_key == key_slice {
                return Err(PsbtError::DuplicateKey(map));
            }
            previous = after_previous;
        }

        check_shape(map, key_type, key_data, value)?;
        rest = next;
    }
    let consumed = start
        .len()
        .checked_sub(rest.len())
        .ok_or(PsbtError::Truncated)?;
    let map_len = consumed.checked_sub(1).ok_or(PsbtError::Truncated)?;
    let bytes = start.get(..map_len).ok_or(PsbtError::Truncated)?;
    Ok((Map { bytes }, rest))
}

fn valid_taproot_hash_value(value: &[u8]) -> bool {
    let Some((count, count_size)) = compact_size_at(value) else {
        return false;
    };
    let Some(hash_bytes) = count.checked_mul(32) else {
        return false;
    };
    let Some(after_hashes) = count_size
        .checked_add(hash_bytes)
        .and_then(|n| n.checked_add(4))
    else {
        return false;
    };
    let Some(path) = value.get(after_hashes..) else {
        return false;
    };
    path.len() % 4 == 0
}

fn valid_tap_tree(value: &[u8]) -> bool {
    let mut position = 0usize;
    let mut stack = [0u8; 256];
    let mut stack_len = 0usize;
    let mut leaves = 0usize;

    while position < value.len() {
        let Some(&depth) = value.get(position) else {
            return false;
        };
        position = position.saturating_add(1);
        position = position.saturating_add(1);
        let Some(rest) = value.get(position..) else {
            return false;
        };
        let Some((script_len, compact_len)) = compact_size_at(rest) else {
            return false;
        };
        let Some(after_len) = compact_len.checked_add(script_len) else {
            return false;
        };
        let Some(after_leaf) = position.checked_add(after_len) else {
            return false;
        };
        if after_leaf > value.len() {
            return false;
        }

        if stack_len >= stack.len() {
            return false;
        }
        if let Some(slot) = stack.get_mut(stack_len) {
            *slot = depth;
        } else {
            return false;
        }
        stack_len = stack_len.saturating_add(1);
        leaves = leaves.saturating_add(1);

        loop {
            if stack_len < 2 {
                break;
            }
            let Some(&top) = stack.get(stack_len.saturating_sub(1)) else {
                return false;
            };
            let Some(&previous) = stack.get(stack_len.saturating_sub(2)) else {
                return false;
            };
            if top != previous {
                break;
            }
            if top == 0 {
                return false;
            }
            stack_len = stack_len.saturating_sub(2);
            let parent = top.saturating_sub(1);
            if stack_len >= stack.len() {
                return false;
            }
            if let Some(slot) = stack.get_mut(stack_len) {
                *slot = parent;
            } else {
                return false;
            }
            stack_len = stack_len.saturating_add(1);
        }
        position = after_leaf;
    }

    leaves > 0 && stack_len == 1 && stack.first().copied().unwrap_or(u8::MAX) == 0
}

fn check_shape(
    map: MapRef,
    key_type: u64,
    key_data: &[u8],
    value: &[u8],
) -> Result<bool, PsbtError> {
    let bad = |kind: bool, key_ok: bool| {
        if !key_ok {
            Err(PsbtError::BadKeyData { map, key_type })
        } else if !kind {
            Err(PsbtError::BadValue { map, key_type })
        } else {
            Ok(true)
        }
    };
    match map {
        MapRef::Global => match key_type {
            0x00 => bad(true, key_data.is_empty()),
            0x01 => bad(
                value.len() >= 4 && value.len().checked_sub(4).is_some_and(|n| n % 4 == 0),
                key_data.len() == 78,
            ),
            0xfb => bad(value.len() == 4, key_data.is_empty()),
            _ => Ok(true),
        },
        MapRef::Input(_) => match key_type {
            0x00 => bad(true, key_data.is_empty()),
            0x01 => {
                if !key_data.is_empty() {
                    return Err(PsbtError::BadKeyData { map, key_type });
                }
                if value.len() < 8 {
                    return Err(PsbtError::BadValue { map, key_type });
                }
                let script_len = compact_size_at(value.get(8..).ok_or(PsbtError::Truncated)?);
                let Some((len, after_len)) = script_len else {
                    return Err(PsbtError::BadValue { map, key_type });
                };
                let script_end = after_len
                    .checked_add(8)
                    .and_then(|offset| offset.checked_add(len))
                    .ok_or(PsbtError::BadValue { map, key_type })?;
                if script_end != value.len() {
                    return Err(PsbtError::BadValue { map, key_type });
                }
                Ok(true)
            }
            0x02 => bad(true, key_data.len() == 33 || key_data.len() == 65),
            0x03 => bad(value.len() == 4, key_data.is_empty()),
            0x04 | 0x05 | 0x07 | 0x08 => bad(true, key_data.is_empty()),
            0x06 => bad(
                value.len() >= 4 && value.len().checked_sub(4).is_some_and(|n| n % 4 == 0),
                key_data.len() == 33 || key_data.len() == 65,
            ),
            0x0a | 0x0c => bad(true, key_data.len() == 20),
            0x0b | 0x0d => bad(true, key_data.len() == 32),
            0x13 => bad(value.len() == 64 || value.len() == 65, key_data.is_empty()),
            0x14 => bad(value.len() == 64 || value.len() == 65, key_data.len() == 64),
            0x15 => bad(
                !value.is_empty(),
                key_data.len() >= 33
                    && key_data.len() <= 33usize.saturating_add(32usize.saturating_mul(128))
                    && key_data.len().checked_sub(33).is_some_and(|n| n % 32 == 0),
            ),
            0x16 => bad(valid_taproot_hash_value(value), key_data.len() == 32),
            0x17 | 0x18 => bad(value.len() == 32, key_data.is_empty()),
            _ => Ok(true),
        },
        MapRef::Output(_) => match key_type {
            0x00 | 0x01 => bad(true, key_data.is_empty()),
            0x02 => bad(
                value.len() >= 4 && value.len().checked_sub(4).is_some_and(|n| n % 4 == 0),
                key_data.len() == 33 || key_data.len() == 65,
            ),
            0x05 => bad(value.len() == 32, key_data.is_empty()),
            0x06 => bad(valid_tap_tree(value), key_data.is_empty()),
            0x07 => bad(valid_taproot_hash_value(value), key_data.len() == 32),
            _ => Ok(true),
        },
    }
}

fn compact_size_at(bytes: &[u8]) -> Option<(usize, usize)> {
    let first = *bytes.first()?;
    let (value, len, smallest) = match first {
        0xfd => {
            let b = bytes.get(1..3)?;
            let b: [u8; 2] = b.try_into().ok()?;
            (u64::from(u16::from_le_bytes(b)), 3, 0xfd)
        }
        0xfe => {
            let b = bytes.get(1..5)?;
            let b: [u8; 4] = b.try_into().ok()?;
            (u64::from(u32::from_le_bytes(b)), 5, 0x1_0000)
        }
        0xff => {
            let b = bytes.get(1..9)?;
            let b: [u8; 8] = b.try_into().ok()?;
            (u64::from_le_bytes(b), 9, 0x1_0000_0000)
        }
        small => (u64::from(small), 1, 0),
    };
    if value < smallest || value > MAX_SIZE {
        return None;
    }
    let value = usize::try_from(value).ok()?;
    Some((value, len))
}

fn double_sha256(bytes: &[u8]) -> [u8; 32] {
    let first = sha256::Hash::hash(bytes);
    let mut engine = sha256::HashEngine::new();
    engine.input(first.as_ref());
    sha256::Hash::from_engine(engine).to_byte_array()
}

impl<'a> Psbt<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, PsbtError> {
        if bytes.len() > MAX_PSBT_BYTES {
            return Err(PsbtError::TooLarge);
        }
        if !bytes.starts_with(b"psbt\xff") {
            return Err(PsbtError::BadMagic);
        }
        let rest = bytes.get(5..).ok_or(PsbtError::BadMagic)?;
        let (global, rest) = parse_map(rest, MapRef::Global)?;

        let unsigned = global.get(0x00).ok_or(PsbtError::NoUnsignedTx)?;
        let tx = Tx::parse(unsigned).map_err(PsbtError::UnsignedTx)?;
        for (index, input) in tx.inputs().enumerate() {
            if !input.script_sig.is_empty() {
                return Err(PsbtError::ScriptSigNotEmpty { input: index });
            }
        }
        if global.get(0xfb).is_some_and(|v| v != [0, 0, 0, 0]) {
            return Err(PsbtError::NotVersion0);
        }
        if tx.input_count() > MAX_INPUTS {
            return Err(PsbtError::TooManyInputs);
        }
        if tx.output_count() > MAX_OUTPUTS {
            return Err(PsbtError::TooManyOutputs);
        }

        let mut inputs = [&[][..]; MAX_INPUTS];
        let mut rest = rest;
        for index in 0..tx.input_count() {
            let map_ref = MapRef::Input(index);
            let (map, tail) = parse_map(rest, map_ref)?;
            if let Some(slot) = inputs.get_mut(index) {
                *slot = map.bytes;
            }
            rest = tail;
        }
        let mut outputs = [&[][..]; MAX_OUTPUTS];
        for index in 0..tx.output_count() {
            let map_ref = MapRef::Output(index);
            let (map, tail) = parse_map(rest, map_ref)?;
            if let Some(slot) = outputs.get_mut(index) {
                *slot = map.bytes;
            }
            rest = tail;
        }
        if !rest.is_empty() {
            return Err(PsbtError::TrailingBytes);
        }

        for (index, input) in tx.inputs().enumerate() {
            if let Some(previous) = inputs
                .get(index)
                .and_then(|bytes| (Map { bytes }).get(0x00))
            {
                let previous_tx = Tx::parse(previous).map_err(|_| PsbtError::BadValue {
                    map: MapRef::Input(index),
                    key_type: 0x00,
                })?;
                let outpoint = input.outpoint;
                let txid = double_sha256(previous);
                let outpoint_index_bytes: [u8; 4] = outpoint
                    .get(32..36)
                    .ok_or(PsbtError::PreviousTxMismatch { input: index })?
                    .try_into()
                    .map_err(|_| PsbtError::PreviousTxMismatch { input: index })?;
                let index_ok = usize::try_from(u32::from_le_bytes(outpoint_index_bytes))
                    .ok()
                    .and_then(|i| previous_tx.outputs().nth(i))
                    .is_some();
                let hash_ok = txid
                    .get(..32)
                    .ok_or(PsbtError::PreviousTxMismatch { input: index })?
                    == outpoint
                        .get(..32)
                        .ok_or(PsbtError::PreviousTxMismatch { input: index })?;
                if !hash_ok || !index_ok {
                    return Err(PsbtError::PreviousTxMismatch { input: index });
                }
            }
        }

        Ok(Self {
            bytes,
            tx,
            global,
            inputs,
            outputs,
        })
    }

    #[must_use]
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
    #[must_use]
    pub fn tx(&self) -> &Tx<'a> {
        &self.tx
    }
    #[must_use]
    pub fn global(&self) -> Map<'a> {
        self.global
    }
    #[must_use]
    pub fn input(&self, index: usize) -> Option<Map<'a>> {
        if index >= self.tx.input_count() {
            return None;
        }
        Some(Map {
            bytes: self.inputs.get(index)?,
        })
    }
    #[must_use]
    pub fn output(&self, index: usize) -> Option<Map<'a>> {
        if index >= self.tx.output_count() {
            return None;
        }
        Some(Map {
            bytes: self.outputs.get(index)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::check_shape;
    use super::{valid_tap_tree, valid_taproot_hash_value, MapRef, PsbtError};

    #[test]
    fn bip371_hash_value_accepts_zero_and_multiple_hashes() {
        assert!(valid_taproot_hash_value(&[0, 0, 0, 0, 0]));
        let mut with_hashes = [0u8; 37];
        with_hashes[0] = 1;
        assert!(valid_taproot_hash_value(&with_hashes));
        assert!(!valid_taproot_hash_value(&[0, 0, 0]));
        assert!(!valid_taproot_hash_value(&[0xfd, 0x00, 0x00]));
    }

    #[test]
    fn bip371_control_block_and_leaf_hash_shapes() {
        assert_eq!(
            check_shape(MapRef::Input(0), 0x15, &[0u8; 33], &[0xc0],),
            Ok(true),
        );
        assert_eq!(
            check_shape(MapRef::Input(0), 0x15, &[0u8; 32], &[0xc0]),
            Err(PsbtError::BadKeyData {
                map: MapRef::Input(0),
                key_type: 0x15,
            }),
        );
        assert_eq!(
            check_shape(MapRef::Input(0), 0x16, &[0u8; 32], &[0, 0, 0, 0, 0]),
            Ok(true),
        );
    }

    #[test]
    fn bip371_tap_tree_rejects_non_reconstructible_depths() {
        let branching = [2, 0xc0, 1, 0xaa, 2, 0xc0, 1, 0xbb, 1, 0xc0, 1, 0xcc];
        assert!(valid_tap_tree(&branching));
        let right_branching = [1, 0xc0, 1, 0xaa, 2, 0xc0, 1, 0xbb, 2, 0xc0, 1, 0xcc];
        assert!(valid_tap_tree(&right_branching));

        let non_reconstructible = [2, 0xc0, 1, 0xaa, 1, 0xc0, 1, 0xbb, 2, 0xc0, 1, 0xcc];
        assert!(!valid_tap_tree(&non_reconstructible));
        assert!(valid_tap_tree(&[0, 0xc0, 1, 0xaa]));
        assert!(!valid_tap_tree(&[]));
        assert!(!valid_tap_tree(&[0, 0xc0]));
    }
}
