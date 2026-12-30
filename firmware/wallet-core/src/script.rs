//! Output script classification for the first signer.

/// The output script kinds accepted by the first signer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputKind {
    /// Witness version zero public key hash.
    P2wpkh,
    /// Witness version zero script hash.
    P2wsh,
    /// Taproot witness version one.
    P2tr,
    /// Legacy public key hash.
    P2pkh,
    /// Legacy script hash.
    P2sh,
}

/// Classify a complete scriptPubKey.
#[must_use]
pub fn classify(script: &[u8]) -> Option<OutputKind> {
    match script {
        [0x00, 0x14, rest @ ..] if rest.len() == 20 => Some(OutputKind::P2wpkh),
        [0x00, 0x20, rest @ ..] if rest.len() == 32 => Some(OutputKind::P2wsh),
        [0x51, 0x20, rest @ ..] if rest.len() == 32 => Some(OutputKind::P2tr),
        [0x76, 0xa9, 0x14, rest @ ..]
            if rest.len() == 22 && rest.get(20) == Some(&0x88) && rest.get(21) == Some(&0xac) =>
        {
            Some(OutputKind::P2pkh)
        }
        [0xa9, 0x14, rest @ ..] if rest.len() == 21 && rest.get(20) == Some(&0x87) => {
            Some(OutputKind::P2sh)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{classify, OutputKind};
    extern crate std;
    use std::vec;

    #[test]
    fn classifies_exact_templates() {
        let p2wpkh = [vec![0x00, 0x14], vec![0x11; 20]].concat();
        assert_eq!(classify(&p2wpkh), Some(OutputKind::P2wpkh));
        let p2wsh = [vec![0x00, 0x20], vec![0x22; 32]].concat();
        assert_eq!(classify(&p2wsh), Some(OutputKind::P2wsh));
        let p2tr = [vec![0x51, 0x20], vec![0x33; 32]].concat();
        assert_eq!(classify(&p2tr), Some(OutputKind::P2tr));
        let mut p2pkh = vec![0x76, 0xa9, 0x14];
        p2pkh.extend([0x44; 20]);
        p2pkh.extend([0x88, 0xac]);
        assert_eq!(classify(&p2pkh), Some(OutputKind::P2pkh));
        let mut p2sh = vec![0xa9, 0x14];
        p2sh.extend([0x55; 20]);
        p2sh.push(0x87);
        assert_eq!(classify(&p2sh), Some(OutputKind::P2sh));
    }
}
