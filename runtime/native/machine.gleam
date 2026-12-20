// Type signatures only. Every operation requires an explicit Machine grant.
import aiv/json

@external(erlang, "aiv_arm64_intrinsic", "load")
pub fn load(p: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "store")
pub fn store(p: Int, v: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "byte")
pub fn byte(p: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "put")
pub fn put(p: Int, v: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "ptr")
pub fn ptr(s: String) -> Int

@external(erlang, "aiv_arm64_intrinsic", "str")
pub fn str(p: Int) -> String

@external(erlang, "aiv_arm64_intrinsic", "sys")
pub fn sys(number: Int, a: Int, b: Int, c: Int, d: Int, e: Int, f: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "stack")
pub fn stack() -> Int

@external(erlang, "aiv_arm64_intrinsic", "base")
pub fn base() -> Int

@external(erlang, "aiv_arm64_intrinsic", "alloc")
pub fn alloc(n: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "mark")
pub fn mark() -> Int

@external(erlang, "aiv_arm64_intrinsic", "reset")
pub fn reset(p: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "copy")
pub fn copy(dst: Int, src: Int, n: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "parse")
pub fn parse(s: String) -> json.Value

@external(erlang, "aiv_arm64_intrinsic", "dump")
pub fn dump(x: json.Value) -> String

// Float values use IEEE binary32. Block operations read 128 adjacent elements.
@external(erlang, "aiv_arm64_intrinsic", "f32")
pub fn f32(p: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "bf16")
pub fn bf16(p: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "put_f32")
pub fn put_f32(p: Int, x: Float) -> Float

@external(erlang, "aiv_arm64_intrinsic", "sqrt")
pub fn sqrt(x: Float) -> Float

@external(erlang, "aiv_arm64_intrinsic", "float")
pub fn float(x: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "trunc")
pub fn trunc(x: Float) -> Int

@external(erlang, "aiv_arm64_intrinsic", "to_bits")
pub fn to_bits(x: Float) -> Int

@external(erlang, "aiv_arm64_intrinsic", "from_bits")
pub fn from_bits(x: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "dot_bf16")
pub fn dot_bf16(w: Int, x: Int, n: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "dot_f32")
pub fn dot_f32(a: Int, b: Int, n: Int) -> Float

// Sum count weighted binary32 rows into dst and return dst. Each row has 64
// elements. The stride between rows is in bytes. Weights are contiguous.
// The sum starts at positive zero and rounds after each multiply and add.
@external(erlang, "aiv_arm64_intrinsic", "weighted_sum64")
pub fn weighted_sum64(dst: Int, weights: Int, rows: Int, stride_bytes: Int, count: Int) -> Int

@external(erlang, "aiv_arm64_intrinsic", "bf16_block")
pub fn bf16_block(w: Int, x: Int) -> Float

@external(erlang, "aiv_arm64_intrinsic", "f32_block")
pub fn f32_block(a: Int, b: Int) -> Float

// Half-width reduction for 64-element rows.
@external(erlang, "aiv_arm64_intrinsic", "f32_block64")
pub fn f32_block64(a: Int, b: Int) -> Float
