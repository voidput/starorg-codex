---
title: Our own patch format for CIG data bugs
tags: [docs, decisions]
updated: 2026-12-18
---

# Our own patch format for CIG data bugs

Status: accepted (2026-11-14), revised the same day after review; extended 2026-11-22
(curated `fill_name` names), 2026-11-29 (patch repos: `revision`, an order between tiers,
`overridden`), 2026-11-30 (schema 2: options, `min_app`, `.patch2.toml`) and 2026-12-18
(`add`: a key stock lacks)

## Context

Star Citizen's data has bugs that show up as wrong text: one item pointing at another item's
name key, a contract pointing at the wrong description, a description field holding a title
key. An enhancer that trusts the data writes stats or mission info onto the wrong string.
Known cases today: the Bengal S6 gatling reusing the APAR S4 keys, Hockrow contract P2M4
pointing at the P2M1 description, and `hockrowagency_recoveritem` using its title as its
description.

Smart Citizen (Osiris DevWorks) had the idea of shipping such fixes as data files
(`*.patch.json`). We keep the idea and not the design. Its patches are XPath edits applied
**in place** to an extracted XML cache. That ties them to one extractor's file layout,
changes the cache other code reads (it caused our false "DataCore off-by-one" alarm), has no
link to a game build, and never retires a fix once CIG corrects the data.

## Decision

A patch is a TOML file (`<id>.patch.toml`, `schema = 1`) with two kinds of entry:

- **Data patch**: select one record by short name (or GUID) and set one named field of our
  `GameData` model, e.g. `desc_key`. Applied as an in-memory overlay before generators run.
  Nothing on disk is changed.
- **Loc patch**: change one output string after generators run (`set`, `append`, `prepend`,
  `replace`, `append_from`, `add`). Used when the game still follows the bugged pointer, so the
  player-visible text needs the correction.
  - `append_from` takes a named part of the other key. The default is `generated`: only the
    text our generators added, not CIG's prose.
  - All loc patches read from one snapshot taken before any of them writes, so what an
    entry reads never depends on another patch and there are no cycles.

Guards: a data entry carries `expect` (a loc key). A loc entry carries `expect_sha256` of the
stock value. Patch files never contain CIG's prose.

**Curated names** (2026-11-22). *Fix missing item names* names visible items whose stock
name is missing or a placeholder, and its last rule makes a name from the key
(`KSAR Pistol Energy 01`). A curated name is a loc `set` with `fill_name = true`: it replaces
the value a generator added for a missing key, or sets a placeholder stock line, from the same
snapshot as every other loc entry. Its guard is the stock name being bad: once CIG ships a
real name the entry is `not-needed` and stock wins; a missing key nobody added (the switch is
off) is `no-data`. Only `set`, never `expect_sha256` or `optional`. Without the flag a loc
entry on a key stock lacks stays `missing`, so a typo never adds a key. Overrides still win.
The generators read the active entries' values (`patch::curated_names`) as the first tier of
their name chain, so a curated base names its variants. This is the one place loc patch data
reaches generators: read-only, and only where `merge` applies the same patch set (`apply`,
the app; not `build`).

The engine reports one state per entry and never fails the build:

- `applies`: the guard matches;
- `not-needed`, shown as "CIG fixed it". Defined for every kind of entry: a data field that
  already has the target value; a loc entry tied (`requires`) to a data entry that is not
  needed; a `set`/`replace`/`append`/`prepend` whose result is already in the stock value;
- `target-changed`: it is something else, so the entry is skipped with a warning;
- `nothing-to-add`, `missing`, `out-of-range`, `conflict`;
- `overridden`: a patch later in the order writes the same key and takes it. Not a warning.

**Added text** (2026-12-18). Some strings CIG references were never written: stock has
`notification_party_launch_declined_Title` and `_Prompt` but no `_Desc`, so the game shows
the raw `@notification_party_launch_declined_Desc`. A loc entry `op = "add"` with `value`
writes such a key. The guard is the absence itself, checked against stock with the usual
folding (case, a leading `@` and a flag suffix do not matter, so a stock line `key,P=...`
counts as the key): while stock lacks the key the entry `applies` and the key is added after
the stock lines; once stock has it, with any value or none, the entry is `not-needed`
("CIG added it"), stock wins and nothing warns. So `add` takes no `expect_sha256` (no stock
value to hash), `find`, `from`, `optional` (absence is the point), `fill_name` or `requires`:
each is refused when the file is read, as are an empty value and a key that is not a plain
identifier (letters, digits, `_`, `-`, `.`; no flag suffix). The value follows the rules for
every key we add (`enhance::check::check_added`: one line, the length limit, no variables,
format specifiers, unbalanced EM tags, raw `@key` or placeholder); a value they refuse is
dropped with a warning and nothing is added. This does not change the rule above: a `set` or
any other op on a key stock lacks is still `missing`, so a typo never adds a key; only the
explicit op does. Precedence is the existing one: an `add` sits in the loc-patch layer, above
generators (on a key *Fix missing item names* added, it replaces that value, like a
`fill_name` entry) and below overrides (an override on the added key wins). Two writers of
one key follow the order between tiers: two `add` entries in one tier conflict, a later tier
takes the key. A `fill_name` entry and an `add` on one key are two writers like any other;
the one the order drops is also left out of `curated_names`, so generators never use it.
`add` values never feed the generators. One exception to "not-needed takes the key": an `add`
that is `not-needed` because stock has the key passes it down, so an older patch that edits
the stock text CIG now ships still applies. `add` is text only, so repository patches may use
it (`check_repo_patch` refuses only game data and `fill_name`). Apps before `add` refuse it
as an unknown op, so a repository file that uses it is a `.patch2.toml` with `schema = 2` and
a `min_app` of the first release that reads it.

