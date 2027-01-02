# Mobile text symbols

Run `make -C emoji build` and `python3 tools/mobile-symbols/index.py` from
the repository root. Run `git diff --exit-code -- engine/composing/src/mobile_symbols.tsv`
to check reproducibility after committing.

The independently authored text palette in `symbols.txt` is separate from
the shared Emoji catalog. Each row contains a word, an untoned TL input
(or TL/POJ if distinct), then whitespace-separated candidates. Keep pairs
and Unicode variation selectors inside the same token. A pair is inserted as
one literal candidate. The mobile keyboards place the caret inside a recognized pair after a final pick.
An immediate Backspace removes both marks only if the host still reports an
empty pair with no selection. Repeated dashes and ellipses remain literal.

Generation validates the typed keys against existing app readings, with
no new dictionary entries. Exact word matches work with existing alternate
readings. For fallback use multi-character terms, e.g. 箭頭, 括號 or 大寫.
Avoid ambiguous single-character shortcuts. At most eight suggestions can be
shown per lookup, including Emoji. Keep the original workbook converter
separate: do not run it against the shipped index.
