# Replacing one compiled document vote

Can a stock Gleam predicate replace the generated Aiv predicate while keeping the same packaged host? This public control tests the compiled boundary for four document policies. It runs locally without a database, credentials, a model or a network service.

## Run

Use the [Kit build prerequisites](../../README.md) and a stock Gleam compiler on the path. The original control used Gleam 1.19.2 and Erlang/OTP 29. From the repository root run `just build` and then `just vote-host`. The latter runs [run.sh](run.sh), which copies this dependency-free Gleam package into a new temporary directory. It removes that directory on exit.

Tool versions go to standard error. The final JSON report on standard output includes SHA-256 digests of the tool binaries, case sequence, packages, launch sections and modules, plus vote counts and module sizes. Each comparison uses the files produced in that run. ZIP timestamps and build metadata can change between runs.

## Method

1. Derive and build four services from the [review specification](../../examples/review/product.toml). Only the list of fields that must contain non-whitespace text changes. Each derivation uses the revision returned by the Kit preview.
2. Compile the [Gleam predicates](src/) with stock Gleam. Check that the input type declarations match the generated domain byte for byte. Both implementations use the same linked [nonblank helper](src/aiv/text.gleam) where required.
3. [Read the abstract forms](pair.escript) from each stock BEAM. Change only the module name attribute to `aivapp@@document`, the identity expected by the compiled host. Recompile those forms with OTP, check the vote's imports and exports and replace just that archive entry. Reopen the result and require identical launch sections, module names and bytes for every other entry including `aiv_entry.beam`.
4. Load each package in a fresh VM and invoke the exported pure `main/1` on typed tuples. Compare each adapted Gleam vote with its original stock BEAM in the same VM. Then compare each Aiv and Gleam answer at the same ordinal. A discrepancy, unexpected interface, unexpected count or missed mutant fails the run.

The [finite profile](../../tools/cli/tests/vote_delta.rs) uses both statuses and six strings for each of title and content. These are the empty string, one space, two spaces, `"A"`, `" A "` and `"0"`. This gives 72 ordered inputs per profile and 288 paired observations.

| Profile | Fields rejecting whitespace-only input | Expected positive votes |
|---|---|---:|
| [plain](src/plain.gleam) | None | 50 |
| [title](src/title.gleam) | Title | 30 |
| [content](src/content.gleam) | Content | 30 |
| [both](src/both.gleam) | Both | 18 |

Every profile rejects empty strings. The [mutant](src/mutant.gleam) omits the content check in the plain profile. It must allow ten additional inputs. The first is a draft with a single space as its title and empty content.

The [recorded run](observed.json) is a snapshot from dev.16. Check the counts and within-pair identities when reproducing it. Archive timestamps, tools and installation paths may change whole-package digests.

## Limits

The observer calls the vote directly. It does not start the host, test authorization or exercise persistence, publication, retries or recovery. A shared helper can agree with itself on a defect. The corpus is public and finite. Agreement establishes substitutability only for these observations. The stock compiler must retain abstract code for the name adaptation.

The Gleam implementations are mechanical controls. The experiment measures neither author success nor billing, token cost, compilation speed or runtime performance. Module sizes include different compiler metadata. Loading and recompiling trusted, local test modules here supplies no sandbox or production approval path.
