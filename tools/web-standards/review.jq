# Require one complete document or marker. Never render HTML or follow extracted links.
def exactly_one:
  if length == 1 then .[0] else error("expected one value") end;

def revision($pattern):
  [match($pattern; "g") | .captures[0].string] | exactly_one;

# BCD can include several historical statements. Only compare the open one.
# Any new conditions (flags, prefixes, partial support, notes) require review.
def added:
  if type == "array" then map(select(has("version_removed") | not)) | exactly_one else . end
  | if has("version_removed") then error("no open statement")
    elif .version_added == false then false
    elif (.version_added | type == "string" and test("\\A[0-9]+(\\.[0-9]+)*\\z")) then
      if keys == ["version_added"] then .version_added else "qualified" end
    else error("invalid support") end;

def feature:
  .__compat
  | [.status.standard_track, .status.experimental, .status.deprecated] as $flags
  | if ($flags | all(type == "boolean") | not) then error("invalid status") end
  | .support
  | {chrome: (.chrome | added), firefox: (.firefox | added), safari: (.safari | added)}
  | if $flags == [true, false, false] then . else . + {status: $flags} end;

($saved | exactly_one) as $old
| ($grid | exactly_one | .css.properties["grid-template-columns"]) as $columns
| {
    html: ($html | revision("href=/commit-snapshots/([a-f0-9]{40})/ class=changes id=commit-snapshot-link>")),
    css: ($css | revision("This version:\\s*<dd><a class=\"u-url\" href=\"(https://www\\.w3\\.org/TR/[0-9]{4}/NOTE-css-[0-9]{4}-[0-9]{8}/)\"")),
    baseline: {
      "grid-template-columns.repeat": ($columns.repeat | feature),
      "grid-template-columns.minmax": ($columns.minmax | feature)
    },
    modern: {
      "@container": ($container | exactly_one | .css["at-rules"].container | feature),
      "container-type.inline-size": ($sizing | exactly_one | .css.properties["container-type"]["inline-size"] | feature)
    }
  } as $new
| [
    (("html", "css") as $doc | select($old[$doc] != $new[$doc])
    | "General revision changed (\($doc)): \($new[$doc]). Assess relevance to both profiles."),
    (("baseline", "modern") as $profile | ($new[$profile] | keys[]) as $name
    | select($old[$profile][$name] != $new[$profile][$name])
    | "Support data changed (\($profile)): \($name). Review affected styles and fallbacks.")
  ]
| if length == 0 then "unchanged" else join("\n") end
