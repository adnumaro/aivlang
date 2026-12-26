# CPU kernel comparison

The published times compare the Kit of commit `162970c` with the Kit of its day. That Kit cannot read the current syntax, so repeat them from the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/arm64). In this tree, pass as the first argument an earlier Kit that reads these sources. The second argument names a new results directory. The current executable defaults to `bin/native/aivk` and can be overridden with `AIVK`. Use a Kit built with the default `native` Cargo feature.

```sh
just native-kit
bash bench/arm64/kernels.sh /path/to/previous/aivk target/arm64-timings
```

The script requires Bash, jq, shasum and the Linux ARM64 Docker image pinned in [kernels.sh](kernels.sh), already cached. It compiles the same synthetic [workload](kernels.aivl) twice. Only the implementation of the weighted sum differs at the source level. The previous version uses the [original scalar loop](scalar.aivl) and the current version uses [weighted_sum64](simd.aivl). Both perform the final scaling. The compiler changes also affect the projection and score kernels.

Each process gets one CPU of quota and runs with a read-only filesystem and networking disabled. Six pairs alternate which build runs first. A warm-up call precedes each timed loop. The guest measures elapsed nanoseconds with Linux CLOCK_MONOTONIC, excluding process startup, data preparation and output. Counts below describe the work in **one iteration** of a loop.

| Kernel | Iteration | Repetitions per process |
| --- | --- | ---: |
| projection-896 | 4,864 rows of 896 BF16 weights times an FP32 vector | 96 |
| projection-4864 | 896 rows of 4,864 BF16 weights times an FP32 vector | 96 |
| scores-64 | 14 queries against 512 keys each, 64 FP32 elements per dot, then scaling | 256 |
| values-64 | 14 weighted sums of 512 rows, 64 FP32 elements per row, then scaling | 64 |

Two key/value groups serve seven query heads each. Consecutive rows of the same group start 512 bytes apart. Each run writes all 55,296 bytes of final FP32 output to a separate file. The driver requires byte equality with the first reference run and SHA-256 `825b82f3afaf4aa909a6724453bc5ec3da8e61c82695123f76e71a9421be007a` for every capture. Any extra data on standard error also fails validation.

`builds.jsonl` records compiler and executable digests. `samples.jsonl` contains raw elapsed times, iteration counts and pair numbers. `summary.json` reports median nanoseconds per iteration for each build and the ratio of these medians. Keep the samples when reporting the ratios, since the host scheduler and concurrent load affect timings. Repeated inputs are cache-friendly. The figures exclude softmax, tokenization and model loading. Measure a separate end-to-end workload to assess generation speed.