**Order between tiers** (2026-11-29, [patch repos](../plans/specs/patch-repos.md)). Patches
also come from git repositories, so there is now an order for who writes a key, lowest
first: built-in, the official repo, added repos in list order, own patches. Each loc entry is
evaluated alone, as before; then, per key and from the highest rank down, a rank with two or
more writers gets `conflict` and does not take the key (two entries of one tier still never
pick a winner), a single writer that `applies` or is `not-needed` takes it and every lower
writer is `overridden`, and a single writer in any other state keeps that state and passes
the key down. So a person's own edit always beats a repo, and a patch whose guard no longer
matches does not block an older fix that still does. Disabled and out-of-range patches do not
compete. Patches are named by a qualified id (`<id>`, or `<repo key>/<id>` for a repo patch).

**`revision`** (2026-11-29): an optional whole number, 0 when absent, read in every file. It
means something only for an official-repo copy of a built-in patch: the copy is used in place
of the built-in on a known build inside its range when its `revision` is higher.

**Build range.** `builds` compares the game version taken from `Data.Branch`
(`sc-alpha-4.10.0-hotfix` → 4.10.0) and, for exact builds, `RequestedP4ChangeNum`.
`Data.Version` is never compared: it is numbered per branch (`4.10.200.58746` on LIVE,
`1.0.191.55227` on HOTFIX), and a range on it would switch every patch off on HOTFIX.

Built-in patches are embedded in the binary. Users can add their own in the app data
directory and switch any patch off per channel. The patch-set hash is part of the applied
state, so changing patches marks a channel as needing re-apply.

## Alternatives considered

- **Reuse Smart Citizen's JSON/XPath schema.** Would need an XML cache we do not have and
  carries the problems above.
- **Address fields by DataCore query path.** More general, but exposes StarBreaker's query
  syntax and CIG's struct names in a user-facing file; both change. Named fields of our own
  model are stable and also work if the model is later filled from published data dumps.
- **Hard-code fixes in Rust.** Simple, but every fix needs a release, users cannot add their
  own, and there is no visible list of what was changed and why.
- **GUID as the primary selector.** Exact, but unreadable in review. Record names are
  readable and stable enough; GUID stays available for ambiguous names.
- **A patch for every shared-key case.** The Bengal S6 gatling was first handled by a patch
  that cleared its name and description keys. The namesake rule (the record named after a key
  owns it) already solves it, and clearing the key left the gun nameless in loadout lists.
  Patches are for wrong pointers, not for shared keys. v1 ships the two Hockrow patches.

## Options (schema 2, 2026-11-30)

A patch can have **options**: parts a person switches on and off on their own, under the
patch's switch (`[[options]]` with `id`, `title`, `description`, `default`; an entry names one
with `option`). An entry of an option that is off is `disabled` and writes nothing; an entry
without `option` applies whenever the patch is on. An option's switch is stored in the
profile's existing lists as `<qid>#<option id>`, only while it differs from the default, so the
settings file keeps its shape. The patch set's hash adds the options' states of a patch that
has options, so switching one marks the channel as needing a re-apply; a set without options
keeps its hash.

**Older apps.** The format refuses unknown fields and any schema but its own, so a file with
options is an error to app 1.8.0 and older. Such a file is named `<id>.patch2.toml`: those
apps take only `*.patch.toml` from a repository (and from the own-patch folder), so they never
see it. It also carries `min_app`, read before the rest of the file: an app older than that
skips it with a `needs StarOrg Codex <version> or newer` note (`newer_app`, shown as
information, not as an error), so a later format can use the same rule. One id in both forms
refuses a repository.

Considered: a subfolder for newer files (old apps ignore it too, but the downloader lists and
pins one folder; a second listing is more code in the part that checks sizes and hashes); a
minimum app version in `patch-repo.toml` (old apps refuse an unknown repo schema, so the whole
repository would stop for them); pick-one groups of options (not needed yet: two on/off
options cover the cases at hand).

## Consequences

- The set of patchable fields is a small documented list (loc key references in v1). Adding
  a field is a code change plus a schema note.
- Patches retire themselves visibly, so the built-in list stays short.
- Patch files are plain data: no expressions, no regular expressions, size-limited.
- Each built-in patch gets two tests: `applies` on a fixture with the bug, `not-needed` on a
  fixture without it.
- Patch output goes through the same validation as everything else. A patch that would break
  a rule (tokens, EM tags, format keys) is dropped alone, with a warning.

Spec: [StarOrg Codex v1](../plans/specs/starorg-codex-v1.md), section 4.5.
