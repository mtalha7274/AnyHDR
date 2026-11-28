# Third-party notices

## Ported or adapted code

**None.** No source code from Gamescope, RenoDX, PumboAutoHDR, Lilium's
shaders, Special K, Magpie, lsfg-vk or Lossless Scaling is included.

## Published formulas and constants implemented from their specifications

| What | Source | Licence / status | Where |
|---|---|---|---|
| sRGB transfer function | IEC 61966-2-1 | standard | `crates/color/src/transfer.rs`, `shaders/common.hlsl` |
| PQ (ST 2084) | SMPTE ST 2084 / ITU-R BT.2100 | standard | `transfer.rs` |
| BT.2446 Method A tone curve (forward equations; inverse derived for AnyHDR) | ITU-R BT.2446-1 | standard | `bt2446a.rs`, `common.hlsl` |
| Display-P3 → Rec.709 and Rec.709 → Rec.2020 matrices | derived from published primaries | standard | `gamut.rs`, `common.hlsl` |
| Oklab matrices | Björn Ottosson, "A perceptual color space for image processing" (2020), https://bottosson.github.io/posts/oklab/ | published formulas (reference code public domain / MIT) | `oklab.rs` (tests only) |
| `lowbias32` integer hash constants (0x7feb352d, 0x846ca68b) | Chris Wellons, https://nullprogram.com/blog/2018/07/31/ | public domain (Unlicense) | `dither.rs`, `common.hlsl` |
| Civil-from-days date algorithm | Howard Hinnant, http://howardhinnant.github.io/date_algorithms.html | public domain | `crates/app/src/timefmt.rs` |

Ideas studied (no code copied): Gamescope's ITM options (BSD-2-Clause), RenoDX
colour helpers (MIT), PumboAutoHDR / Lilium (ideas only), Special K and Magpie
(GPL-3.0, architecture ideas only).

## Rust dependencies (shipped in the binary)

All are permissively licensed; `cargo deny check licenses` enforces this in CI.

| Crate | Licence |
|---|---|
| windows, windows-core and windows-* support crates (Microsoft) | MIT OR Apache-2.0 |
| exr | BSD-3-Clause |
| lebe | BSD-3-Clause |
| png, fdeflate, flate2, miniz_oxide, crc32fast, adler2 | MIT OR Apache-2.0 (miniz_oxide also Zlib) |
| simd-adler32 | MIT |
| half, bit_field, smallvec, bitflags, cfg-if, once_cell, lazy_static | MIT OR Apache-2.0 |
| rayon-core, crossbeam-* | MIT OR Apache-2.0 |
| zune-inflate (via exr, if present) | MIT OR Apache-2.0 OR Zlib |
| serde, serde_json, itoa, memchr | MIT OR Apache-2.0 (memchr: MIT OR Unlicense) |
| tracing, tracing-core, tracing-subscriber, sharded-slab, thread_local, nu-ansi-term, pin-project-lite | MIT (some also Apache-2.0) |
| multiversion, target-features | MIT OR Apache-2.0 |

Run `cargo deny list` for the exact, current list with versions.

MIT licence text: https://opensource.org/licenses/MIT ·
Apache-2.0: https://www.apache.org/licenses/LICENSE-2.0 ·
BSD-3-Clause: https://opensource.org/licenses/BSD-3-Clause
