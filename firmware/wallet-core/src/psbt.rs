//! A read-only PSBT v0 parser.

use crate::tx::{previous_tx, spent_output, valid_witness_stack, Tx, TxError};

/// Maximum size of a complete PSBT in bytes.
pub const MAX_PSBT_BYTES: usize = 65_536;
/// Maximum number of unsigned transaction inputs.
pub const MAX_INPUTS: usize = 16;
/// Maximum number of unsigned transaction outputs.
pub const MAX_OUTPUTS: usize = 16;

const MAX_SIZE: u64 = 0x0200_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Location of a field in a PSBT.
pub enum MapRef {
    /// The global map.
    Global,
    /// Map for the indicated zero-based input.
    Input(usize),
    /// Map for the indicated zero-based output.
    Output(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// First structural or resource error encountered while parsing a PSBT.
pub enum PsbtError {
    /// The message exceeds the byte limit.
    TooLarge,
    /// The PSBT identifier is missing or incorrect.
    BadMagic,
    /// A field ends before its declared length.
    Truncated,
    /// A CompactSize integer uses more bytes than necessary.
    NonCanonicalSize,
    /// A length exceeds the Bitcoin serialization bound.
    OversizedLength,
    /// A map repeats a complete key, including its key data.
    DuplicateKey(MapRef),
    /// The key data has the wrong shape for the field.
    BadKeyData {
        /// Map containing the field.
        map: MapRef,
        /// Numeric field type.
        key_type: u64,
    },
    /// The field value has an invalid encoding.
    BadValue {
        /// Map containing the field.
        map: MapRef,
        /// Numeric field type.
        key_type: u64,
    },
    /// The global unsigned transaction is absent.
    NoUnsignedTx,
    /// The global transaction is invalid or uses witness encoding.
    UnsignedTx(TxError),
    /// An unsigned input already has a scriptSig.
    ScriptSigNotEmpty {
        /// Zero-based input index.
        input: usize,
    },
    /// Only PSBT version zero is supported.
    NotVersion0,
    /// Input count exceeds the first-signer limit.
    TooManyInputs,
    /// Output count exceeds the first-signer limit.
    TooManyOutputs,
    /// An expected map or its terminator is missing.
    MissingMap(MapRef),
    /// The previous transaction disagrees with the outpoint or spent output.
    PreviousTxMismatch {
        /// Zero-based input index.
        input: usize,
    },
    /// Data follows the final expected map.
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
/// One borrowed key-value pair.
pub struct Pair<'a> {
    /// Numeric field type decoded from CompactSize.
    pub key_type: u64,
    /// Remaining bytes of the key after its type.
    pub key_data: &'a [u8],
    /// Unmodified wire value.
    pub value: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
/// One structurally checked PSBT map.
pub struct Map<'a> {
    bytes: &'a [u8],
}

#[derive(Clone)]
/// Iterator in original serialization order.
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
    /// Iterate over all fields, including opaque and proprietary entries.
    pub fn pairs(&self) -> impl Iterator<Item = Pair<'a>> {
        Pairs { rest: self.bytes }
    }

    /// Look up a field with no key data.
    pub fn get(&self, key_type: u64) -> Option<&'a [u8]> {
        self.pairs()
            .find(|pair| pair.key_type == key_type && pair.key_data.is_empty())
            .map(|pair| pair.value)
    }

    /// Check whether the type occurs with any key data.
    pub fn contains(&self, key_type: u64) -> bool {
        self.pairs().any(|pair| pair.key_type == key_type)
    }
}

