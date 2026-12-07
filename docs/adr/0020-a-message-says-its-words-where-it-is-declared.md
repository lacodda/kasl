# ADR 0020: A message says its words where it is declared

- Status: accepted
- Date: 2026-12-07

## Context

Every line kasl prints for a person goes through one enum, `Message`, so the
wording lives in one module and the compiler checks every parameter. Until
1.27.0 that module was two files: `types.rs` declared the variants and
`display.rs` held one `match` with a text for each of them, 383 arms in a
764-line function.

Measured over the six months before 1.27.1, those were the two most-changed
files in `src` (40 and 42 commits), and all 40 commits that touched
`types.rs` touched `display.rs` too. Adding a message, renaming one or
removing one was always two edits in two 700-800 line files whose sections
had to be kept in the same order by hand. Twelve variants had lost their
last sender without anyone noticing; removing one meant finding it twice.

## Decision

- **The words sit on the variant.** `Message` derives `Display` with
  `derive_more`, and each variant carries its text in a `#[display(...)]`
  attribute directly above it. The format string names the variant's own
  fields (`{key}`, or `{_0}` for a tuple variant), so the compiler still
  checks every placeholder, at the line where the variant is declared.
- **A text that is more than one template is built by a function** in the
  same file, named in the attribute: a list of only the counts that are not
  zero, an undo entry with optional parts. Choosing between a singular and a
  plural, or between two sentences on one field, stays in the attribute as a
  `match` over that field.
- **`display.rs` is gone.** One file, one edit per message.

`derive_more` was chosen over a `macro_rules!` table that would have done the
same without a dependency: rustfmt does not format inside such a table, and a
mistake in one of 383 entries is reported inside the macro instead of at the
entry. The derive is a compile-time dependency only: it brings
`derive_more-impl`, `convert_case`, `unicode-segmentation` and
`unicode-xid`, and builds on the `syn` and `quote` that clap and serde
already bring.

## Consequences

- A new message is one variant with its text above it. A message nobody sends
  any more is two lines to delete.
- The text a person sees did not change. Before the move, a test froze a
  verbatim copy of the old `match` and rendered every one of the 371
  remaining variants through both, with sample values that reach each
  branch - 1,367 samples; CI ran it on the commit that made the move, on
  all three systems, and they agreed byte for byte. The test went in the
  next commit, with nothing left to hold.
- The variant documentation and its words are read together, so a variant
  whose text needs a comment to explain its fields is easy to spot.
