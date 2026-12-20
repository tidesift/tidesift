<div align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-white-ink.svg">
    <source media="(prefers-color-scheme: light)" srcset="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-dark-ink.svg">
    <img alt="TideSift" src="https://raw.githubusercontent.com/tidesift/tidesift/main/art/logo-slate.png" height="140">
  </picture>
  <h1>TideSift</h1>
</div>
<div align="center">

Market data indexing, archival, and protocol traits for modern electronic markets.

[<img alt="github" src="https://img.shields.io/badge/github-tidesift/tidesift-8da0cb?style=for-the-badge&logo=Github" height="22">][Github-url]
[<img alt="Build" src="https://img.shields.io/github/actions/workflow/status/tidesift/tidesift/ci.yml?logo=Github-Actions&style=for-the-badge" height="22">][CI-url]
[<img alt="codecov" src="https://img.shields.io/codecov/c/gh/tidesift/tidesift?style=for-the-badge&logo=codecov" height="22">][codecov-url]
<img alt="license" src="https://img.shields.io/badge/License-Apache%202.0/MIT-blue.svg?style=for-the-badge&fontColor=white" height="22">

</div>

## Workspace Crates

| Crate | Description |
| --- | --- |
| [`tidesift-proto`](tidesift-proto/README.md) | Core `no_std` protocol traits, durable identifiers, dual-axis event envelopes, market source contracts, and OLTP/OLAP column codec abstractions |

## Architecture

TideSift organizes market data ingestion and indexing around a linear, deterministic pipeline:

```text
source  -->  filter  -->  handler  -->  storage  |  query
```

`tidesift-proto` provides the engine-independent protocol foundation shared across synchronous,
zero-allocation pipelines and asynchronous indexing services without depending on any runtime,
database driver, or storage engine.

#### License

TideSift is dual-licensed under the terms of both the MIT license and the Apache License
(Version 2.0).

See [LICENSE-APACHE](LICENSE-APACHE) and [LICENSE-MIT](LICENSE-MIT) for details.

Copyright (c) 2026 TideSift Authors.

[Github-url]: https://github.com/tidesift/tidesift/
[CI-url]: https://github.com/tidesift/tidesift/actions/workflows/ci.yml
[codecov-url]: https://app.codecov.io/gh/tidesift/tidesift/
