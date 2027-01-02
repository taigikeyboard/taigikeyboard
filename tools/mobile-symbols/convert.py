"""Convert a rights-cleared GoodTaigi workbook into mobile_symbols.tsv.

Run: python3 tools/mobile-symbols/convert.py input.xlsx output.tsv review.tsv
The workbook and the review file stay outside the source tree.
"""
import collections
import csv
import sys
import xml.etree.ElementTree as ET
from zipfile import ZipFile


def sheet(book, index, strings):
    root = ET.fromstring(book.read(f"xl/worksheets/sheet{index}.xml"))
    for row in root.iterfind(".//{*}row"):
        if int(row.get("r")) <= 5:
            continue
        values = collections.defaultdict(str)
        for cell in row.findall("{*}c"):
            value = cell.findtext("{*}v") or ""
            if cell.get("t") == "s":
                value = strings[int(value)]
            elif cell.get("t") == "inlineStr":
                value = "".join(cell.itertext())
            values[cell.get("r")[0]] = value
        if values["B"]:
            yield values


def convert(source, output, review):
    with ZipFile(source) as book:
        strings = ["".join(item.itertext()) for item in ET.fromstring(book.read("xl/sharedStrings.xml"))]
        words, entries, reverse, readings, aliases, notes, checks = [
            list(sheet(book, n, strings)) for n in range(1, 8)
        ]
    by_word = {r["B"]: list(dict.fromkeys(r[k] for k in "CDEFGHIJKL" if r[k]))[:8] for r in words}
    inverse = {r["B"]: r["D"].split("、") for r in reverse}
    kept = collections.defaultdict(list)
    for row in entries:
        if row["F"] == "保留":
            kept[row["B"]].append((int(row["E"]), row["C"]))
    approved = set()
    for row in readings:
        if row["G"] == "辭典詞目或異讀":
            for mode, col in [("tl", "E"), ("poj", "F")]:
                approved.add((row["B"], mode, row[col]))
    lines = []
    for word, rows in sorted(kept.items()):
        symbols = [value for _, value in sorted(rows)]
        if symbols != by_word[word] or any(word not in inverse[s] for s in symbols):
            raise ValueError(f"Cross-check failed for {word}")
        lines.append(["word", word, *symbols])
    for row in aliases:
        word, code, mode = (row[k] for k in "BCD")
        modes = ["tl","poj"] if mode == "common" else [mode]
        if word in kept and all((word, m, code) in approved for m in modes):
            lines.append([mode, code, word])
    with open(output, "w", encoding="utf-8", newline="") as out:
        for fields in lines:
            if any(not v or any(c in v for c in "\t\r\n") for v in fields):
                raise ValueError(fields)
            print(*fields, sep="\t", file=out)
    with open(review, "w", encoding="utf-8", newline="") as out:
        writer = csv.writer(out, delimiter="\t")
        for row in checks:
            if row["G"] not in ("辭典詞目或異讀", "例句音節相符"):
                writer.writerow([row[k] for k in "BCDEFGH"])
    print(len(entries),collections.Counter(r["F"] for r in entries))
    print(len(checks),collections.Counter(r["G"] for r in checks))
    print("words",len(kept),"aliases",len(lines)-len(kept),"of",len(aliases))


if __name__ == "__main__":
    convert(*sys.argv[1:])