#[derive(Debug, Clone, Copy)]
/// A structurally checked, borrowed PSBT. Apply signing policy separately.
pub struct Psbt<'a> {
    bytes: &'a [u8],
    tx: Tx<'a>,
    global: Map<'a>,
    inputs: [&'a [u8]; MAX_INPUTS],
    outputs: [&'a [u8]; MAX_OUTPUTS],
    // The structural check validates the outpoint. Policy additionally
    // requires both UTXO records to agree, without reparsing previous txs.
    pub(crate) spent_mismatch: Option<usize>,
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

// A full offset table for every pair can exceed the device's stack budget.
// Index at most 256 keys (1 KiB) at a time. Offsets and lengths fit u16:
// every nonempty key is inside a PSBT of at most 65,536 bytes, after its magic.
const BLOCK: usize = 256;

#[derive(Clone, Copy, Default)]
struct KeySpan {
    offset: u16,
    len: u16,
}

impl KeySpan {
    fn new(bytes: &[u8], key: &[u8]) -> Result<Self, PsbtError> {
        // Both slices come from the same immutable map. Store only a relative
        // byte position. All subsequent reads use bounds-checked slices.
        let offset = key
            .as_ptr()
            .addr()
            .checked_sub(bytes.as_ptr().addr())
            .ok_or(PsbtError::Truncated)?;
        Ok(Self {
            offset: u16::try_from(offset).map_err(|_| PsbtError::TooLarge)?,
            len: u16::try_from(key.len()).map_err(|_| PsbtError::TooLarge)?,
        })
    }

    fn key(self, bytes: &[u8]) -> Result<&[u8], PsbtError> {
        bytes
            .get(usize::from(self.offset)..)
            .and_then(|tail| tail.get(..usize::from(self.len)))
            .ok_or(PsbtError::Truncated)
    }
}

// Order by length first. A long key can only force a long comparison against
// another equally long key. The original map and iterator never change order.
fn compare_keys(left: &[u8], right: &[u8]) -> core::cmp::Ordering {
    #[cfg(test)]
    work::comparison();
    let lengths = left.len().cmp(&right.len());
    if !lengths.is_eq() {
        return lengths;
    }
    for (a, b) in left.iter().zip(right) {
        #[cfg(test)]
        work::position();
        if a != b {
            return a.cmp(b);
        }
    }
    core::cmp::Ordering::Equal
}

// Return the insertion position or fail on an exact full-key match.
fn locate(bytes: &[u8], spans: &[KeySpan], query: &[u8], map: MapRef) -> Result<usize, PsbtError> {
    let mut lo = 0;
    let mut hi = spans.len();
    while lo < hi {
        let mid = usize::midpoint(lo, hi);
        let span = spans.get(mid).ok_or(PsbtError::Truncated)?;
        match compare_keys(span.key(bytes)?, query) {
            core::cmp::Ordering::Equal => return Err(PsbtError::DuplicateKey(map)),
            core::cmp::Ordering::Less => lo = mid.saturating_add(1),
            core::cmp::Ordering::Greater => hi = mid,
        }
    }
    Ok(lo)
}

fn next_key<'a>(rest: &mut &'a [u8]) -> Result<&'a [u8], PsbtError> {
    let (_, _, _, next, key) = read_pair(rest)?;
    #[cfg(test)]
    work::reparse(rest.len().abs_diff(next.len()));
    *rest = next;
    Ok(key)
}

fn check_unique(bytes: &[u8], map: MapRef) -> Result<(), PsbtError> {
    let mut rest = bytes;
    let mut index = [KeySpan::default(); BLOCK];
    while !rest.is_empty() {
        // Detect duplicates within the block during ordered insertion.
        let mut used = 0;
        while used < BLOCK && !rest.is_empty() {
            let key = next_key(&mut rest)?;
            let pos = locate(
                bytes,
                index.get(..used).ok_or(PsbtError::Truncated)?,
                key,
                map,
            )?;
            let shifted = index.get_mut(pos..=used).ok_or(PsbtError::Truncated)?;
            shifted.rotate_right(1);
            *shifted.first_mut().ok_or(PsbtError::Truncated)? = KeySpan::new(bytes, key)?;
            used = used.saturating_add(1);
        }
        // Check every later key against this block in at most nine probes.
        // The suffix is nonempty only when all BLOCK slots are initialized.
        let mut suffix = rest;
        while !suffix.is_empty() {
            locate(bytes, &index, next_key(&mut suffix)?, map)?;
        }
    }
    Ok(())
}

