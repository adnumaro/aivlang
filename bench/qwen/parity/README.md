# Qwen differential and timing tests

These are opt-in local CPU checks. Build the Kit with stable Rust. Provide Bash, jq, curl, shasum and Docker with the ARM64 image pinned in [capture.sh](capture.sh). Cache the image with `docker pull --platform linux/arm64 rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819`. Use an ARM64 host for performance measurements. Allow several GB of RAM and disk space for the pinned checkpoint, host tools and about 1 GB of score files.

```sh
just native-kit
export QWEN_CACHE="$PWD/target/qwen-cache"
AIV_FETCH=1 just qwen-parity
```

With `AIV_FETCH=1` the first run fetches the [pinned checkpoint](../../../examples/qwen/README.md), tokenizer, configuration, chat template and Rust crates. Without it a missing input stops the check. The host [Rust workspace](Cargo.toml) is separate from the compiler. None of the comparison code runs inside the shipped application. Both Aiv generation passes run without networking.

## Reading the result

[check.sh](check.sh) prints a fresh output directory. The [corpus](fixtures/cases.jsonl) fixes each prompt, system instruction, seed, decoding settings and output budget. It includes multilingual text, normalization, reserved markers, greedy and seeded output, and inputs up to 2,032 tokens plus a 16-token budget.

1. [oracle](src/bin/oracle.rs) loads the original BF16 file into the Candle 0.9.2 Qwen2 implementation on the host CPU in FP32. It renders the official template and applies Tokenizers 0.22.2 independently. Each case starts with a cleared cache. Greedy uses Candle argmax. For sampling, an independent Rust implementation ranks the Candle logits and uses f64 exponentials and the same specified random sequence as Aiv. It does not use a library-default sampler or read Aiv decisions.
2. [trace.sh](trace.sh) builds a temporary copy that logs input IDs, generated IDs before stop handling and all 151,936 FP32 logits per prediction. The unmodified executable also runs every case. The processes generate freely from their own preceding tokens.
3. [audit](src/bin/audit.rs) compares IDs including stops, checks the unmodified output stream against the trace, and verifies visible prefixes. Only identical preceding IDs qualify for numeric comparisons. It rejects missing captures, nonfinite values, different winning tokens or a maximum absolute error of 0.01 or more on matched prefixes.
4. The default reference recognizes reserved chat markers in user content. Aiv treats them as text. A separate control encodes just the user field literally in the reference, retaining the actual template boundaries. The test requires the expected difference on the original input and exact agreement on all 60 cases under a common policy. It never replaces Aiv inputs with reference IDs.

Inspect `comparison.json`, `tokens.csv` and `audit.log`. The CSV contains a separate `literal` variant in addition to the 60 primary cases. The `native`, `shipped`, `candle` and `literal` directories retain individual captures. Recheck existing captures against the same source revision with `bash bench/qwen/parity/check.sh --compare-only ABSOLUTE_CAPTURE_DIR`. This replays the audit only. Matching token IDs cannot certify factual accuracy or agreement outside this corpus.

## Measuring generation

Save the previous uninstrumented Linux `infer.elf` before rebuilding. Run `just qwen-bench /absolute/path/to/previous.elf`. The [driver](../performance.sh) compares the old and current executable in separate runs with the same model, prompts, limits and one CPU of quota. The current build must produce the same output streams, excluding elapsed time. The [summary](summarize.sh) uses the median of three trials per build and ratios of medians. Time starts before tokenization and excludes process startup and model initialization. First output measures the first visible prefix. The rate divides the remaining visible token count by the interval from the first frame to the first occurrence of the last visible token. This excludes a later stop-only frame. Total time includes stop evaluation. Use the 128-token fixed-length case for sustained generation. Run without other heavy jobs and retain the raw samples. See also the [isolated kernel measurements](../../arm64/README.md).

## Local observation on 20 December 2026

On an Apple M1 Pro, 59 of 60 end-to-end sequences agreed with the default reference, up from 55 on the same corpus. The literal-marker control aligned all 6,393 input IDs and 801 next-token choices, including stops. The largest absolute difference across 121,700,736 logits was 0.000217, rounded up. The 18 seeded cases agreed on 303 choices, of which 108 differed from greedy decoding. The 1,008-token badge case produced the wrong answer in both engines. Token agreement and factual accuracy are separate measurements.

The following medians use the previous uninstrumented executable from Kit `162970c` (SHA-256 `47901e42f8e9afa8dc2e9f4a56c82ab81dfd6547c7174fbed9aa5a86904daf60`) and the upgraded executable (SHA-256 `065dfe6c0c231bfaabf6d74f2ae3de8d228934c0914ba9cb328e8ac0e9abce2c`). Both ran under Linux ARM64 virtualization with one CPU of quota on the same shared Mac. There was no core affinity or thermal control.

| Input + output tokens | Previous total | Current total | Speedup |
| --- | ---: | ---: | ---: |
| 32 + 24 | 4.118 s | 2.852 s | 1.44× |
| 240 + 4 | 20.543 s | 11.868 s | 1.73× |
| 384 + 128 | 59.340 s | 28.380 s | 2.09× |

The first visible token on the 384-token input arrived after 19.452 seconds, down from 38.060. Sustained generation rose from 5.92 to 14.21 tokens per second. These observations apply to the measured host and workloads only.
