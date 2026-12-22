#![doc = include_str!("../README.md")]
use bytes::BytesMut;
use quinn_proto::crypto::{CryptoError, PacketKey};

pub fn open(
    key: &dyn PacketKey,
    packet: u64,
    header: &[u8],
    payload: &mut BytesMut,
) -> Result<(), CryptoError> {
    key.decrypt(packet, header, payload)
}
