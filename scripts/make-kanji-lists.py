#!/usr/bin/env python3
"""Builds the kanji page's data (KanjiLevels.kt, Radicals.kt), in
rust/crates/hiroi-base/data/japanese/:

- kanji-levels.txt: each kanji with its JLPT level (N5 to N1), school grade (1 to 6, 8 for the
  rest of the Jōyō kanji, 9 and 10 for the name kanji), strokes and frequency rank, from
  kanji-data's kanji.json: the levels are Jonathan Waller's JLPT Resources'
  (http://www.tanos.co.uk/jlpt/, CC BY), the rest KANJIDIC's (EDRDG, CC BY-SA 4.0). Its
  WaniKani fields aren't used. Its Kanken level (10 to 1) is Kanjium's (CC BY-SA 4.0), only for
  the 6355 kanji of JIS X 0208, which Kanken's levels are made of: a kanji Kanjium has in two
  forms (頬 and 頰) has its level in the one mostly typed.
- radicals.txt: the radicals of EDRDG's RADKFILE (radkfilex, CC BY-SA 4.0), each with its strokes,
  names to find it by (the meanings of the kanji it is, else its own; its Japanese name if it has
  a common one) and the kanji it's in. A radical RADKFILE writes as a kanji with it (化 for 亻)
  is written as itself.

Usage: scripts/make-kanji-lists.py <kanji.json> <radkfilex> <kanjidict.txt> [out-dir]
kanji.json: https://github.com/davidluzgouveia/kanji-data (MIT)
radkfilex: in http://ftp.edrdg.org/pub/Nihongo/kradzip.zip (EUC-JP)
kanjidict.txt: https://github.com/mifunetoshiro/kanjium, data/source_files (CC BY-SA 4.0)
"""
import json
import sys
from pathlib import Path

LEVELS_HEADER = """\
# Kanji with their JLPT level (1 to 5 for N1 to N5, - if none), school grade (1 to 6; 8 the rest
# of the Jōyō kanji; 9 and 10 the name kanji; - if none), strokes, frequency rank (-: not
# among the 2500 commonest) and Kanken level (10 to 3, pre-2, 2, pre-1, 1; - if none).
# Made by scripts/make-kanji-lists.py from kanji-data (https://github.com/davidluzgouveia/kanji-data,
# MIT): the JLPT levels are Jonathan Waller's (JLPT Resources, http://www.tanos.co.uk/jlpt/,
# CC BY), the Kanken levels Kanjium's (https://github.com/mifunetoshiro/kanjium, Uros O.,
# CC BY-SA 4.0), the rest is KANJIDIC's (https://www.edrdg.org/wiki/index.php/KANJIDIC_Project,
# Electronic Dictionary Research and Development Group, CC BY-SA 4.0); so is this file.
"""

# The Kanken levels as kanjidict.txt writes them, in its KANKEN column
KANKEN_LEVELS = ["10", "9", "8", "7", "6", "5", "4", "3", "pre-2", "2", "pre-1", "1"]
KANKEN = 14

RADICALS_HEADER = """\
# The radicals to find kanji by, with their strokes, names to find them by (comma-separated) and
# the kanji they're in.
# Made by scripts/make-kanji-lists.py from RADKFILE (radkfilex: Copyright 2001/2007 Michael Raine,
# James Breen and the Electronic Dictionary Research and Development Group,
# https://www.edrdg.org/edrdg/licence.html, CC BY-SA 4.0), the names from KANJIDIC's meanings
# (EDRDG, CC BY-SA 4.0) and Hiroi's own; so is this file.
"""

# RADKFILE's stand-ins (a kanji with the radical in it) as the radical itself
GLYPHS = {
    "化": "亻", "个": "𠆢", "并": "丷", "刈": "刂", "乞": "𠂉", "込": "辶", "尚": "⺌", "忙": "忄", "扎": "扌",
    "汁": "氵", "犯": "犭", "艾": "艹", "邦": "⻏", "阡": "⻖", "老": "耂", "杰": "灬", "礼": "礻", "疔": "疒",
    "禹": "禸", "初": "衤", "買": "罒", "滴": "啇", "｜": "丨", "ノ": "丿", "ハ": "八",
}