fn parse_map<'a>(mut rest: &'a [u8], map: MapRef) -> Result<(Map<'a>, &'a [u8]), PsbtError> {
    let start = rest;
    // Keep the original first-error rule. A complete pair's duplicate key
    // takes precedence over its shape error. Never scan beyond that error.
    let end = loop {
        match rest.first() {
            None => break Err(PsbtError::MissingMap(map)),
            Some(0) => break rest.get(1..).ok_or(PsbtError::Truncated),
            _ => {}
        }
        let (kind, data, value, next, _) = match read_pair(rest) {
            Ok(pair) => pair,
            Err(error) => break Err(error),
        };
        rest = next;
        if let Err(error) = check_shape(map, kind, data, value) {
            break Err(error);
        }
    };
    let len = start
        .len()
        .checked_sub(rest.len())
        .ok_or(PsbtError::Truncated)?;
    let bytes = start.get(..len).ok_or(PsbtError::Truncated)?;
    check_unique(bytes, map)?;
    Ok((Map { bytes }, end?))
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
            // BIP174 requires one path element per level of the xpub.
            0x01 => bad(
                key_data.get(4).is_some_and(|depth| {
                    usize::from(*depth)
                        .checked_add(1)
                        .and_then(|n| n.checked_mul(4))
                        == Some(value.len())
                }),
                key_data.len() == 78,
            ),
            0xfb => bad(value.len() == 4, key_data.is_empty()),
            _ => Ok(true),
        },
        MapRef::Input(_) => match key_type {
            0x00 => bad(true, key_data.is_empty()),
            0x01 => bad(spent_output(value).is_some(), key_data.is_empty()),
            0x02 => bad(true, key_data.len() == 33 || key_data.len() == 65),
            0x03 => bad(value.len() == 4, key_data.is_empty()),
            0x04 | 0x05 | 0x07 => bad(true, key_data.is_empty()),
            0x08 => bad(valid_witness_stack(value), key_data.is_empty()),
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

impl<'a> Psbt<'a> {
    /// Validate PSBT v0 structure and previous outpoints without copying transactions.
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

        let mut spent_mismatch = None;
        for (index, input) in tx.inputs().enumerate() {
            let map = Map {
                bytes: inputs
                    .get(index)
                    .ok_or(PsbtError::MissingMap(MapRef::Input(index)))?,
            };
            let Some(previous) = map.get(0x00) else {
                continue;
            };
            let (hash, vout) = input.outpoint.split_at(32);
            let mismatch = PsbtError::PreviousTxMismatch { input: index };
            let output_index = u32::from_le_bytes(vout.try_into().map_err(|_| mismatch)?);
            let prev = previous_tx(previous, output_index).ok_or(PsbtError::BadValue {
                map: MapRef::Input(index),
                key_type: 0x00,
            })?;
            let output = prev.selected.ok_or(mismatch)?;
            if prev.txid != hash {
                return Err(mismatch);
            }
            // Both outputs are canonical, so comparing the wire bytes checks
            // the amount, script length and every byte of the script.
            if map
                .get(0x01)
                .is_some_and(|utxo| utxo != output.serialized())
            {
                spent_mismatch.get_or_insert(index);
            }
        }
        Ok(Self {
            spent_mismatch,
            bytes,
            tx,
            global,
            inputs,
            outputs,
        })
    }

    #[must_use]
    /// The exact original serialization.
    pub fn bytes(&self) -> &'a [u8] {
        self.bytes
    }
    #[must_use]
    /// The unsigned transaction.
    pub fn tx(&self) -> &Tx<'a> {
        &self.tx
    }
    #[must_use]
    /// The global map, including the unsigned transaction.
    pub fn global(&self) -> Map<'a> {
        self.global
    }
    #[must_use]
    /// Input map at a zero-based index, if present.
    pub fn input(&self, index: usize) -> Option<Map<'a>> {
        if index >= self.tx.input_count() {
            return None;
        }
        Some(Map {
            bytes: self.inputs.get(index)?,
        })
    }
    #[must_use]
    /// Output map at a zero-based index, if present.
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

