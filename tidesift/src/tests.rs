#[test]
fn facade_reexports_core() {
  let header = crate::FrameHeader::new(
    16,
    crate::FrameKind::Heartbeat,
    crate::FrameFlags::v1(),
    crate::VenueId::Hyperliquid.as_u16(),
    crate::StreamKind::RawWire.as_u16(),
    0,
    1,
    0,
    1_000,
    0,
    crate::payload_hash64(b"ping"),
    1,
  );
  let bytes = header.to_bytes();
  assert_eq!(crate::FrameHeader::decode(&bytes), Ok(header));
}
