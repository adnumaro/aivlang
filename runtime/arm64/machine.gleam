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
