use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use tidesift_core::{
  FrameFlags, FrameHeader, FrameKind, HEADER_LEN, StreamKind, VenueId, payload_hash64,
};

fn bench_frame_header(c: &mut Criterion) {
  let payload = br#"{"channel":"trades","data":[{"coin":"BTC","px":"100000.5","sz":"0.25"}]}"#;
  let hash = payload_hash64(payload);
  let header = FrameHeader::new(
    payload.len() as u32,
    FrameKind::RawWire,
    FrameFlags::v1().with_raw_bytes(true),
    VenueId::Hyperliquid.as_u16(),
    StreamKind::RawWire.as_u16(),
    1,
    42,
    1_766_200_000_000_000_000,
    1_766_200_000_000_500_000,
    0,
    hash,
    1,
  );

  c.bench_function("frame_header_encode_decode", |b| {
    let mut buf = [0u8; HEADER_LEN];
    b.iter(|| {
      black_box(&header).encode_into(&mut buf);
      black_box(FrameHeader::decode(black_box(&buf)).unwrap())
    });
  });

  c.bench_function("payload_hash64", |b| {
    b.iter(|| black_box(payload_hash64(black_box(payload))));
  });
}

criterion_group!(benches, bench_frame_header);
criterion_main!(benches);
