# Three authors, one station

The programs and prompts of this trial use an older syntax and left the tree. Read or replay them at the tag [v0.3.0-dev.3](https://github.com/adnumaro/aivlang/tree/v0.3.0-dev.3/bench/team), with the Kit of that tag.

A station dispatches battery packs, receives returns and charges batteries. The [driver](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/team/fixture/src/driver.aivl) composes three contracts. A controller fixes module permissions, the movement selector, the quantity field and the three destinations in the [policy](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/team/fixture/aiv.toml). Two public operations share a file. The third is a dedicated transition.

We issued three tickets from the same checked source and kept their revision identifiers at the controller. Three fresh GPT-6.3 Astra authors at Ultra effort each received one instruction to read a request and write a body. They were told to use only that request. The runner added the ticket identifiers, checked the bodies separately and together, then compiled exactly the returned sources in a temporary project. No author needed to see the other work. Access was constrained by instruction, without OS isolation. The sessions were independent. Their scheduling does not measure parallel author throughput.

| Operation | Request including compiler card | First body | Author task |
|---|---:|---:|---|
| access.gate | 193 | 109 | [Check access and lock order](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/team/gate/request.md) |
| access.units | 155 | 57 | [Convert packs to units](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/team/units/request.md) |
| rack.step | 262 | 51 | [Validate serials and revisions](https://github.com/adnumaro/aivlang/blob/v0.3.0-dev.3/bench/team/step/request.md) |

All three first drafts composed. The six possible arrival orders produced the same bytes. Each order was checked statically. The single resulting program matched all 6,480 observations. The matrix includes three starting states, five actions, six pack counts, two revisions, three serials, four roles and three lock values. Invalid actions fail at the outer access gate, before the inner invalid-route status can occur.

All 827 visible tokens are counted once using o200k_base. The test excludes orchestration, reasoning, filesystem commands, ticket metadata, policy, fixture construction, driver and oracle. The [replay](check.py) regenerates each packet from the live ticket, verifies the recorded base and the merged response digest, and compares replies against net changes per pack. Run `just build` then `uv run bench/team/check.py --check`. The authors are never rerun.

Controls reject missing, repeated and stale proposals, an escaping declaration and a transfer override. An always-open gate passed static composition yet disagreed on 5,724 of 6,480 observations. That control demonstrates why product tests must be owned separately. A digest identifies what the runner checked. It grants no permissions and provides no author authentication, runtime sandbox or atomic checkout update.
