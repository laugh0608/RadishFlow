use std::fmt::Write;
use std::io::{self, Read};

use rf_types::{RfError, RfResult};

use crate::{StoredPr76PropertyPackagePayload, StoredPropertyPackagePayload};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPropertyPackagePayloadIntegrity {
    pub hash: String,
    pub size_bytes: u64,
}

impl StoredPropertyPackagePayloadIntegrity {
    /// Check the optional declarations against this canonical payload measurement.
    pub fn validate_expected(&self, expected_hash: &str, expected_size_bytes: u64) -> RfResult<()> {
        if !expected_hash.trim().is_empty() && self.hash != expected_hash {
            return Err(RfError::invalid_input(format!(
                "stored property package payload hash `{}` does not match expected hash `{expected_hash}`",
                self.hash
            )));
        }
        if expected_size_bytes != 0 && self.size_bytes != expected_size_bytes {
            return Err(RfError::invalid_input(format!(
                "stored property package payload size `{}` does not match expected size `{expected_size_bytes}`",
                self.size_bytes
            )));
        }
        Ok(())
    }
}

pub fn property_package_payload_integrity(
    payload: &StoredPropertyPackagePayload,
) -> RfResult<StoredPropertyPackagePayloadIntegrity> {
    payload.validate()?;

    let canonical_json = crate::json::property_package_payload_to_pretty_json(payload)?;
    let bytes = canonical_json.as_bytes();

    Ok(StoredPropertyPackagePayloadIntegrity {
        hash: format!("sha256:{}", sha256_hex(bytes)),
        size_bytes: bytes.len() as u64,
    })
}

pub fn validate_property_package_payload_integrity(
    payload: &StoredPropertyPackagePayload,
    expected_hash: &str,
    expected_size_bytes: u64,
) -> RfResult<()> {
    property_package_payload_integrity(payload)?
        .validate_expected(expected_hash, expected_size_bytes)
}

pub fn pr76_property_package_payload_integrity(
    payload: &StoredPr76PropertyPackagePayload,
) -> RfResult<StoredPropertyPackagePayloadIntegrity> {
    let canonical_json =
        crate::pr76_package::pr76_property_package_payload_to_pretty_json(payload)?;
    let bytes = canonical_json.as_bytes();

    Ok(StoredPropertyPackagePayloadIntegrity {
        hash: format!("sha256:{}", sha256_hex(bytes)),
        size_bytes: bytes.len() as u64,
    })
}

pub fn validate_pr76_property_package_payload_integrity(
    payload: &StoredPr76PropertyPackagePayload,
    expected_hash: &str,
    expected_size_bytes: u64,
) -> RfResult<()> {
    pr76_property_package_payload_integrity(payload)?
        .validate_expected(expected_hash, expected_size_bytes)
}

/// SHA-256 of exactly these bytes, in lowercase hexadecimal. Callers own the
/// content/canonicalization contract; this is not an authenticity check.
pub fn sha256_hex(bytes: &[u8]) -> String {
    finish_sha256(SHA256_INITIAL_STATE, bytes, bytes.len() as u64)
}

/// Computes the lowercase hexadecimal SHA-256 from the current position to EOF
/// using a fixed-size buffer. A read failure returns the underlying I/O error.
pub fn sha256_reader_hex(mut reader: impl Read) -> io::Result<String> {
    let mut state = SHA256_INITIAL_STATE;
    let mut buffer = [[0u8; 64]; 256];
    let mut filled = 0;
    let mut length = 0u64;
    loop {
        let bytes = buffer.as_flattened_mut();
        match reader.read(&mut bytes[filled..]) {
            Ok(0) => return Ok(finish_sha256(state, &bytes[..filled], length)),
            Ok(n) => {
                filled += n;
                length = length.wrapping_add(n as u64);
            }
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        }
        if filled == bytes.len() {
            for block in &buffer {
                compress_sha256_block(&mut state, block);
            }
            filled = 0;
        }
    }
}

const SHA256_INITIAL_STATE: [u32; 8] = [
    0x6a09_e667,
    0xbb67_ae85,
    0x3c6e_f372,
    0xa54f_f53a,
    0x510e_527f,
    0x9b05_688c,
    0x1f83_d9ab,
    0x5be0_cd19,
];

