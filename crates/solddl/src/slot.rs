use sha3::{Digest, Keccak256};

pub fn erc7201_slot(namespace: &str) -> String {
    let inner = Keccak256::digest(namespace.as_bytes());
    let mut encoded = [0_u8; 32];
    encoded.copy_from_slice(&inner);
    subtract_one_be(&mut encoded);

    let mut outer = Keccak256::digest(encoded);
    outer[31] = 0;
    format!("0x{}", hex::encode(outer))
}

fn subtract_one_be(bytes: &mut [u8; 32]) {
    for byte in bytes.iter_mut().rev() {
        if *byte > 0 {
            *byte -= 1;
            return;
        }
        *byte = 0xff;
    }
}

#[cfg(test)]
mod tests {
    use super::erc7201_slot;

    #[test]
    fn erc7201_slot_masks_low_byte() {
        let slot = erc7201_slot("swig.wallet.v1");
        assert_eq!(slot.len(), 66);
        assert!(slot.ends_with("00"));
    }
}
