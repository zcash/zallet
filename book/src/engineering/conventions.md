# Conventions

This page states the rules that every page of the engineering guide follows.
It is written for authors and reviewers.

This page uses requirement key words according to
[BCP 14](references.md#bcp-14).

## Audience and scope

The reader is an experienced engineer who knows the Zcash protocol,
cryptography, transparent transactions, wallets, Rust, SQL and JSON-RPC, and
who knows nothing about Zallet.

- A page states only facts about Zallet, and about the zcashd wallet where the
  two are compared: what the code does and where, which options it takes, which
  constants it sets, how it fails, what an operator or client observes, and
  where it departs from a specification.
- A page MUST NOT explain a concept that is defined outside Zallet. It uses the
  standard name, without a definition.
- Where a statement depends on an external rule, the page MUST link the
  first-hand source at that point and MUST NOT restate the rule.
  [Protocol references](protocol-references.md) maps topics to sources.
- A fact is stated on one page. Other pages link to it.

## Baseline

Every statement about code uses the
[pinned Zallet, zcashd and dependency revisions](references.md#revisions).

Code is the authority. Comments, book pages and changelogs are leads. Where a
comment and the code disagree, the page describes the code and MAY note the
disagreement.

## Page template

A page under `architecture/` or `zcashd-gap/` MUST have this
structure.

```text
# Title

Status: Draft | Reviewed | Verified. Baseline: Zallet 6017537 (v0.1.0-beta.5 plus 4 commits).

(lead)                 (optional)
## (body sections)
## Open questions      (optional)
## References
```

- **Lead.** The evidence limits of the page and links to the operator pages.
  It does not summarize the page or list its sections.
- **References.** Links to entries in [References](references.md).

Status values:

| Status | Meaning |
|---|---|
| Draft | Written from the code. Not independently checked. |
| Reviewed | A second reviewer re-derived the principal claims and every diagram edge from the code, and an adversarial pass was applied. |
| Verified | Reviewed, and the mechanical checks and the rendering check pass. |

## Style

The guide follows the style of [Zcash Improvement Proposals](references.md#zip-0).

- Sentences are short and declarative, in the present tense.
- The second person is not used.
- A statement of what the code does uses a plain verb: "`WalletSync::spawn`
  starts four tasks".
- A BCP 14 key word is used only for a real requirement with a named subject.
  A page that uses one MUST cite [BCP 14](references.md#bcp-14).
- A build configuration, feature, network or
  activation height is stated
  wherever it changes the answer.
- A claim about intent names its source. Where intent is not known, the page
  describes the observed design and says that the rationale is not recorded.
- A behaviour is described as observed only if a test that asserts it is
  cited. Otherwise the description is derived from source.

## Glossary

- The [glossary](glossary.md) holds only terms that Zallet or the zcashd wallet
  coins, or uses in a sense of its own. Its entries are in alphabetical order.
- A page MUST link such a term to its entry at the first use on that page. An
  identifier inside a code span is not a term.
- One spelling is used for each term.
- The following have no entry and are expanded at the first use on a page:
  ZeWIF, UIVK, USK, DFVK, PQ, FDLDF, NSM, IBD, BDB, ZIT and ADR. Other acronyms
  are not expanded.

Entry format:

```text
### Term

Aliases: synonyms and other spellings, where there are any.

Definition, in three sentences at most.

Source: citation outside Zallet, where there is one.

In Zallet: path and symbol, where there is one.
```

## Links

- Links between pages of the book are relative.
- Every page is listed in `SUMMARY.md`.
- Every page links to at least one other engineering page and is linked from
  at least one.

## Citations

A citation names the symbol and its line at the pinned revision.

| Source | Link text | Link target |
|---|---|---|
| Zallet | `` `zallet-core/src/components/sync.rs` § `WalletSync::spawn` `` | `https://github.com/zcash/zallet/blob/<baseline commit>/<path>#L<line>` |
| Dependency | `` `zcash_client_backend 0.26.0` `src/data_api.rs` § `WalletWrite::put_blocks` `` | `https://docs.rs/crate/<crate>/<version>/source/<path>#L<line>` |
| `zcashd` | `` `zcashd` `src/wallet/rpcwallet.cpp` § `z_sendmany` `` | `https://github.com/zcash/zcash/blob/<baseline commit>/<path>#L<line>` |
| ZIP | Number, section title, and the status if it is not Final | `https://zips.z.cash/zip-<number>#<section>` |
| Protocol specification | Section title and its label in `protocol.tex` | `https://zips.z.cash/protocol/protocol.pdf#<label>` |
| Issue | Repository and number, with the state and the date it was read | The issue |

The fragment is copied from the published ZIP section, as in
[ZIP 219](https://zips.z.cash/zip-0219#consensusrules) (Draft) and
[ZIP 317](https://zips.z.cash/zip-0317#fee-calculation).

Everything after the section sign (§) in the link text is a symbol that MUST
occur at the cited location.

## Diagrams

Diagrams are [PlantUML](references.md#plantuml) sources under `diagrams/`,
rendered to SVG. Both files are committed. A page embeds the SVG with
alternative text and follows it with a caption.

### Diagram notations

| Question | Notation |
|---|---|
| Who uses the system, and what is outside it | C4 model, system context |
| Which processes and stores exist | C4 container diagram; UML deployment diagram |
| What are the parts and their interfaces | UML component diagram |
| What are the types and their relations | UML class diagram; a Rust trait is shown as «interface» |
| What happens, in order, between parts | UML sequence diagram |
| What states can one thing be in | UML state machine diagram |
| What is the algorithm or the decision | UML activity diagram |
| What is stored | Entity-relationship diagram, information-engineering notation |
| Why was it built this way | [Architecture decision record](adr/README.md) |

UML diagrams follow [UML 2.5.1](references.md#uml). The architecture pages
follow the section structure of arc42.

### Diagram rules

- A diagram shows the structure or behaviour of Zallet or of the zcashd wallet,
  not a protocol or general concept.
- A diagram answers one question. A diagram with more than about fifteen
  elements is split.
- An element name is the exact identifier in the code: `WalletSync`,
  `ChainView`, `ext_zallet_keystore_mnemonics`.
- An edge is labelled with the call, trait, protocol or key that it
  represents. An edge with no call behind it MUST NOT be drawn.
- A state transition carries its guard. A group of database writes that share
  a transaction is enclosed in a group that says so.
- A cardinality is shown only for a relation that was verified in the schema.
- Every source includes `book/engineering-tools/style.puml`.
- The caption says what the diagram shows and what it omits.
- File names are `<page-id>-<subject>.puml`, for example
  `a6-sync-status.puml`.

Colour is used for three meanings only: the accent marks the element the
diagram is about, grey marks elements outside Zallet, and blue marks
persistent stores.

## Checks

`book/engineering-tools/check.py` enforces the link, glossary, citation,
template and diagram rules. `book/engineering-tools/render-diagrams.sh --check`
confirms that every committed SVG matches its source. Both MUST pass before a
page moves to Verified.

To move the guide to a later Zallet commit, run
`check.py --drift <commit>`. It lists the cited files that changed. The pages
that cite them return to Draft until they are reviewed again.
