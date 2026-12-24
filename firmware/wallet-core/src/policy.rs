//! The first-signer acceptance policy.
#![allow(missing_docs)]

use crate::psbt::{Psbt, PsbtError};
use crate::script::{classify, OutputKind};

pub const MAX_MONEY: u64 = 2_100_000_000_000_000;
pub const MAX_FEE: u64 = 10_000_000;
pub const UNIFIED_ALL: u32 = 0x21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Bytes,
    Inputs,
    Outputs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoneyLimit {
    Amount,
    Total,
    OutputsExceedInputs,
    Fee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Malformed(PsbtError),
    NotVersion0,
    OverLimit(Limit),
    ScriptSigNotEmpty { input: usize },
    NoOutputs,
    MissingSpentOutput { input: usize },
    SpentOutputNotP2wpkh { input: usize },
    PreviousTxMismatch { input: usize },
    HashType { input: usize },
    AlreadySigned { input: usize },
    UnsupportedField { input: usize, key_type: u64 },
    UnsupportedOutput { output: usize },
    Money(MoneyLimit),
}

impl core::fmt::Display for Refusal {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Malformed(error) => write!(f, "malformed PSBT: {error}"),
            Self::NotVersion0 => f.write_str("PSBT is not version 0"),
            Self::OverLimit(limit) => write!(f, "PSBT exceeds {limit:?} limit"),
            Self::ScriptSigNotEmpty { input } => write!(f, "input {input} has scriptSig"),
            Self::NoOutputs => f.write_str("transaction has no outputs"),
            Self::MissingSpentOutput { input } => write!(f, "input {input} has no witness UTXO"),
            Self::SpentOutputNotP2wpkh { input } => {
                write!(f, "input {input} spends a non-P2WPKH output")
            }
            Self::PreviousTxMismatch { input } => {
                write!(f, "input {input} has mismatched spent output")
            }
            Self::HashType { input } => write!(f, "input {input} has an unsupported hash type"),
            Self::AlreadySigned { input } => write!(f, "input {input} is already signed"),
            Self::UnsupportedField { input, key_type } => {
                write!(f, "input {input} carries unsupported field {key_type}")
            }
            Self::UnsupportedOutput { output } => {
                write!(f, "output {output} has an unsupported script")
            }
            Self::Money(limit) => write!(f, "money limit: {limit:?}"),
        }
    }
}
impl core::error::Error for Refusal {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Payment<'a> {
    pub index: usize,
    pub kind: OutputKind,
    pub script: &'a [u8],
    pub amount: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct Checked<'a> {
    psbt: Psbt<'a>,
    spent: u64,
    fee: u64,
}

impl<'a> Checked<'a> {
    #[must_use]
    pub fn psbt(&self) -> &Psbt<'a> {
        &self.psbt
    }
    #[must_use]
    pub fn spent(&self) -> u64 {
        self.spent
    }
    #[must_use]
    pub fn fee(&self) -> u64 {
        self.fee
    }
    pub fn payments(&self) -> impl Iterator<Item = Payment<'a>> + '_ {
        self.psbt
            .tx()
            .outputs()
            .enumerate()
            .filter_map(|(index, output)| {
                let kind = classify(output.script_pubkey)?;
                Some(Payment {
                    index,
                    kind,
                    script: output.script_pubkey,
                    amount: output.amount(),
                })
            })
    }
}

fn witness_utxo(map: crate::psbt::Map<'_>) -> Option<(u64, &[u8])> {
    let value = map.get(0x01)?;
    let amount = u64::from_le_bytes(value.get(..8)?.try_into().ok()?);
    let script_len_and_pos = match *value.get(8)? {
        0xfd => {
            let b = value.get(9..11)?;
            let b: [u8; 2] = b.try_into().ok()?;
            (usize::from(u16::from_le_bytes(b)), 11)
        }
        0xfe => {
            let b = value.get(9..13)?;
            let b: [u8; 4] = b.try_into().ok()?;
            (usize::try_from(u32::from_le_bytes(b)).ok()?, 13)
        }
        0xff => {
            let b = value.get(9..17)?;
            let b: [u8; 8] = b.try_into().ok()?;
            (usize::try_from(u64::from_le_bytes(b)).ok()?, 17)
        }
        small => (usize::from(small), 9),
    };
    let script = value
        .get(script_len_and_pos.1..)?
        .get(..script_len_and_pos.0)?;
    if value.len() != script_len_and_pos.1.checked_add(script_len_and_pos.0)? {
        return None;
    }
    Some((amount, script))
}

