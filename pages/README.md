# Aiv on GitHub Pages

The public site lives at [adnumaro.github.io/aivlang/](https://adnumaro.github.io/aivlang/). The home page leads to the [documentation](https://adnumaro.github.io/aivlang/docs/introduction.html), highlights the latest version and links to its [changelog](https://adnumaro.github.io/aivlang/docs/changelog.html). The shared navigation connects the home page, the documentation and the [research](https://adnumaro.github.io/aivlang/research.html). The [version notes](https://adnumaro.github.io/aivlang/version-notes.html) hold what each version asked and measured. The home page links to them beside the changelog, and so do the changelog of the documentation and the research page. The [product book](https://adnumaro.github.io/aivlang/Aiv.html) and the [language tour](https://adnumaro.github.io/aivlang/Aiv-tour.html) keep their addresses, because the version notes link to their anchors. Without an anchor, both addresses open the documentation, because the book was the documentation before the documentation had pages of its own. The footer links to the product book and the version notes. The notes link to the tour. All local links are relative, including those from the pilot.

The public documents use the reviewed **development checkout** with a site header and shared styling. `shell.mjs` defines the palette. The builder appends `guide-theme.css` to the public guide stylesheet and applies the same palette to the research pages. The original book and tour remain unchanged on disk. The public copies have their own digests. Release tags also have their own assets and checksums.

## Package an existing book

The builder searches its sources and every outgoing file for [private terms](../docs/research/terms.md), also with `--check`. It needs a built Kit and the list of the operator in `AIV_PRIVATE_TERMS`. It refuses `none`, and a book that was built with `none`.

Use Node.js 22 in a **complete project checkout** with the corresponding Pages sources under `pages/`. The builder reads the current root changelog, the two complete HTML files and their matching SHA-256 files in `docs/research/`. Have the book maintainer supply a reviewed pair before packaging. The builder also runs the generator of the [documentation](../docs/guide/README.md), which checks its new or changed examples with `bin/aivk` and Erlang. Run `just guide-live` first if it asks for it. The Pages scripts never execute studies, regenerate the book, change branches or publish.

```sh
node pages/build.mjs
node pages/build.mjs --check
(cd pages/build/aivlang && shasum -a 256 -c SHA256SUMS)
(cd pages/build/aivlang && shasum -a 256 -c Aiv.sha256 -c Aiv-tour.sha256)
```

The only publishable directory is `pages/build/aivlang/`. The existing repository ignore rule covers all of `pages/build/`. Keep that rule in the full checkout. The build compares both HTML digests, the version inventory, the IDs of the version notes, local links and anchors. It screens outgoing text for likely credentials, private keys, credential-bearing URLs and local home paths. Review the content as well. A pattern scan cannot establish that every sentence is public. Unexpected files and symlinks in the destination fail the check. The read-only check regenerates the expected bytes in memory and compares the entire tree. Keep the printed digest of `SHA256SUMS` with the review.

The following files make up the complete public inventory.

- `index.html`, `research.html`, `version-notes.html`, `site.css`, `archive.js`
- `aiv-droid.svg` is the tab icon. The sloth avatar remains available at `aiv-sloth.svg`. The shared header embeds `aiv-integrated.svg` so it also works in a standalone document. The footer serves the same artwork at `aiv-wordmark.svg`.
- `aiv-hero.svg` shows the sloth on the greater-than sign. In the six-second loop the droid types on a laptop and signals the sloth, who looks over and nods. With reduced motion the scene stays still.
- `docs/PAGE.html` for each page in `docs/guide/menu.json`, `docs/guide.css` and `docs/guide.js`
- `Aiv.html`, `Aiv.sha256`, `Aiv-tour.html`, `Aiv-tour.sha256` generated from the verified documents
- `branching-stories/index.html`, `branching-stories/meter.csv`, `branching-stories/prompt.txt`
- `design-research/index.html`, `security-research/index.html`, `ui-research/index.html`
- empty `.nojekyll` and `SHA256SUMS`, which covers every other file including the dotfile

The normal build requires all three approved pilot inputs and verifies the frozen prompt digest. An optional `node pages/build.mjs --preview` omits the pilot and writes to a separate `pages/build/preview/aivlang/`. Use `--preview --check` to verify that temporary view. Only the normal build is eligible for publication.

## Update the latest version

The first numbered heading in `CHANGELOG.md` determines the home version. Keep its snapshot date in `versions.json`. Review the two highlights in `home()` and the `homeRelease` object in `render.mjs` together. Set the exact version, edition and build status. Keep the hero, the featured research and the links to `docs/changelog.html` and `version-notes.html`. The refused program on the home page comes from the introduction of the documentation. The build stops if that program changes its error, so that somebody reviews the text beside it.

The normal and preview builds stop if either the reviewed version or its changelog section changes. After reviewing the summary, set `homeRelease.notesDigest` to the SHA-256 printed by this command from the full checkout. It includes the version and the entire trimmed section without the opening heading marker.

```sh
node -e 'const text = require("node:fs").readFileSync("CHANGELOG.md", "utf8").split(/^## /m).find(s => /^\d/.test(s)).trim(); console.log(require("node:crypto").createHash("sha256").update(text).digest("hex"))'
```

The builder checks both input digests before calling `decorate` in `interiors.mjs`. It checks every original anchor after adding the navigation from `shell.mjs`. It then computes the two downloadable checksums and the complete site manifest from the outgoing bytes. Never copy those digests back into the development checkout.

## What the research section holds

`research.html` lists research pages only. A research report tells one piece of research that was done before a part of Aiv was built. It states the problem, the prior art, the research questions, the method and the models that investigated, the findings with their evidence, the design that follows with the rejected alternatives, the threats to validity, the open questions and the references. It holds no history of versions, and nothing of what somebody asked the investigators in their own words. The three reports share one stylesheet and one skeleton. Branching Stories is a study of another kind, and the section says so. What a version asked and measured on the way is a version note.

## Navigate the version notes

`version-notes.html` includes every note in static HTML. With scripts enabled, filters apply across all versions before paging in groups of 13. Use the previous and next buttons or choose a page at either end of the results. Search terms and controls stay in the URL fragment. Without JavaScript all notes remain readable through native disclosures.

Link directly to `version-notes.html#study-revision-access`, `version-notes.html#v-0-3-0-dev-1` or `version-notes.html#method`. The page of results with the requested note opens. The notes were on the home page first, and then on `research.html`. Links to either address with these fragments forward to the same note when JavaScript is available. On the home page `#research` and `#branching-stories` forward to `research.html`. Without scripts, the visible links lead from both pages to the notes.

## Check the site in a browser

Run `node pages/serve.mjs` after the normal build. It checks the package and serves an in-memory copy of only the verified files on loopback under `/aivlang/`. Restart it after changes. For manual review, follow the printed URL, open the documentation, the book and the tour, search a result, follow its evidence link and try a narrow viewport. Use Ctrl-C to stop the server. The server and browser checks need loopback sockets and are separate from the project's offline checks.

With Playwright CLI and a compatible browser installed, run the following from the full checkout in a second terminal. Set `PREVIEW_URL` to the URL printed by the server. Run inside the ignored build directory to keep browser artifacts outside the publishable site.

```sh
cd pages/build
playwright-cli --session aiv-pages open "$PREVIEW_URL"
playwright-cli --session aiv-pages run-code --filename=../browser-check.js
playwright-cli --session aiv-pages close
```

Look for a result with an empty errors array. The check covers widths from 320 to 1280 CSS pixels, shared navigation, the menu and every page of the documentation, topic wrapping, pagination, filters, keyboard expansion, old bookmarks, evidence links, both documents, pilot navigation and the version notes without JavaScript. Building the site uses only Node standard modules. The browser check is optional tooling.

## Add a version note

Keep the evidence and its outcomes distinct. Use only material cleared for the public book or an explicitly approved publication. Leave out personal paths, customer information, private applications, credentials, raw session logs and unpublished studies. Keep the original failed attempts and distinguish original submissions from later replays. Record source size, guidance, repairs and metered totals separately. State missing measurements and limitations.

1. For a new version, add its exact changelog heading and ISO snapshot date to `versions.json` in newest-first changelog order. Use the date in the changelog entry when available. For versions from 0.2.0-dev.15 through 0.3.0 the date is the local Git author date of the commit introducing the changelog heading. Review with `git log -p --format='%as %h' -- CHANGELOG.md`. Describe a differing observation or interim update date in the note. Never infer trial dates from build timestamps.
2. Add an object to `current.json` only for a question about the product that was answered with a measurement: a trial with an author, a comparison of Aiv with another language or of two forms of the language that reports a measured difference, or a probe of what the compiler and the Kit catch and miss. A test that a feature works, a load or recovery test, a timing of one system, a check that two targets agree, packaging, a test suite, a fix and an audit are not version notes. They belong in the changelog and the book. A version without such a question adds no note and has no section on the page. The older tables cover 0.2.0-dev.27–34 in `services.json`, dev.15–26 in `experiments.json` and the earlier history in `history.json`. These are editorial summaries. One protocol can support several observations, and a suite can include previous tests.
3. Pick a stable lowercase ID using letters, digits and hyphens. The permanent link is `version-notes.html#study-ID`. Use a short title, plain English text for the method, measured result and limit, and one topic from Authoring, Interfaces, Language, Runtime, Storage or Verification. Use an existing book anchor without a hash as the source. Anchors starting with `tour-` open the standalone tour. The site adds the link to the matching changelog entry.
4. Keep distinct observations separate when the task, budget or controls change. Corrections can keep their ID if the note explains the earlier failure. For a research page, explicitly list its approved inputs and links in the builder and renderer. Freeze any required digests. Never copy a directory of experiment files into the output.
5. Rebuild, check, review the new links and repeat the browser check.

A shortened example uses the existing parentheses comparison.

```json
{
  "version": "0.3.0-dev.2",
  "id": "syntax-parentheses",
  "title": "When can parentheses go?",
  "topic": "Language",
  "method": "Compare the seven alternatives with the recommended forms.",
  "result": "Edition 4 rejected all seven alternatives.",
  "limit": "The results depend on the expression, bindings and edition.",
  "source": "tour-syntax-review"
}
```

## Update the publishing branch

The publishing coordinator maintains a separate branch named `codex/github-pages`. GitHub Pages serves **only `/docs` on that branch**. Run the generator in the full checkout, where the original book and changelog live. Never replace the project's documentation tree there.

1. Prepare the separate publishing checkout. Put the **contents** of the verified `pages/build/aivlang/` directly in its `/docs`, including `.nojekyll`. Do not add a nested `aivlang` folder. Compare with `diff -r pages/build/aivlang "$PUBLISH_CHECKOUT/docs"` from the full checkout and run `(cd "$PUBLISH_CHECKOUT/docs" && shasum -a 256 -c SHA256SUMS)`. Review all differences, including stale files.
2. Keep the sources under `/pages` on that branch outside the served tree. Copy only `.gitattributes`, `README.md`, `build.mjs`, `render.mjs`, `shell.mjs`, `interiors.mjs`, `serve.mjs`, `browser-check.js`, `archive.js`, `site.css`, `guide-theme.css`, `aiv-integrated.svg`, `aiv-hero.svg`, `aiv-droid.svg`, `aiv-sloth.svg`, `versions.json`, `current.json`, `services.json`, `experiments.json`, `history.json` and the three listed pilot inputs. Leave build output, screenshots, browser settings and development files out of the source copy.
3. Review the branch diff before publication. After deployment verify the public home page, the exact tour fragment, the book, the version notes, an old `research.html#study-ID` link, pilot return links and the manifest against the reviewed package. The coordinator manages remote access and deployment separately.
