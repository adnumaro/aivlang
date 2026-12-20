# Install Aiv UI

Copy the entire `runtime/ui` directory to move this source distribution between machines. Its version appears at the top of [modules.toml](modules.toml). The installer requires Bash and standard macOS or Linux command-line tools. It runs locally and downloads nothing.

From the Kit checkout, point the installer at an existing Edition 4 project with `src/`, an explicit `entry` and ordinary `[modules.NAME]` tables.

```sh
bash runtime/ui/install.sh PROJECT
bash runtime/ui/install.sh PROJECT --check
bin/aivk check PROJECT
```

The installer appends missing tables to `aiv.toml` and copies the corresponding sources.

| Selection | Modules |
|---|---|
| Default | `ui`, `design`, `compose`, `layout` |
| `--components` | `ui`, `design`, `compose` |
| `--core` | `ui` |

For example, `bash runtime/ui/install.sh examples/savia --core --check` verifies the copy used by Savia without editing the project.

Add the module names you use to the calling module's `imports` yourself. Existing callers, grants and exports stay unchanged. Review and version the copied sources with your project.

`--check` is read-only. Missing files or declarations fail the check. Installation reuses matching copies and refuses conflicting files, policies and symbolic links at the destination. Compare local edits with this package before upgrading. For quoted table names, multiline strings or other unsupported manifest layouts, copy the sources and merge the tables manually. Run `bin/aivk check PROJECT` after merging.

## Try a segmented control

[Selector](../../examples/selector/src/selector.aivl) is a client template. Copy it to a new directory and install `--components` there. A host renders `selector.view(model)` and passes `state.Press(revision,name,key,value)` to `selector.receive`. Use the revision of the displayed view. Reversing the row changes positions while each control keeps its name and key.

`bash bench/ui/selector.sh` installs the modules into a temporary copy and replays the [Aiv checks](../../bench/ui/selector/checks.aivl) on OTP. Add `--js` for JavaScript or `--arm64` for a native Linux ARM64 replay. The latter requires a cached Docker image on other hosts.
