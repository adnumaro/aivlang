# Install Aiv UI

The source package consists of [install.sh](install.sh), [modules.toml](modules.toml) and the `src/` directory. Keep them together when copying the library. The first line of `modules.toml` gives the library version. Installation uses Bash and standard macOS or Linux tools. It runs offline without the Kit, Node.js or a native backend. The optional `web/` directory contains the browser packer and its own dependency lock.

From the package directory, point the installer at an existing Edition 4 project with `src/`, an explicit `entry` and ordinary `[modules.NAME]` tables.

```sh
bash ./install.sh PROJECT
bash ./install.sh PROJECT --check
```

The installer appends missing tables to `aiv.toml` and copies the corresponding sources.

| Selection | Modules |
|---|---|
| Default | `ui`, `design`, `compose`, `layout` |
| `--components` | `ui`, `design`, `compose` |
| `--core` | `ui` |

Add the module names you use to the calling module's `imports` yourself. Existing callers, grants and exports stay unchanged. Review and version the copied sources with your project.

`--check` is read-only. Missing files or declarations fail the check. Installation reuses matching copies and refuses conflicting files, policies and symbolic links at the destination. Compare local edits with this package before upgrading. For quoted table names, multiline strings or other unsupported manifest layouts, copy the sources and merge the tables manually. With a Kit on your path, run `aivk check PROJECT` after merging.

## From an Aiv checkout

The installer resolves sources relative to its own location. From the repository root, `bash packages/ui/install.sh examples/savia --core --check` verifies the copy used by Savia without editing the project. Run `bash bench/ui/install.sh` to test a standalone copy with only the source package and standard tools.

[Selector](../../examples/selector/src/selector.aivl) is a client template. Copy it to a new directory and install `--components` there. A host renders `selector.view(model)` and passes `state.Press(revision,name,key,value)` to `selector.receive`. Use the revision of the displayed view. Reversing the row changes positions while each control keeps its name and key.

`bash bench/ui/selector.sh` installs the modules into a temporary copy and replays the [Aiv checks](../../bench/ui/selector/checks.aivl) on OTP with `bin/aivk`. For JavaScript, run `just javascript-kit` and add `--js` to the replay command. This uses `bin/javascript/aivk` and Node.js. The `--arm64` replay runs on Linux ARM64 or with a cached Docker image on other hosts. Set `AIVK` to the absolute path of a compatible Kit to override the default binary.