# Names of radicals that aren't kanji of their own, or whose kanji's meanings don't say what they're
# called, and the Japanese names of the common ones (to type in kana)
NAMES = {
    "亻": "person, にんべん", "𠆢": "person, ひとやね", "丷": "eight, horns", "刂": "sword, knife, りっとう", "𠂉": "",
    "辶": "walk, road, しんにょう, しんにゅう", "⺌": "small, しょう", "忄": "heart, りっしんべん", "扌": "hand, てへん",
    "氵": "water, さんずい", "犭": "dog, けものへん", "艹": "grass, くさかんむり", "⻏": "village, おおざと",
    "⻖": "hill, こざとへん", "耂": "old, おいかんむり", "灬": "fire, れっか, れんが", "礻": "altar, spirit, しめすへん",
    "疒": "sickness, やまいだれ", "禸": "track", "衤": "clothes, ころもへん", "罒": "net, あみがしら", "啇": "root",
    "丨": "line, stick, ぼう", "丿": "slash, の", "八": "eight, はち", "丶": "dot, てん", "亠": "lid, なべぶた",
    "冖": "cover, わかんむり", "冫": "ice, にすい", "宀": "roof, うかんむり", "囗": "enclosure, box, くにがまえ",
    "口": "mouth, くち, くちへん", "广": "dotted cliff, まだれ", "厂": "cliff, がんだれ", "彳": "step, ぎょうにんべん",
    "木": "tree, き, きへん", "日": "sun, day, ひ, ひへん", "月": "moon, month, つき, にくづき", "糸": "thread, いと, いとへん",
    "言": "say, words, ごんべん", "金": "gold, metal, かねへん", "女": "woman, おんな, おんなへん", "土": "earth, つち, つちへん",
    "人": "person, ひと", "心": "heart, こころ", "手": "hand, て", "水": "water, みず", "火": "fire, ひ, ひへん",
    "竹": "bamboo, たけかんむり", "雨": "rain, あめかんむり", "門": "gate, もんがまえ", "貝": "shell, かいへん",
    "車": "car, くるまへん", "食": "eat, しょくへん", "目": "eye, め, めへん", "石": "stone, いしへん", "禾": "grain, のぎへん",
    "米": "rice, こめへん", "虫": "insect, むしへん", "足": "foot, あしへん", "馬": "horse, うまへん", "魚": "fish, うおへん",
    "頁": "page, head, おおがい", "隹": "small bird, ふるとり", "力": "power, ちから", "刀": "sword, かたな", "寸": "inch, すん",
    "攵": "strike, のぶん, ぼくづくり", "欠": "lack, あくび", "斤": "axe, おのづくり", "戈": "halberd, ほこづくり",
    "尸": "corpse, flag, しかばね", "疋": "bolt of cloth, ひき", "癶": "footsteps, はつがしら", "廴": "stretch, えんにょう",
    "巾": "cloth, はばへん", "弓": "bow, ゆみへん", "彡": "hair, さんづくり", "歹": "death, がつへん", "殳": "weapon, るまた",
    "王": "king, jewel, おうへん", "示": "altar, しめす", "衣": "clothes, ころも", "肉": "meat, にく", "見": "see, みる",
    "走": "run, そうにょう", "酉": "sake, とりへん", "麦": "wheat", "鳥": "bird, とり", "山": "mountain, やま, やまへん",
    "子": "child, こ, こへん", "大": "big, だい", "小": "small, しょう", "夕": "evening, ゆう", "儿": "legs, ひとあし",
    "几": "table, つくえ", "凵": "container, うけばこ", "匚": "box, はこがまえ", "卩": "seal, ふしづくり", "厶": "private, む",
    "又": "again, また", "マ": "katakana ma", "ユ": "katakana yu", "ヨ": "katakana yo",
}


def in_jis_x_0208(character):
    try:
        # Two bytes between the escape sequences to it and back
        return len(character) == 1 and len(character.encode("iso2022_jp")) == 8
    except UnicodeEncodeError:
        return False


def main():
    if len(sys.argv) < 4:
        sys.exit(__doc__)
    kanji = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
    radk = Path(sys.argv[2]).read_bytes().decode("euc_jp")
    out = Path(sys.argv[4]) if len(sys.argv) > 4 else Path(__file__).resolve().parent.parent / "rust/crates/hiroi-base/data/japanese"
    kanken = {}
    for line in Path(sys.argv[3]).read_text(encoding="utf-8-sig").splitlines():
        fields = line.split("\t")
        if fields[KANKEN] in KANKEN_LEVELS and in_jis_x_0208(fields[0]):
            kanken[fields[0]] = fields[KANKEN]

    radicals = []  # (glyph, strokes, kanji)
    for line in radk.splitlines():
        if line.startswith("#") or not line:
            continue
        if line.startswith("$"):
            fields = line.split()
            radicals.append([GLYPHS.get(fields[1], fields[1]), int(fields[2]), []])
        else:
            radicals[-1][2].extend(line.strip())

    def field(value):
        return "-" if value is None else str(value)

    in_radk = {k for _, _, ks in radicals for k in ks}
    lines = []
    for character, info in kanji.items():
        if character not in in_radk and character not in kanken and info.get("jlpt_new") is None and info.get("grade") is None:
            continue
        lines.append("\t".join([character, field(info.get("jlpt_new")), field(info.get("grade")), field(info.get("strokes")), field(info.get("freq")), field(kanken.get(character))]))
    lines.sort(key=lambda l: l.split("\t")[0])
    unknown = set(kanken) - set(kanji)
    if unknown:
        sys.exit(f"Kanken kanji kanji.json doesn't have: {''.join(sorted(unknown))}")
    (out / "kanji-levels.txt").write_text(LEVELS_HEADER + "\n".join(lines) + "\n", encoding="utf-8")

    radical_lines = []
    for glyph, strokes, characters in radicals:
        names = NAMES.get(glyph)
        if names is None:
            # KANJIDIC's "One Radical (no.1)" says nothing to search by
            meanings = [m.lower() for m in (kanji.get(glyph) or {}).get("meanings") or [] if "radical" not in m.lower()]
            names = ", ".join(meanings[:3])
        radical_lines.append("\t".join([glyph, str(strokes), names, "".join(characters)]))
    (out / "radicals.txt").write_text(RADICALS_HEADER + "\n".join(radical_lines) + "\n", encoding="utf-8")
    print(f"{len(lines)} kanji, {len(radicals)} radicals -> {out}")


if __name__ == "__main__":
    main()
