<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-white-ink.svg">
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-dark-ink.svg">
    <img alt="TideSift" src="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-slate.png" height="140">
  </picture>
  <h1><code>tidesift-proto</code></h1>
</div>

Core `#![no_std]` protocol traits and foundation types for TideSift market data pipelines.

## Feature Tiers

| Feature | Default | What it enables |
| --- | --- | --- |
| `std` | yes | Standard library support (`cower/std`, `jiff/std`, and `serde/std` when `serde` is enabled) |
| `alloc` | no | Heap-backed types without `std` (`cower/alloc`, `jiff/alloc`, and `serde/alloc` when `serde` is enabled) |
| `async` | no | Native RPITIT async source traits (`AsyncMarketSource`, `AsyncSourcePoll`) with zero runtime dependency |
| `serde` | no | `serde` serialization and deserialization support (`jiff/serde`; core types compile without `alloc`) |

With `--no-default-features`, `tidesift-proto` compiles in `#![no_std]` mode without an allocator.
`std` and `alloc` are independent tiers: `std` never implies `alloc`, and all combinations are
valid builds.

## Modules

- `name`: Const-validated durable identifiers (`TableName`, `ColumnName`, `FieldName`, `PipelineName`).
- `id`: `Identifiable` backed by `cower`, plus zero-allocation `ClonePolicy` for sized `Clone` IDs.
- `time`: `jiff` re-exports and the dual-axis `EventEnvelope` separating exchange time from local receive time.
- `source`: `Checkpoint`, `GapInfo`, `ContinuityEvent`, `SourceItem`, `MarketSource`, optional `AsyncMarketSource`, the flat zero-allocation `ArraySource`, and the zero-overhead `CompositeSource` (with the balanced `composite_source!` builder).
- `codec`: `ColumnWriter`, `ColumnReader`, `ColumnDef`, `RecordSchema`, `RowCodec`, zero-dependency `dialect` markers, `ColumnAs`, and `NonNullColumnAs`.
- `record`: OLTP `Record: Identifiable + Sized` and optional `Timestamped`.
- `columnar`: OLAP `Columnar: Sized` (without requiring `Identifiable`), `ColumnBatch`, and `ColumnBatchCodec`.

## License

Dual-licensed under MIT or Apache-2.0.
