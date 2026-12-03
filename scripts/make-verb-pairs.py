#!/usr/bin/env python3
"""Builds core/src/main/resources/io/github/kvth/hiroi/japanese/verb-pairs.txt: the
intransitive and transitive verbs that go together (上がる and 上げる, 開く and 開ける,
壊れる and 壊す), for the results' "Conjugations" (VerbPairs.kt).

Usage: scripts/make-verb-pairs.py <jitendex-yomitan.zip> [out.txt]
Jitendex: https://jitendex.org (JMdict's data, CC BY-SA 4.0)

JMdict has no links between such verbs, but says whether each sense of a verb is
transitive or intransitive. A pair is two verbs written with the same kanji, read
the same up to their okurigana, the first sense of one intransitive and of the
other transitive, whose okurigana differ as Japanese verb pairs do: a + る / e + る
(上がる, 上げる), u / e + る (開く, 開ける), e + る / u (焼ける, 焼く), i + る / o + す
(落ちる, 落とす), e + る / a + す (溶ける, 溶かす), u / a + す (乾く, 乾かす), i + る / a + す
(生きる, 生かす), a + る / u (塞がる, 塞ぐ), the first kana of each in the same row of
the kana table; or る / す (通る, 通す), れる / す (壊れる, 壊す), える / やす (冷える, 冷やす),
える / す (消える, 消す), る / せる (乗る, 乗せる), える / る (見える, 見る). Left out: a
form JMdict has as a word of its own that is another verb's potential (頂ける: "to be
able to receive"; 眠れる, with the intransitive 眠る in the dictionary) or passive
(飲まれる, with 飲む). Pairs whose kanji is read differently in each (出る, 出す) are
added from a list ([EXTRA]), each if both verbs are in the dictionary with the
transitivity it says.
"""
import json
import re
import sys
import zipfile
from collections import defaultdict
from pathlib import Path

HEADER = """\
# Intransitive and transitive verbs that go together: intransitive, its reading, transitive, its
# reading, then "common" if both are (Jitendex's priority forms).
# Made by scripts/make-verb-pairs.py from Jitendex (https://jitendex.org), which is JMdict
# (https://www.edrdg.org/jmdict/j_jmdict.html, Electronic Dictionary Research and Development
# Group), CC BY-SA 4.0; so is this file.
"""

ROWS = ["あいうえお", "かきくけこ", "がぎぐげご", "さしすせそ", "ざじずぜぞ", "たちつてと", "だぢづでど", "なにぬねの",
        "はひふへほ", "ばびぶべぼ", "ぱぴぷぺぽ", "まみむめも", "らりるれろ", "やいゆえよ"]
# Each kana's row (by its first kana) and vowel; わ goes with あ's row (伝わる, 伝える)
KANA = {}
for row in ROWS:
    for vowel, kana in zip("aiueo", row):
        KANA.setdefault(kana, (row[0], vowel))
KANA["わ"] = ("あ", "a")

# How the okurigana of an intransitive and a transitive verb differ: the first kana of each in one row
SHAPES = {("aる", "eる"), ("u", "eる"), ("eる", "u"), ("iる", "oす"), ("eる", "aす"), ("u", "aす"), ("iる", "aす"), ("aる", "u")}
LITERAL = {("る", "す"), ("れる", "す"), ("える", "やす"), ("える", "す"), ("る", "せる"), ("える", "る")}

# Pairs whose kanji is read differently in each, which the okurigana don't find
EXTRA = [
    ("出る", "でる", "出す", "だす"), ("入る", "はいる", "入れる", "いれる"), ("消える", "きえる", "消す", "けす"),
    ("聞こえる", "きこえる", "聞く", "きく"), ("無くなる", "なくなる", "無くす", "なくす"), ("亡くなる", "なくなる", "亡くす", "なくす"),
    ("寝る", "ねる", "寝かす", "ねかす"), ("寝る", "ねる", "寝かせる", "ねかせる"),
]


