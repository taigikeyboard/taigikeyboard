"""Generate the offline mobile candidate index from Emoji and text symbols.

After make -C emoji build, run python3 tools/mobile-symbols/index.py.
Only curated Taigi keywords participate. Never infer readings from Mandarin
tags. The small fallback list is checked against the project's existing
dictionary. All other matches require exact candidate text and reading.
"""
import csv
import json
import re
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ALIASES = """好 ho ho
頂面 tingbin tengbin
歡喜 huannhi hoannhi
啥物 siannmih siannmih
掣一趒 tshuahtsittio chhoahchittio
多謝 tosia tosia
電話 tianue tianoe
日頭 jitthau jitthau
月娘 guehniu goehniu
落雨 lohhoo lohhoo
目睭 baktsiu bakchiu
王梨 onglai onglai
弓蕉 kintsio kinchio
鳥鼠 niautshi niauchhi
跤踏車 khatahtshia khatahchhia
笑 tshio chhio
笑咍咍 tshiohaihai chhiohaihai
笑微微 tshiobibi chhiobibi
微微仔笑 bibiatshio bibiachhio
好笑 hotshio hochhio
拜託 paithok paithok
可憐 kholian kholian
感動 kamtong kamtong
白目 pehbak pehbak
古意 kooi kooi
天使 thinnsai thinnsai
無奈 bonai bonai
厲害 lihai lihai
歹勢 phainnse phainnse
愛心 aisim aisim
心 sim sim
愛 ai ai
讚 tsan chan"""


def generate():
    data = json.loads((ROOT / "emoji/dist/emoji.json").read_text(encoding="utf-8"))
    words = defaultdict(list)
    for category in data["categories"]:
        for emoji in category["emoji"]:
            for word in emoji["keywordsByLocale"]["taigi"]:
                if re.fullmatch(r"[㐀-鿿𠀀-𲎯]+", word) and emoji["base"] not in words[word]:
                    words[word].append(emoji["base"])
    # Preserve the initial demonstration's ordering where several glyphs match.
    priority = {
        "歡喜": ["🎉", "✨", "😄"],
        "頂面": ["🔝", "⬆️"],
        "笑": ["😂", "🤣", "😆", "😄"],
        "好笑": ["🤣", "😂"],
        "感動": ["🥹"],
        "拜託": ["🥺", "🙏"],
        "愛心": ["❤️", "🩷", "🤍", "💕"],
        "無奈": ["🙄"],
        "天使": ["😇"],
    }
    for word, order in priority.items():
        words[word].sort(key=lambda s: order.index(s) if s in order else len(order))
    # Keep the upstream Emoji catalog independent of plain text symbols.
    shortcuts = {}
    for row in Path(__file__).with_name("symbols.txt").read_text(encoding="utf-8").splitlines():
        if not row or row.startswith("#"):
            continue
        word, codes, *symbols = row.split()
        if not symbols or word in shortcuts or len(symbols) != len(set(symbols)):
            raise ValueError(row)
        if not re.fullmatch("[a-z]+(/[a-z]+)?", codes):
            raise ValueError(codes)
        parts = codes.split("/")
        shortcuts[word] = (parts[0], parts[-1])
        words[word] = list(dict.fromkeys(symbols + words[word]))
        if len(words[word]) > 8:
            raise ValueError(f"Too many suggestions for {word}")
    lines = [["word", word, *values[:8]] for word, values in sorted(words.items())]
    source = ROOT / "dictionary/sources/official/kautian/data/kautian.csv"
    with source.open(encoding="utf-8", newline="") as stream:
        readings = {(r["hanzi"], r["tl_notone"], r["poj_notone"]) for r in csv.DictReader(stream)}
    aliases = []
    for row in ALIASES.splitlines():
        word, tl, poj = row.split()
        if word not in words or (word, tl, poj) not in readings:
            raise ValueError(row)
        aliases.append((word, tl, poj))
    # The merged app lexicon is used only to validate hand-authored inputs.
    remaining = {(word, *codes) for word, codes in shortcuts.items()}
    with (ROOT / "dictionary/output/dictionary.csv").open(encoding="utf-8", newline="") as stream:
        for row in csv.DictReader(stream):
            remaining.discard((row["hanzi"], row["tl_notone"], row["poj_notone"]))
    if remaining:
        raise ValueError(sorted(remaining))
    for word, (tl, poj) in shortcuts.items():
        # Short homophones (e.g. si) should not trigger on unrelated text.
        if len(word) == 1 and word != "箭":
            continue
        aliases.append((word, tl, poj))
    for word, tl, poj in dict.fromkeys(aliases):
        if tl == poj:
            lines.append(["common", tl, word])
        else:
            lines.extend([["tl", tl, word], ["poj", poj, word]])
    return "".join("\t".join(fields) + "\n" for fields in lines)


if __name__ == "__main__":
    (ROOT / "engine/composing/src/mobile_symbols.tsv").write_bytes(generate().encode())
