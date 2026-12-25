# taigitv — 公視台語新詞辭庫

Coverage-of-neologisms supplement (~2.1k rows, source bit 1), scraped
from the 公視台語台 site as JSON. The capture is
`data/raw/taigitv.json`; `SOURCES.md` records its time.

Pipeline skips the sheet-based stages (input is already per-headword
JSON). Flow: `extract → cleanup → frequency → poj → numtone → notone →
abbrev → source → variants`.

See `../../../docs/SOURCES.md` for provenance and licence.