fn finish_sha256(mut state: [u32; 8], bytes: &[u8], total_bytes: u64) -> String {
    let (blocks, remainder) = bytes.as_chunks::<64>();
    for block in blocks {
        compress_sha256_block(&mut state, block);
    }

    let mut tail = [0u8; 64];
    tail[..remainder.len()].copy_from_slice(remainder);
    tail[remainder.len()] = 0x80;
    // The last eight bytes of the final block encode the original length in bits.
    if remainder.len() >= 56 {
        compress_sha256_block(&mut state, &tail);
        tail = [0; 64];
    }
    let bit_length = total_bytes.wrapping_mul(8);
    tail[56..].copy_from_slice(&bit_length.to_be_bytes());
    compress_sha256_block(&mut state, &tail);

    let mut digest = String::with_capacity(64);
    for word in state {
        write!(&mut digest, "{word:08x}").expect("writing to a String cannot fail");
    }

    digest
}

fn compress_sha256_block(state: &mut [u32; 8], chunk: &[u8; 64]) {
    const ROUND_CONSTANTS: [u32; 64] = [
        0x428a_2f98,
        0x7137_4491,
        0xb5c0_fbcf,
        0xe9b5_dba5,
        0x3956_c25b,
        0x59f1_11f1,
        0x923f_82a4,
        0xab1c_5ed5,
        0xd807_aa98,
        0x1283_5b01,
        0x2431_85be,
        0x550c_7dc3,
        0x72be_5d74,
        0x80de_b1fe,
        0x9bdc_06a7,
        0xc19b_f174,
        0xe49b_69c1,
        0xefbe_4786,
        0x0fc1_9dc6,
        0x240c_a1cc,
        0x2de9_2c6f,
        0x4a74_84aa,
        0x5cb0_a9dc,
        0x76f9_88da,
        0x983e_5152,
        0xa831_c66d,
        0xb003_27c8,
        0xbf59_7fc7,
        0xc6e0_0bf3,
        0xd5a7_9147,
        0x06ca_6351,
        0x1429_2967,
        0x27b7_0a85,
        0x2e1b_2138,
        0x4d2c_6dfc,
        0x5338_0d13,
        0x650a_7354,
        0x766a_0abb,
        0x81c2_c92e,
        0x9272_2c85,
        0xa2bf_e8a1,
        0xa81a_664b,
        0xc24b_8b70,
        0xc76c_51a3,
        0xd192_e819,
        0xd699_0624,
        0xf40e_3585,
        0x106a_a070,
        0x19a4_c116,
        0x1e37_6c08,
        0x2748_774c,
        0x34b0_bcb5,
        0x391c_0cb3,
        0x4ed8_aa4a,
        0x5b9c_ca4f,
        0x682e_6ff3,
        0x748f_82ee,
        0x78a5_636f,
        0x84c8_7814,
        0x8cc7_0208,
        0x90be_fffa,
        0xa450_6ceb,
        0xbef9_a3f7,
        0xc671_78f2,
    ];

    let mut message_schedule = [0u32; 64];
    for (index, word) in message_schedule.iter_mut().take(16).enumerate() {
        let offset = index * 4;
        *word = u32::from_be_bytes([
            chunk[offset],
            chunk[offset + 1],
            chunk[offset + 2],
            chunk[offset + 3],
        ]);
    }

    for index in 16..64 {
        let s0 = message_schedule[index - 15].rotate_right(7)
            ^ message_schedule[index - 15].rotate_right(18)
            ^ (message_schedule[index - 15] >> 3);
        let s1 = message_schedule[index - 2].rotate_right(17)
            ^ message_schedule[index - 2].rotate_right(19)
            ^ (message_schedule[index - 2] >> 10);
        message_schedule[index] = message_schedule[index - 16]
            .wrapping_add(s0)
            .wrapping_add(message_schedule[index - 7])
            .wrapping_add(s1);
    }

    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;

    for index in 0..64 {
        let big_sigma1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let choice = (e & f) ^ ((!e) & g);
        let temp1 = h
            .wrapping_add(big_sigma1)
            .wrapping_add(choice)
            .wrapping_add(ROUND_CONSTANTS[index])
            .wrapping_add(message_schedule[index]);
        let big_sigma0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let temp2 = big_sigma0.wrapping_add(majority);

        h = g;
        g = f;
        f = e;
        e = d.wrapping_add(temp1);
        d = c;
        c = b;
        b = a;
        a = temp1.wrapping_add(temp2);
    }

    state[0] = state[0].wrapping_add(a);
    state[1] = state[1].wrapping_add(b);
    state[2] = state[2].wrapping_add(c);
    state[3] = state[3].wrapping_add(d);
    state[4] = state[4].wrapping_add(e);
    state[5] = state[5].wrapping_add(f);
    state[6] = state[6].wrapping_add(g);
    state[7] = state[7].wrapping_add(h);
}

