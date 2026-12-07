# Eagle PDFium 7543

This directory contains the reproducible patch and build entrypoint for the
custom PDFium dynamic libraries consumed by `scanlib-rs`.

The build is pinned to:

- `bblanchon/pdfium-binaries@a96196ffc32978819193fb82873bfb3afc089ef9`
- `pdfium@99c42f5a6508f738383b5f3ab641959231360353` (`chromium/7543`)
- `depot_tools@3d401c263f5b4ee534eacf967ac7234f7c4ee029`

`eagle_catalog_custom_stream.patch` adds a bounded
`FPDFCatalog_GetCustomStream()` API. It accepts unfiltered data or a single
`FlateDecode` filter without `DecodeParms`; other filter chains are rejected.
Both compressed input and decoded output are bounded by the caller's
`max_size`, with a hard upper limit of 1 MiB.

`eagle_bounded_soft_mask.patch` adds `FPDFImageObj_GetBoundedSoftMaskBitmap()`.
The Rust feature `pdfium_eagle_mask` exposes
`PdfPageImageObject::get_bounded_soft_mask_bitmap()` on native targets.
It renders an image with an explicit grayscale soft mask once, at its displayed
size. Each edge of the source image, mask and output must fit `max_side`
(PDFium supports up to 131071). Before decoding, the estimate reserves 64 KiB
for fixed renderer workspace, including color palettes, and charges both
encoded streams plus 16 bytes per pixel for the output and two resampling
rectangles. Each input also charges 32 bytes per source and stretch edge pixel
for scanlines and resampling weight tables. For each input, the rectangle uses the larger of its own and the
stretch dimensions on each axis. This covers the intermediate buffer that
combines the destination width with the source height. A quarter turn swaps
the stretch axes. For other rotations and shears, each stretch edge is
bounded by the output diagonal.

For an uncached indirect mask, the bytes from its file offset to the end of
the PDF must fit the remaining budget. A bounded read checks the direct
stream length before loading and charges the encoded copy retained in the
document cache. This can skip small masks near the start of large PDFs.
Uncached masks requiring decryption, an indirect length or a compressed
object lookup are skipped.

The extension accepts device-color raw and single Flate streams. Each Flate
stream reserves 64 KiB for the inflate state and sliding window. Filters and
decode parameters must be direct objects, including any entries
in their arrays. Predictors must describe the image's own scanlines and
charge four scanlines plus one filter byte. Other encodings, clip paths
and transfer functions are skipped. Unsupported images, exceeded limits and
missing exports in older dynamic libraries yield `None`.

`eagle_bounded_original_jpeg.patch` adds
`FPDFImageObj_GetBoundedOriginalJpeg()`. The optional Rust feature
`pdfium_eagle_jpeg` exposes `get_bounded_original_jpeg(max_bytes, max_side,
max_pixels)`. It accepts direct 8-bit DeviceRGB/DeviceGray images with a single
DCTDecode filter and no Decode, DecodeParms, image masks or soft masks.
Unsupported images, exceeded limits, allocation/read failures and missing
exports in older dynamic libraries return `None`.

The size query never loads the stream. The wrapper checks dimensions before
allocating, then reads directly into the caller-owned encoded buffer of at most
`max_bytes`. A read failure discards the buffer. No bitmap or decoded pixels are allocated. Returned dimensions
and component count describe the PDF dictionary; callers must check JPEG
headers and color/orientation metadata before forwarding the bytes to another
decoder. The native build tests cover the copy contract, lower byte limits,
unsupported metadata and filter chains.

## Build and release

Native artifacts are built from the private `scanlib-client` repository so
untrusted code from this public repository never executes on shared
self-hosted runners. Its `Build Eagle PDFium` workflow uses these runner
classes:

- Linux: `self-hosted`, `Linux`, `ubuntu22.04`
- macOS: `self-hosted`, `macOS`, `ARM64`
- Windows: `self-hosted`, `Windows`, `X64`

The private workflow checks out an explicitly pinned `pdfium-render` commit,
builds and tests all configured targets, then creates a `pdfium-eagle-*` tag
and publishes the generated `.tgz` archives and SHA-256 files to this
repository's GitHub Release.

The Linux x64 runner also cross-compiles the Linux arm64 artifact, matching the
server release matrix without introducing a second Linux runner class.
