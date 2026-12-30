# Ebb Press design handoff

[Programme.html](Programme.html) is the supplied design for a fictional print studio. The handoff includes the files and their digests. It lacks the original brief, model and prompt, so a reviewer cannot establish what the designer saw. The illustration, type, colors and interactions are part of the handoff. Keep this file unchanged. Use it as the design input to `aivk compare`.

Open the file locally. At 390 and 1440 CSS pixels, open each workshop with the keyboard. Opening one closes the previous one. The availability filter leaves the first two workshops. An incomplete interest slip needs a name and a valid email address. A complete one shows the print instruction. Clearing it restores the empty fields. The slip stays in the browser and reserves no place.

## The designer's change

After the first implementation, the designer moved *Cut a coastline* from two places left to the waiting list. [The patch](waiting-list.patch) records the exact second delivery. It changes the badge, the accessible description and the printable slip. The filter now leaves only *First impressions*.

Reconstruct that design in a new directory from the repository root.

```sh
reference=bench/pages/ebb/reference
changed=$(mktemp -d)
cp "$reference/Programme.html" "$changed/"
patch -s -d "$changed" -p1 < "$reference/waiting-list.patch"
shasum -a 256 "$reference/Programme.html" "$changed/Programme.html"
```

| Design | SHA-256 |
| --- | --- |
| First delivery | `0af6152ea60ac37f6e6efba66fb709fb747f13f5ca493504a1be831f89b06800` |
| Waiting list | `0edbb2419f21109ea85b7d7f6e37e8ae285108d0b466497e96d96e8980161939` |

Use the second file as the reference for the changed implementation. Record mismatches, including controls that the implementation cannot express. A successful type check says nothing about a visual match.
