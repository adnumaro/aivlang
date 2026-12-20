# External BEAM adapters

From the Kit repository root, build the two pinned Hex packages once and verify the installed files offline.

```sh
sh packages/adapters/install.sh
sh packages/adapters/install.sh --check
```

`aivk prepare PROJECT` chooses the adapters from resolved references. A maintainer can install a single adapter with `sh packages/adapters/install.sh decimal` or `sh packages/adapters/install.sh gleam_stdlib`. Each requires only its own language toolchain. The complete installer needs HTTPS access to `repo.hex.pm`, curl, tar, a SHA-256 tool (`sha256sum` or `shasum`), OTP, Elixir and Gleam. The offline check uses plain OTP, a SHA-256 tool and `cmp`. It checks the source pins and local file index before exercising decimal precision, negative numbers, combining characters and Unicode case expansion.

| Hex release | Outer tarball SHA-256 | Installed modules |
| --- | --- | --- |
| [decimal 3.2.1](https://hex.pm/api/packages/decimal/releases/3.2.1) | `d965b1477e3265351fa10f545c318b057254873bee9b86b26e9ed5c474483c75` | `Elixir.Decimal`, `Elixir.Decimal.Context`, `Elixir.Process` |
| [gleam_stdlib 0.65.0](https://hex.pm/api/packages/gleam_stdlib/releases/0.65.0) | `7c69c71d8c493ae11a5184828a77110eb05a7786ebf8b25b36a72f879c3ee107` | `gleam@string`, `gleam_stdlib` |

Both releases declare zero Hex dependencies. Each archive must match the pinned digest before extraction. Decimal compiles directly with `elixirc`. Its context uses [Elixir.Process](https://github.com/elixir-lang/elixir/blob/v1.20.5/lib/elixir/lib/process.ex) from the installed toolchain. Gleam compiles with an empty library directory and development code disabled. The installer accepts only the two fixed names, with no custom source paths or build options. It never uses the PostgreSQL driver or application code.

Each directory under `bin/aiv-beam/` contains the approved `ebin/` files, license notices, the source pin and a local `SHA256SUMS`. Only tested files replace an earlier installation. Protect the Kit directory and its toolchain against writes by applications. The local index detects accidental changes. An actor who can replace both index and modules can replace the Kit. The compiler's advisory policy runs separately from installation. Skipping advisory lookup still requires the installed files and compiler checks.

The [console example](../../examples/external/) uses three operations. [The bridge](aiv_bridge.erl) calls `Decimal.new/1`, `Decimal.add/2` and `Decimal.to_string/2` in a worker with 70 digits of precision, or `gleam@string:reverse/1` and `gleam@string:uppercase/1`. Each adapter exposes only the reviewed calls. The worker shares the VM and provides no security sandbox.

## Linux replay

The tested toolchain is Elixir 1.20.5, Gleam 1.19.2 and OTP 29. OTP 29 reports three deprecated uses of `catch` in upstream `gleam_stdlib.erl` during compilation. To replay the offline check on Linux with the pinned OTP image already local, run the following from the Kit root.

```sh
tar -cf - packages/adapters/install.sh bin/aiv-beam | \
  docker run --pull never --rm -i --network none --read-only \
    --tmpfs /tmp:rw,nosuid,nodev --cap-drop ALL --security-opt no-new-privileges \
    --user 10001:10001 -e HOME=/tmp -e LANG=C.UTF-8 --entrypoint sh \
    erlang:29-slim@sha256:bef861ec135904f9e0e3db5544764ae70e2b537c0ca2eb6cab24f19365497288 \
    -ec 'cd /tmp && tar xf - && sh packages/adapters/install.sh --check'
```

The [Linux Kit image](../../packaging/linux/Dockerfile) also runs the Aiv example without networking. It uses `skip` only in a temporary project. The installed example retains `strict`.