#[cfg(test)]
mod tests {
    use rf_types::ComponentId;
    use std::io::{self, Read};

    use crate::{StoredPropertyPackagePayload, StoredThermoComponent};

    use super::{property_package_payload_integrity, sha256_hex, sha256_reader_hex};

    #[test]
    fn sha256_matches_known_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn sha256_matches_independent_digests_at_padding_boundaries() {
        let bytes: Vec<u8> = (0..128).collect();
        // SHA-256 of the first N successive bytes starting at 0, from Python hashlib.
        for (len, expected) in [
            (
                55,
                "463eb28e72f82e0a96c0a4cc53690c571281131f672aa229e0d45ae59b598b59",
            ),
            (
                56,
                "da2ae4d6b36748f2a318f23e7ab1dfdf45acdc9d049bd80e59de82a60895f562",
            ),
            (
                63,
                "29af2686fd53374a36b0846694cc342177e428d1647515f078784d69cdb9e488",
            ),
            (
                64,
                "fdeab9acf3710362bd2658cdc9a29e8f9c757fcf9811603a8c447cd1d9151108",
            ),
            (
                65,
                "4bfd2c8b6f1eec7a2afeb48b934ee4b2694182027e6d0fc075074f2fabb31781",
            ),
            (
                119,
                "da18797ed7c3a777f0847f429724a2d8cd5138e6ed2895c3fa1a6d39d18f7ec6",
            ),
            (
                120,
                "f52b23db1fbb6ded89ef42a23ce0c8922c45f25c50b568a93bf1c075420bbb7c",
            ),
            (
                128,
                "471fb943aa23c511f6f72f8d1652d9c880cfa392ad80503120547703e56a2be5",
            ),
        ] {
            assert_eq!(sha256_hex(&bytes[..len]), expected, "{len} input bytes");
            assert_eq!(sha256_reader_hex(&bytes[..len]).unwrap(), expected);
        }
    }

    struct ShortReads<'a> {
        bytes: &'a [u8],
        interrupt_next: bool,
        end_error: Option<io::ErrorKind>,
    }

    impl Read for ShortReads<'_> {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if std::mem::take(&mut self.interrupt_next) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            self.interrupt_next = true;
            if self.bytes.is_empty()
                && let Some(kind) = self.end_error
            {
                return Err(kind.into());
            }
            let len = buffer.len().min(37);
            self.bytes.read(&mut buffer[..len])
        }
    }

    #[test]
    fn reader_hashes_short_reads_across_buffers_and_propagates_io_errors() {
        let bytes: Vec<u8> = (0..=255).cycle().take(32 * 1024 + 57).collect();
        // Independent hashlib digest of these 32,825 bytes.
        assert_eq!(
            sha256_reader_hex(&bytes[..]).unwrap(),
            "91cfa5c769c8fbfafae6b1fd9a6a64d8111fd44da4d640d2e0bfcb9c0b157c1b"
        );
        for len in [0, 1, 16383, 16384, 16385, bytes.len()] {
            let reader = ShortReads {
                bytes: &bytes[..len],
                interrupt_next: true,
                end_error: None,
            };
            assert_eq!(
                sha256_reader_hex(reader).unwrap(),
                sha256_hex(&bytes[..len])
            );
        }
        let reader = ShortReads {
            bytes: &bytes,
            interrupt_next: false,
            end_error: Some(io::ErrorKind::PermissionDenied),
        };
        assert_eq!(
            sha256_reader_hex(reader).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[test]
    fn payload_integrity_uses_canonical_pretty_json_bytes() {
        let payload = StoredPropertyPackagePayload::new(
            "pkg-1",
            "2026.03.1",
            vec![StoredThermoComponent::new(
                ComponentId::new("methane"),
                "Methane",
            )],
        );

        let integrity =
            property_package_payload_integrity(&payload).expect("expected payload integrity");

        assert_eq!(
            integrity.hash,
            "sha256:4240b655ba93cd4a9cc8553ab7ae737a27660268e52bc07227eabb2da3639999"
        );
        assert_eq!(integrity.size_bytes, 407);
    }
}
