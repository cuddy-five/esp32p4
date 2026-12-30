//! The first-signer acceptance policy.

use crate::psbt::{Psbt, PsbtError};
use crate::script::{classify, OutputKind};

/// Maximum individual or aggregate amount in satoshis.
pub const MAX_MONEY: u64 = 2_100_000_000_000_000;
/// Maximum allowed transaction fee in satoshis.
pub const MAX_FEE: u64 = 10_000_000;
/// The first signer's permitted signature hash type.
pub const UNIFIED_ALL: u32 = 0x21;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Resource bound exceeded by a PSBT.
pub enum Limit {
    /// Encoded length.
    Bytes,
    /// Number of inputs.
    Inputs,
    /// Number of outputs.
    Outputs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// Reason an amount, total or fee is unacceptable.
pub enum MoneyLimit {
    /// An individual input or output exceeds the monetary cap.
    Amount,
    /// A running sum exceeds the monetary cap.
    Total,
    /// Payments exceed the declared spent amounts.
    OutputsExceedInputs,
    /// The implied fee exceeds the permitted maximum.
    Fee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
/// First reason a PSBT cannot proceed under the first-signer rules.
pub enum Refusal {
    /// Structural parsing failed.
    Malformed(PsbtError),
    /// Only PSBT version zero is supported.
    NotVersion0,
    /// The message exceeds a resource bound.
    OverLimit(Limit),
    /// An unsigned input already has a scriptSig.
    ScriptSigNotEmpty {
        /// Zero-based input index.
        input: usize,
    },
    /// The transaction has no outputs.
    NoOutputs,
    /// An input lacks a witness UTXO.
    MissingSpentOutput {
        /// Zero-based input index.
        input: usize,
    },
    /// The referenced script is outside the supported input type.
    SpentOutputNotP2wpkh {
        /// Zero-based input index.
        input: usize,
    },
    /// The previous transaction disagrees with the outpoint or spent output.
    PreviousTxMismatch {
        /// Zero-based input index.
        input: usize,
    },
    /// The requested signature hash type is unsupported.
    HashType {
        /// Zero-based input index.
        input: usize,
    },
    /// The input contains a signature or finalized field.
    AlreadySigned {
        /// Zero-based input index.
        input: usize,
    },
    /// The input includes a field excluded by first-signer policy.
    UnsupportedField {
        /// Zero-based input index.
        input: usize,
        /// Numeric field type.
        key_type: u64,
    },
    /// An output uses an unsupported payment script.
    UnsupportedOutput {
        /// Zero-based output index.
        output: usize,
    },
    /// The transaction failed a monetary check.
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
/// An output summary without an ownership or change determination.
pub struct Payment<'a> {
    /// Zero-based position in the transaction.
    pub index: usize,
    /// Recognized script template.
    pub kind: OutputKind,
    /// Complete scriptPubKey bytes.
    pub script: &'a [u8],
    /// Payment value in satoshis.
    pub amount: u64,
}

#[derive(Debug, Clone, Copy)]
/// A policy-checked message. Ownership and key paths still require validation.
pub struct Checked<'a> {
    psbt: Psbt<'a>,
    spent: u64,
    fee: u64,
}

impl<'a> Checked<'a> {
    #[must_use]
    /// Borrow the parsed message.
    pub fn psbt(&self) -> &Psbt<'a> {
        &self.psbt
    }
    #[must_use]
    /// Total declared input value in satoshis.
    pub fn spent(&self) -> u64 {
        self.spent
    }
    #[must_use]
    /// Declared input total minus payments, in satoshis.
    pub fn fee(&self) -> u64 {
        self.fee
    }
    /// Enumerate all payments in transaction order.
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

/// Apply the structural and key-independent first-signer rules.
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
    for index in 0..psbt.tx().input_count() {
        let map = psbt
            .input(index)
            .ok_or(Refusal::Malformed(PsbtError::MissingMap(
                crate::psbt::MapRef::Input(index),
            )))?;
        let utxo = map
            .get(0x01)
            .and_then(crate::tx::spent_output)
            .ok_or(Refusal::MissingSpentOutput { input: index })?;
        let amount = utxo.amount();
        if classify(utxo.script_pubkey) != Some(OutputKind::P2wpkh) {
            return Err(Refusal::SpentOutputNotP2wpkh { input: index });
        }
        if psbt.spent_mismatch == Some(index) {
            return Err(Refusal::PreviousTxMismatch { input: index });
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