// Test-only instrumentation for revision 7. Per-thread counters aggregate all
// maps in one parse. No counters or benchmark fixtures enter the firmware.
#[cfg(test)]
mod work {
    extern crate std;
    use super::{MapRef, Psbt, PsbtError, MAX_PSBT_BYTES};
    use core::cell::Cell;
    use std::vec;

    #[derive(Default, Clone, Copy, Debug)]
    struct Counts {
        comparisons: u64,
        positions: u64,
        pairs: u64,
        wire: u64,
    }

    std::thread_local! {
        static TOTAL: Cell<Counts> = Cell::new(Counts::default());
    }

    pub(super) fn comparison() {
        TOTAL.with(|c| {
            let mut n = c.get();
            n.comparisons = n.comparisons.checked_add(1).unwrap();
            c.set(n);
        });
    }

    pub(super) fn position() {
        TOTAL.with(|c| {
            let mut n = c.get();
            n.positions = n.positions.checked_add(1).unwrap();
            c.set(n);
        });
    }

    pub(super) fn reparse(bytes: usize) {
        TOTAL.with(|c| {
            let mut n = c.get();
            n.pairs = n.pairs.checked_add(1).unwrap();
            n.wire = n.wire.checked_add(bytes as u64).unwrap();
            c.set(n);
        });
    }

    fn measure(bytes: &[u8], expected: PsbtError) -> Counts {
        TOTAL.with(|c| c.set(Counts::default()));
        assert_eq!(Psbt::parse(bytes).unwrap_err(), expected);
        let counts = TOTAL.with(Cell::get);
        std::println!("{counts:?}");
        assert!((1..=16_906_482).contains(&counts.comparisons));
        assert!((1..=50_724_864).contains(&counts.positions));
        assert!((1..=1_878_498).contains(&counts.pairs));
        // Spans store both offset and length, so no extra framing probes.
        assert!((1..=5_636_096).contains(&counts.wire));
        counts
    }

    #[test]
    fn maximum_density_unique_global_map() {
        let mut raw = b"psbt\xff".to_vec();
        // 250 single-byte opaque types (2..=252 except version). Adding
        // unsigned tx, xpub or version would cost more than a two-byte key.
        // This full map must reach NoUnsignedTx after duplicate detection.
        for kind in (2..=252).filter(|&k| k != 0xfb) {
            raw.extend([1, kind, 0]);
        }
        // 64,780 bytes left before the separator, exactly 16,195 more pairs.
        for i in 0..16_195u16 {
            let [hi, lo] = i.to_be_bytes();
            raw.extend([2, hi.checked_add(2).unwrap(), lo, 0]);
        }
        raw.push(0);
        assert_eq!(raw.len(), MAX_PSBT_BYTES);
        let counts = measure(&raw, PsbtError::NoUnsignedTx);
        assert!(counts.pairs >= 16_445);
        // The last pair now repeats the first two-byte key, across 64 blocks.
        raw[65_532..65_534].copy_from_slice(&[2, 0]);
        measure(&raw, PsbtError::DuplicateKey(MapRef::Global));
    }

    #[test]
    fn long_common_prefixes_and_duplicate_precedence() {
        let mut raw = b"psbt\xff".to_vec();
        for i in (0..1927u16).rev() {
            raw.push(32);
            raw.extend([0x77; 30]);
            raw.extend(i.to_be_bytes());
            raw.push(0);
        }
        // A last distinct, shorter field exactly fills the 65,536-byte PSBT.
        raw.extend([1, 0x78, 9]);
        raw.extend([0; 9]);
        raw.push(0);
        assert_eq!(raw.len(), MAX_PSBT_BYTES);
        let counts = measure(&raw, PsbtError::NoUnsignedTx);
        assert!(counts.positions > counts.comparisons.checked_mul(25).unwrap());
        // A duplicate before truncated framing must still take precedence.
        let mut duplicate = vec![1, 0x77, 0];
        duplicate.extend([1, 0x77, 0, 253]);
        assert_eq!(
            super::parse_map(&duplicate, MapRef::Global).unwrap_err(),
            PsbtError::DuplicateKey(MapRef::Global)
        );
    }
}