pub fn check(bytes: &[u8]) -> Result<Checked<'_>, Refusal> {
    let psbt = Psbt::parse(bytes).map_err(|error| match error {
        PsbtError::TooLarge => Refusal::OverLimit(Limit::Bytes),
        PsbtError::TooManyInputs => Refusal::OverLimit(Limit::Inputs),
        PsbtError::TooManyOutputs => Refusal::OverLimit(Limit::Outputs),
        PsbtError::NotVersion0 => Refusal::NotVersion0,
        PsbtError::ScriptSigNotEmpty { input } => Refusal::ScriptSigNotEmpty { input },
        PsbtError::PreviousTxMismatch { input } => Refusal::PreviousTxMismatch { input },
        other => Refusal::Malformed(other),
    })?;

    if psbt.tx().output_count() == 0 {
        return Err(Refusal::NoOutputs);
    }

    let mut spent = 0u64;
    for (index, input) in psbt.tx().inputs().enumerate() {
        let map = psbt
            .input(index)
            .ok_or(Refusal::Malformed(PsbtError::MissingMap(
                crate::psbt::MapRef::Input(index),
            )))?;
        let (amount, script) =
            witness_utxo(map).ok_or(Refusal::MissingSpentOutput { input: index })?;
        if classify(script) != Some(OutputKind::P2wpkh) {
            return Err(Refusal::SpentOutputNotP2wpkh { input: index });
        }

        if let Some(previous) = map.get(0x00) {
            let previous_tx = crate::tx::Tx::parse(previous).map_err(|_| {
                Refusal::Malformed(PsbtError::BadValue {
                    map: crate::psbt::MapRef::Input(index),
                    key_type: 0x00,
                })
            })?;
            let outpoint_index_bytes: [u8; 4] = input
                .outpoint
                .get(32..36)
                .ok_or(Refusal::PreviousTxMismatch { input: index })?
                .try_into()
                .map_err(|_| Refusal::PreviousTxMismatch { input: index })?;
            let outpoint_index = u32::from_le_bytes(outpoint_index_bytes)
                .try_into()
                .map_err(|_| Refusal::PreviousTxMismatch { input: index })?;
            if let Some(output) = previous_tx.outputs().nth(outpoint_index) {
                if output.amount() != amount || output.script_pubkey != script {
                    return Err(Refusal::PreviousTxMismatch { input: index });
                }
            } else {
                return Err(Refusal::PreviousTxMismatch { input: index });
            }
        }

        if let Some(hash_type) = map.get(0x03) {
            let hash_type = u32::from_le_bytes(hash_type.try_into().map_err(|_| {
                Refusal::Malformed(PsbtError::BadValue {
                    map: crate::psbt::MapRef::Input(index),
                    key_type: 0x03,
                })
            })?);
            if hash_type != UNIFIED_ALL {
                return Err(Refusal::HashType { input: index });
            }
        }
        if [0x02, 0x07, 0x08, 0x13, 0x14]
            .iter()
            .any(|kind| map.contains(*kind))
        {
            return Err(Refusal::AlreadySigned { input: index });
        }
        for key_type in [0x04, 0x05, 0x0a, 0x0b, 0x0c, 0x0d, 0x15, 0x16, 0x17, 0x18] {
            if map.contains(key_type) {
                return Err(Refusal::UnsupportedField {
                    input: index,
                    key_type,
                });
            }
        }
        if amount > MAX_MONEY {
            return Err(Refusal::Money(MoneyLimit::Amount));
        }
        spent = spent
            .checked_add(amount)
            .ok_or(Refusal::Money(MoneyLimit::Total))?;
        if spent > MAX_MONEY {
            return Err(Refusal::Money(MoneyLimit::Total));
        }
    }

    let mut paid = 0u64;
    for (index, output) in psbt.tx().outputs().enumerate() {
        if classify(output.script_pubkey).is_none() {
            return Err(Refusal::UnsupportedOutput { output: index });
        }
        let amount = output.amount();
        if amount > MAX_MONEY {
            return Err(Refusal::Money(MoneyLimit::Amount));
        }
        paid = paid
            .checked_add(amount)
            .ok_or(Refusal::Money(MoneyLimit::Total))?;
        if paid > MAX_MONEY {
            return Err(Refusal::Money(MoneyLimit::Total));
        }
    }
    if paid > spent {
        return Err(Refusal::Money(MoneyLimit::OutputsExceedInputs));
    }
    let fee = spent
        .checked_sub(paid)
        .ok_or(Refusal::Money(MoneyLimit::OutputsExceedInputs))?;
    if fee > MAX_FEE {
        return Err(Refusal::Money(MoneyLimit::Fee));
    }
    Ok(Checked { psbt, fee, spent })
}
