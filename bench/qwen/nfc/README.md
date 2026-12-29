# NFC on Linux ARM64

Run `bench/qwen/nfc/check.sh` from the Kit checkout after building `bin/native/aivk`. The check needs Rust, Bash, curl, shasum and Docker with Linux ARM64 support. Set `AIVK` for another compiler path and `UCD_CACHE` for an alternative to `target/ucd17`. The first run needs `AIV_FETCH=1` to fetch the four Unicode files into the cache. For an offline run, cache them and the Docker image once and use `AIV_OFFLINE=1`. The executable runs in a read-only container without a network or model weights.

[Unicode Standard Annex #15](https://www.unicode.org/reports/tr15/tr15-57.html) specifies canonical normalization. [Unicode 17.0.0 data](https://www.unicode.org/Public/17.0.0/ucd/) supplies canonical decomposition pairs, nonzero combining classes and full composition exclusions. The Rust host tool packs the pinned tables and test cases. The program performs decomposition, reordering, composition and UTF-8 conversion in [Aiv](../../../examples/qwen/src/nfc.aivl). The source distribution includes the [Unicode license](../../../examples/qwen/UNICODE-LICENSE.txt).

## Embedded tables

The checked-in [data module](../../../examples/qwen/src/nfc_data.aivl) contains 2,081 canonical mappings, 968 nonzero combining classes and 961 permitted composition pairs. Each 24-bit field occupies four printable bytes, most significant group first. Each six-bit group is encoded as its value plus 48, with 126 replacing 92 to avoid backslash escaping. Each table is sorted by its lookup key. Skip compatibility mappings. Hangul syllables are handled algorithmically.

The check regenerates and byte-compares the data module. To inspect generated source after updating a data version, use a separate output directory.

```sh
mkdir -p target/nfc-inspect
rustc --edition 2021 bench/qwen/nfc/data.rs -o target/nfc-inspect/pack
target/nfc-inspect/pack target/ucd17 target/nfc-inspect
cmp target/nfc-inspect/nfc_data.aivl examples/qwen/src/nfc_data.aivl
```

The parser's 16 KiB input bound is unchanged. For valid ASCII the normalizer returns the original string pointer. Otherwise each decomposed scalar uses one word holding its value and combining class. The generator verifies the maximum recursive expansion of four scalars per source scalar. Only combining runs containing an inversion require a stable counting sort. The algorithm tracks the starter and last unconsumed class to implement blocking. It encodes the resulting scalars into UTF-8 in place. The BPE scratch allocation uses the resulting byte count, which can exceed the source byte count. The caller resets the arena after tokenization.

## Coverage

The pinned Unicode files supply expected NFC values directly. For each row the first three columns must normalize to the second column, and the final two must normalize to the fourth. The test reports a one-based assertion index on mismatch, with the following ordering.

| Source | Rows | NFC checks |
| --- | ---: | ---: |
| [Unicode 17.0.0](https://www.unicode.org/Public/17.0.0/ucd/NormalizationTest.txt) | 20,034 | 100,170 |
| [Unicode 9.0.0](https://www.unicode.org/Public/9.0.0/ucd/NormalizationTest.txt) | 18,722 | 93,610 |
| Remaining assigned Unicode 17 scalars outside Part 1 in ascending order | 280,248 | 280,248 |
| Long combining runs and expanding input, each 16 KiB | 2 | 2 |

The older suite covers the data version used by `unicode-normalization-alignments 0.1.12` in the reference tokenizer. Newer assignments can differ from old tokenizers. This test covers NFC. BPE token boundaries and the handling of reserved chat markers are separate decisions. The tokenizer regression in `bench/qwen/tokenizer.aivl` also exercises decomposed Vietnamese, Greek and Korean and preserves literal marker handling.
