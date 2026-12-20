# Aiv server templates

`aiv-server` embeds the Erlang fragments used to assemble a checked Aiv worker.
The Kit selects the transaction entry, guarded access, storage, collaboration
and maintenance code for the approved application. Operator routines such as
`TRANSFER` and `REBALANCE` are selected separately for administrative workers.

Each public constant in [src/lib.rs](src/lib.rs) contains the original UTF-8
source of one header. `TEMPLATES` lists the file names and sources in filename
order. Use the individual constants when assembling a worker. The caller
supplies the generated declarations, ordering, separators and entry bindings.
The HTTP transport lives in [aiv-http](../http/README.md).

Keep deployment credentials and identity files outside the package. The
worker reads them at runtime. To add a template, list the header and its
constant in the inventory and test the interface used by the caller.

```sh
cargo test --locked --offline -p aiv-server
```

These tests check source coverage, byte equality and selected worker hooks.
They require no database, sockets or credentials. Live authorization, storage
and recovery need separate integration tests.