def verbs(zip_path):
    """(written, reading) of each verb with transitivity -> ("vt" or "vi" by its first sense, common, first gloss)"""
    out = {}
    with zipfile.ZipFile(zip_path) as z:
        for name in z.namelist():
            if not name.startswith("term_bank_"):
                continue
            for row in json.loads(z.read(name)):
                written, reading, tags, rules = row[0], row[1], row[2], row[3]
                if not set(rules.split()) & {"v1", "v5"}:
                    continue
                text = json.dumps(row[5], ensure_ascii=False)
                transitive = text.find('"title": "transitive verb"')
                intransitive = text.find('"title": "intransitive verb"')
                if transitive < 0 and intransitive < 0:
                    continue
                kind = "vt" if intransitive < 0 or 0 <= transitive < intransitive else "vi"
                glosses = re.findall(r'"content": "glossary"\}, "content": (?:\[\{"tag": "li", "content": )?"([^"]+)"', text)
                common = "★" in tags or "priority" in tags
                old = out.get((written, reading))
                out[(written, reading)] = (kind, common or (old is not None and old[1]), glosses[0] if glosses else "")
    return out


def split(written, reading):
    """written's kanji part, that part's reading, and its okurigana; None if it doesn't end in hiragana after kanji"""
    m = re.match(r"^(.*[^぀-ゟ])([぀-ゟ]+)$", written)
    if not m or not reading.endswith(m.group(2)):
        return None
    return m.group(1), reading[: -len(m.group(2))], m.group(2)


def fits(intransitive, transitive):
    """Whether two okurigana differ as an intransitive and a transitive verb's do"""
    same = 0
    while same < min(len(intransitive), len(transitive)) - 1 and intransitive[same] == transitive[same]:
        same += 1
    for k in range(same, -1, -1):
        a, b = intransitive[k:], transitive[k:]
        if (a, b) in LITERAL:
            return True
        if a and b and a[0] in KANA and b[0] in KANA and KANA[a[0]][0] == KANA[b[0]][0]:
            if (KANA[a[0]][1] + a[1:], KANA[b[0]][1] + b[1:]) in SHAPES:
                return True
    return False


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    out_path = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent.parent / "core/src/main/resources/io/github/kvth/hiroi/japanese/verb-pairs.txt"
    all_verbs = verbs(sys.argv[1])
    groups = defaultdict(list)
    for (written, reading), (kind, common, gloss) in all_verbs.items():
        parts = split(written, reading)
        if parts:
            groups[parts[:2]].append((written, reading, parts[2], kind, common, gloss))

    def passive_or_potential(verb, stem, stem_reading):
        written, reading, okurigana, _, _, gloss = verb
        if gloss.startswith("to be able") or gloss.startswith("can "):
            return True
        # 眠れる: the intransitive 眠る's potential (焼ける's 焼く is transitive)
        if len(okurigana) >= 2 and okurigana.endswith("る") and okurigana[-2] in KANA and KANA[okurigana[-2]][1] == "e":
            row = next(r for r in ROWS if r[0] == KANA[okurigana[-2]][0])
            plain = okurigana[:-2] + row[2]
            if all_verbs.get((stem + plain, stem_reading + plain), ("",))[0] == "vi":
                return True
        # 飲まれる: 飲む's passive
        if len(okurigana) >= 3 and okurigana.endswith("れる") and okurigana[-3] in KANA and KANA[okurigana[-3]][1] == "a":
            row = next(r for r in ROWS if r[0] == KANA[okurigana[-3]][0])
            plain = okurigana[:-3] + row[2]
            return (stem + plain, stem_reading + plain) in all_verbs
        return False

    pairs = set()
    for (stem, stem_reading), group in groups.items():
        for a in group:
            for b in group:
                if a[3] != "vi" or b[3] != "vt" or a[2] == b[2] or not fits(a[2], b[2]):
                    continue
                if passive_or_potential(a, stem, stem_reading):
                    continue
                pairs.add((a[0], a[1], b[0], b[1], a[4] and b[4]))
    for intransitive, intransitive_reading, transitive, transitive_reading in EXTRA:
        a, b = all_verbs.get((intransitive, intransitive_reading)), all_verbs.get((transitive, transitive_reading))
        if a and b and a[0] == "vi" and b[0] == "vt":
            pairs.add((intransitive, intransitive_reading, transitive, transitive_reading, a[1] and b[1]))
    lines = ["\t".join(p[:4] + (("common",) if p[4] else ())) for p in sorted(pairs, key=lambda p: (p[1], p[0], p[3], p[2]))]
    out_path.write_text(HEADER + "\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(pairs)} pairs ({sum(1 for p in pairs if p[4])} common) -> {out_path}")


if __name__ == "__main__":
    main()
