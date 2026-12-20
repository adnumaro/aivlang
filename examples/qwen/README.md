# Qwen2.5 on an ARM64 CPU

This Edition 4 program generates text from the official [Qwen2.5-0.5B-Instruct checkpoint](https://huggingface.co/Qwen/Qwen2.5-0.5B-Instruct/tree/7ae557604adf67be50417f59c2c2f167def9a775). The checkpoint stays in its original BF16 representation. The tokenizer, loader, model, decoding policy and input loop are Aiv. The static Linux executable needs neither a dynamic library nor a network. The compiler runs on the build host and emits the complete ELF internally.

## Try it

Run from the Kit checkout. The first download needs about 1 GB of storage and network access to the public model repository. The acquisition script verifies the exact files and refuses existing files with incorrect hashes. The model license accompanies the checkpoint. To use an existing cache, set `QWEN_CACHE` to its absolute path and `AIV_OFFLINE=1`. Docker is only a way to run this Linux executable from another OS.

```sh
just build
export QWEN_CACHE="$PWD/target/qwen-cache"
examples/qwen/fetch.sh "$QWEN_CACHE"
bin/aivk build examples/qwen --target aarch64-linux --freestanding
printf '%s\n' '{"id":1,"prompt":"Escribe un haiku sobre la luna.","limit":48}' |
  docker run --rm --platform linux/arm64 --network none --read-only --cpus=1 \
    --user 10002:10002 --cap-drop ALL --security-opt no-new-privileges \
    --mount "type=bind,src=$QWEN_CACHE,dst=/model,readonly" \
    --mount "type=bind,src=$PWD/examples/qwen/build/infer.elf,dst=/infer,readonly" \
    --entrypoint /infer -i rust@sha256:bdf548b9314415469f081d13981d641e7720fb716ca288af2006993cdf8fd819
```

On Linux ARM64 the executable can run directly with the verified files at `/model/model.safetensors` and `/model/tokenizer.json`. The emulator and Docker are unnecessary on native hardware. Allow enough RAM for the mapped weights, the operating system, temporary memory and activation cache.

## Implementation

- [weights.aivl](src/weights.aivl) checks file sizes, uses a private read-only mapping and verifies the SafeTensors header, names, BF16 types, shapes and byte ranges of the 290 tensors. The embedding matrix is shared with the output projection. The checkpoint hash is verified at packaging time.
- [bpe.aivl](src/bpe.aivl) reads the pinned tokenizer layout, builds tables for 151,643 tokens and 151,387 ranked pairs, splits text and performs byte-pair encoding. The tokenizer handles common Latin combining marks and selected Unicode categories. It omits full Unicode normalization and some classes. Token IDs for message boundaries are inserted explicitly. A marker typed by the user is ordinary text.
- [transformer.aivl](src/transformer.aivl) implements the 24 decoder layers, 14 query heads, two key/value heads, 64 components per head, rotary positions, causal attention, RMS normalization and gated feed-forward layers. A 12 MiB FP32 key/value cache supports 512 positions. The engine widens BF16 weights during dot products, uses FP32 arithmetic and selects the highest-scoring token. It skips vocabulary projection except where the next token is required.
- [infer.aivl](src/infer.aivl) wraps a single turn in the model's chat format with a short Spanish instruction and optional context. The process stays alive across requests. It restarts each prompt at position zero, ignores stale cache positions and reclaims temporary allocations between turns. It polls the input pipe between tokens and emits only complete UTF-8 prefixes.

## Protocol

Write one newline-terminated JSON object at a time to standard input. The maximum record length including the newline is 4,096 bytes. Use a positive integer `id`, a nonempty `prompt`, an optional trusted `context` string and a `limit` between 1 and 128, default 64. Use `{"id":0}` to cancel an active request. A new request also preempts the old one. Wait for completion before submitting another request if every response matters.

Read standard output as JSON lines. Each message contains `id`, cumulative `text` and a `done` flag. Regular output also includes `promptTokens`, `tokens` and `elapsedMs`. The final message can repeat the last prefix. A failed request includes `error`. File validation failure exits with status 71, tokenizer initialization failure with 72, and a bad input stream with 73. Answers are generated text. Treat them as untrusted data.

## Verification and limits

Run `just arm64-check` and `just qwen-check`. The first checks compiler output, binary32 operations, scalar tails, vector reductions and individual model operations on synthetic inputs. The second runs the pinned tokenizer tests, requires exit 71 with the weights absent, then checks two actual prompts with the weights present. The isolated test uses a cached Linux ARM64 Docker image with no network. A first-time image pull takes place on the build host.

This is a fixed checkpoint implementation. The input and reserved output must fit in 512 tokens. There is no training, conversation memory, GPU path, sampling control, general model loader or remote fallback. Exp, sine and cosine use bounded approximations. The checks do not establish numerical equivalence with a separate full reference implementation. The model can generate incorrect facts and arithmetic, even on short questions. Keep system actions under independent policy control.
