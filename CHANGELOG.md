# Changelog

All notable changes to this workspace are documented here. The project follows semantic versioning;
before 1.0, a minor bump (0.x to 0.y) signals a breaking change.

New entries go under `## Unreleased`. A release renames that section to `## X.Y.Z (YYYY-MM-DD)` and
opens a new, empty `## Unreleased` above it. `ci/changelog.sh` checks this structure on every pull
request, and `release.yml` publishes the released section as the GitHub Release notes.

## Unreleased

- Restructure repository into the multi-crate `tidesift` workspace (`tidesift-core` and `tidesift`).
- Add `tidesift-core` with the 64-byte `FrameHeader` wire codec, `VenueId` and `StreamKind` registries, exchange lifecycle markers (`EpochBoundary`, `GapMarker`, `BookResync`), 3-class `DedupKey`, canonical market records, and deterministic R2/S3 partition path & manifest models.
