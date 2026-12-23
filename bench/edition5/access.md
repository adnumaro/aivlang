# Changing one access decision in Edition 4

## Task

Allow a level-one member to edit a draft without relaxing permissions for an archive or a restricted item. Keep the public inputs, nominal types and authority unchanged. Aiv's own decision is the subject of this exercise. It does not need a class hierarchy, dynamic dispatch or a new runtime.

This is a fixed synthetic replay on the published Kit 0.3.0-dev.2 at commit 869a52d. All files are local to a temporary application directory. There is no shared session, live identity, persistence, network, database or authoring cost measurement. The test supplies trusted fixture values directly. An actual service must obtain membership from its trusted identity source. The policy module is pure, and only the harness may print. Rebuild before choosing a different implementation.

## Reproduce

Create a temporary folder with a src directory. Put the following files in that folder. From the repository root set `KIT="$PWD/bin/aivk"` before changing to the temporary folder. Use the existing Edition 4 Kit. Run `"$KIT" check --json` on each version, then `"$KIT" run` on each successful version. Capture the output and the first diagnostic separately. Reset to the baseline before each negative control.

### aiv.toml

```toml
edition = 4
entry = "main"

[modules.main]
exports = ["main"]
imports = ["domain", "policy", "aiv/console"]
grants = ["Print"]

[modules.domain]
exports = []

[modules.policy]
exports = ["allow"]
imports = ["domain"]

[inputs]
"policy.allow" = ["actor:domain.Member", "item:domain.Target"]
```

### src/domain.aivl

```aiv
pub type Member { Member(level: Int) }
pub type Device { Device(level: Int) }
pub type Target { Draft Archive Restricted }
```

### src/main.aivl

```aiv
main!Print =
  let junior = domain.Member(1)
  let senior = domain.Member(2)
  let lead = domain.Member(3)
  show(policy.allow(junior,domain.Draft),policy.allow(senior,domain.Draft),policy.allow(junior,domain.Archive),policy.allow(senior,domain.Archive),policy.allow(lead,domain.Archive),policy.allow(lead,domain.Restricted))

show a b c d e f!Print = case #(a,b,c,d,e,f)
  #(False,True,False,False,True,False) -> ~p"baseline"
  #(True,True,False,False,True,False) -> ~p"expanded"
  _ -> ~p"unexpected"
```

### src/policy.aivl

```aiv
Rule = Minimum(Int) | Closed

allow actor item = matches(rule(item),actor.level)
rule item = case item
  domain.Draft -> Minimum(2)
  domain.Archive -> Minimum(3)
  domain.Restricted -> Closed
matches rule level = case rule
  Minimum(limit) -> level >= limit
  Closed -> False
```

### One permitted change

Change just `Minimum(2)` to `Minimum(1)` on the draft branch. The other five observations must remain unchanged. The local variant representation separates selection of a rule from applying it. For these three branches, the following complete replacement of src/policy.aivl is also sufficient. Keep the same caller and manifest.

```aiv
allow actor item = case item
  domain.Draft -> actor.level >= 1
  domain.Archive -> actor.level >= 3
  domain.Restricted -> False
```

### An attempted generalization

Replace the entire policy module with the following code. The function parameter would let another caller supply its own rule. No behavior of the supplied gate needs this dynamic choice to meet the task.

```aiv
allow actor item = apply(gate,item,actor.level)
apply gate item level = gate(item,level)
gate item level = case item
  domain.Draft -> level >= 1
  domain.Archive -> level >= 3
  domain.Restricted -> False
```

### Negative controls

1. On the baseline, replace `domain.Member(1)` in main with `domain.Device(1)`. The field has the same spelling and type, but the parameter contract requires a Member.
2. On the baseline, add `"aiv/console"` to the policy module's imports without adding any grant. Replace just the definition of allow with the following three lines.

```aiv
allow actor item!Print =
  let _ = ~p"outside"
  matches(rule(item),actor.level)
```

### Compare a built-in callback position

Use a second temporary application with only the following manifest and main module. The named callbacks make decisions on synthetic events. Two identical events should produce the same receipt without a second change.

```toml
edition=4
entry='main'
[modules.main]
exports=['main']
imports=['aiv/flow','aiv/console']
grants=['Print']
```
```aiv
main!Print =
  let rows = flow.run([1,1],0,key,gate,add,show,flow.Codes(0,11,12))
  verify(rows)
key _x = "a"
gate _state event = flow.Change(event,0)
add state event _version = Ok(state + event)
show stock revision status = #(stock,revision,status)
verify rows!Print = case rows
  [#(1,1,0),#(1,1,0)] -> ~p"expected"
  _ -> ~p"unexpected"
```

Replace the definition of key with these three lines. The module already has the Print grant, but the built-in callback contract requires a pure function.

```aiv
key _x!Print =
  let _ = ~p"side effect"
  "a"
```

## Interpretation

Inspect the separate [observations](observations.md) for the actual outputs. The manifest limits imports and exports. The nominal input contract fixes which actor and target the public operation accepts. Each caller also checks what it does with the returned value. None of those facts proves semantic interchangeability. The two policy versions differ on a real decision and the six observations cover a finite subset of inputs.

A user operation cannot generally accept an arbitrary function parameter in this edition. The [effect checker](../../tools/cli/src/effects.rs) admits named callbacks in specific compiler-owned positions and verifies their purity. The [flow operation](../../packages/core/flow.gleam) is an example. The contract prevents a callback from increasing the caller's authority. Simply permitting an arbitrary function would require an explanation of how its effects and dependencies are accounted for. The demonstrated task needs no such extension. A useful further trial would vary independently developed policy providers while keeping an actual caller, its permissions and its public inputs fixed.

