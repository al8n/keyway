# Changelog

All notable changes to this crate are documented here. The project follows semantic versioning;
before 1.0, a minor bump (0.x to 0.y) signals a breaking change.

New entries go under `## Unreleased`. A release renames that section to `## X.Y.Z (YYYY-MM-DD)` and
opens a new, empty `## Unreleased` above it. `ci/changelog.sh` checks this structure on every pull
request, and `release.yml` publishes the released section as the GitHub Release notes.

## Unreleased

- `Equivalentor`, `Comparator` and `Order`, with `Ascend`, `Descend` and `Natural`, which take every query
  that a key is `Comparable` with.
- `Key`, `Stamp`, `Kind`, `Value` and `Entry`.
- `Stored`, for numbers, strings, bytes and types of one's own, and `with_bytes`.
- `fill`, `Out` and `Invalid`.
- `Cursor`, `Stop` and `Blocking`.
- `Checksum` and `Crc32c`, with the instructions of x86-64 and ARMv8.
- `check`, which holds implementations against the contracts.
- `check` compares decoded views, checks exact sizes, and tightens `seek_lt`, duplicate and round checks.
