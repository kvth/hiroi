#!/usr/bin/env python3
"""Builds rust/crates/hiroi-base/data/japanese/kanji-strokes.txt: each kanji's
strokes in the order they're written, where their numbers go, and what it's built from as a tree
(働: 亻 and 動, 動: 重 and 力…, each part with the strokes it has), for the kanji cards' stroke
order and decomposition tree.

It also builds stroke-forms.txt next to it, for writing practice and handwriting by strokes: the
other forms KanjiVG has of the kanji (05f8c-Kaisho.svg: written by hand, as in 楷書; -Hyougai,
-Jinmei, -Insatsu: the shapes of other official lists; -VtLst, -HzFst…: the same strokes in
another order that's in use), and the kana, each only its strokes.

Usage: scripts/make-kanji-strokes.py <kanjivg-all.zip | its kanji directory> [out.txt [forms.txt]]
KanjiVG: https://github.com/KanjiVG/kanjivg/releases (kanjivg-<date>-all.zip, which has the other
forms; -main.zip has only the main ones), by Ulrich Apel and contributors, CC BY-SA 3.0.

Kept: the kanji (and radicals) KanjiVG has, not its kana or Latin letters. A part is a group of
strokes KanjiVG names (kvg:element); groups without a name give their parts to the one they're
in. A part KanjiVG splits in pieces (kvg:part: 重's 千 is 丿 and 一 above 里 and the 丨 through
it) is one part, where its first piece is. A part that's a form of another kanji (亻 of 人,
kvg:original) is looked up as that one. A part with one part that has the same strokes (乘's 禾,
which is only its 丿) is one part, named as the one that's whole (not kvg:partial), else as the
smaller; the kanji itself keeps its name. A part phones' fonts may not have (outside Unicode's
first plane and every Japanese character set: 𠂊) has no text, only the kanji to look it up as,
and Hiroi draws its strokes instead; so does one KanjiVG names with something else than a
character (CDP-8BD0, ⿱日隹), which has neither. The coordinates are rounded to tenths, in KanjiVG's 109 × 109
box.
"""
import re
import sys
import zipfile
from pathlib import Path
from xml.etree import ElementTree as ET

HEADER = """\
# Each kanji's strokes in the order they're written, and what it's built from as a tree.
# Fields: the kanji; its tree, each part as "part[=kanji it's a form of]:strokes(its parts, …)"
# with its strokes numbered from 1 ("3-8.10" is 3 to 8 and 10), a part fonts may not have as
# "=kanji" (no text), one that isn't a character as nothing; the strokes' SVG paths
# (separated by "|"); where each stroke's number goes ("x,y", separated by spaces), all in a
# 109 × 109 box.
# Made by scripts/make-kanji-strokes.py from KanjiVG (https://kanjivg.tagaini.net):
# Copyright (C) 2009-2011 Ulrich Apel and the KanjiVG contributors, CC BY-SA 3.0
# (https://creativecommons.org/licenses/by-sa/3.0/). Changed: the paths rounded, the groups
# turned into the tree above. This file is under the same licence.
"""

FORMS_HEADER = """\
# Each character's other forms, and the kana: its strokes in the order they're written.
# Fields: the character; the form, as KanjiVG names its file (Kaisho, VtLst…; empty for a kana's
# only form); the strokes' SVG paths (separated by "|"), in a 109 × 109 box. A kanji's main form is
# in kanji-strokes.txt.
# Made by scripts/make-kanji-strokes.py from KanjiVG (https://kanjivg.tagaini.net):
# Copyright (C) 2009-2011 Ulrich Apel and the KanjiVG contributors, CC BY-SA 3.0
# (https://creativecommons.org/licenses/by-sa/3.0/). Changed: the paths rounded. This file is
# under the same licence.
"""

SVG = "{http://www.w3.org/2000/svg}"
KVG = "{http://kanjivg.tagaini.net}"
NUMBER = re.compile(r"-?\d*\.?\d+(?:e-?\d+)?")
MATRIX = re.compile(r"matrix\(1 0 0 1 ([-\d.]+) ([-\d.]+)\)")


def kanji(c):
    """Whether [c] is a kanji or a radical (not kana, punctuation or a Latin letter)"""
    o = ord(c)
    return 0x2E80 <= o <= 0x2FDF or 0x3400 <= o <= 0x9FFF or 0xF900 <= o <= 0xFAFF or o >= 0x20000


def kana(c):
    """Whether [c] is a hiragana or katakana (ゔ, ゎ, ヵ, ヶ and ー among them)"""
    return 0x3041 <= ord(c) <= 0x30FF


def number(text):
    """[text], a number, in tenths, as short as it goes: 0.25 → .3, -1.0 → -1"""
    value = round(float(text), 1)
    s = f"{value:.1f}".rstrip("0").rstrip(".")
    if s in ("-0", ""):
        s = "0"
    return s.replace("0.", ".", 1) if s.startswith(("0.", "-0.")) else s


def path(d):
    """An SVG path with its numbers rounded; the separators between them only where they're needed"""
    out = []
    previous = ""
    for token in re.findall(r"[A-Za-z]|-?\d*\.?\d+(?:e-?\d+)?", d):
        if token[0].isalpha():
            out.append(token)
        else:
            token = number(token)
            # A minus sign separates two numbers; so does a point when the one before has its own
            if previous and not previous[0].isalpha() and not token.startswith("-") and not (token.startswith(".") and "." in previous):
                out.append(",")
            out.append(token)
        previous = token
    return "".join(out)


def displayable(c):
    """Whether phones' Japanese fonts have [c]: in Unicode's first plane, or in a Japanese character set"""
    if ord(c) <= 0xFFFF:
        return True
    try:
        c.encode("euc_jis_2004")
        return True
    except UnicodeEncodeError:
        return False


class Part:
    def __init__(self, element, original, partial=False, strokes=None):
        self.element = element
        self.original = original
        self.partial = partial
        self.strokes = strokes if strokes is not None else []
        self.children = []
        self.parent = None
        self.key = None

    def add(self, child):
        child.parent = self
        self.children.append(child)

    def all_strokes(self):
        out = set(self.strokes)
        for c in self.children:
            out |= c.all_strokes()
        return out


def tree(group, stroke_index, into, pieces):
    """Adds what [group] (an SVG g) holds to [into]: its strokes, and its named groups as parts"""
    for child in group:
        if child.tag == SVG + "path":
            into.strokes.append(stroke_index[child.get("id")])
        elif child.tag == SVG + "g":
            element = child.get(KVG + "element")
            if not element:
                tree(child, stroke_index, into, pieces)
                continue
            part = Part(element, child.get(KVG + "original"), child.get(KVG + "partial") == "true")
            if child.get(KVG + "part"):
                part.key = (element, child.get(KVG + "number"))
                pieces.append(part)
            into.add(part)
            tree(child, stroke_index, part, pieces)


def join_pieces(pieces):
    """A part split in pieces becomes one, where its first piece is (in the order they're written)"""
    first = {}
    for piece in pieces:
        if piece.key not in first:
            first[piece.key] = piece
            continue
        whole = first[piece.key]
        piece.parent.children.remove(piece)
        whole.strokes += piece.strokes
        for c in piece.children:
            whole.add(c)
    # A part's pieces each had their own pieces (千's 十): those are joined above too, but
    # can now sit side by side under the part; parts that are left with nothing go
    def prune(part):
        part.children = [c for c in part.children if c.all_strokes()]
        for c in part.children:
            prune(c)
    return prune


def collapse(part, root=True):
    """Joins each part with its only part where they have the same strokes ([part] keeps its name if it's [root])"""
    while len(part.children) == 1 and part.children[0].all_strokes() == part.all_strokes():
        child = part.children[0]
        if not root and not (child.partial and not part.partial):
            part.element, part.original, part.partial = child.element, child.original, child.partial
        part.strokes += child.strokes
        part.children = []
        for c in child.children:
            part.add(c)
    for c in part.children:
        collapse(c, False)


def ranges(strokes):
    """1-based stroke numbers as ranges: 3-8.10"""
    out = []
    numbers = sorted(strokes)
    i = 0
    while i < len(numbers):
        j = i
        while j + 1 < len(numbers) and numbers[j + 1] == numbers[j] + 1:
            j += 1
        out.append(str(numbers[i] + 1) if i == j else f"{numbers[i] + 1}-{numbers[j] + 1}")
        i = j + 1
    return ".".join(out)


def write(part):
    # A name that isn't a character (CDP-8BD0, ⿱日隹) has no text, and no kanji to look up
    single = len(part.element) == 1
    s = part.element if single and displayable(part.element) else ""
    kanji = part.original or (part.element if single else "")
    if kanji and kanji != s:
        s += "=" + kanji
    s += ":" + ranges(part.all_strokes())
    if part.children:
        s += "(" + ",".join(write(c) for c in part.children) + ")"
    return s


def top_group(root):
    """The group of an SVG's strokes, and the character KanjiVG says it is"""
    groups = {g.get("id", ""): g for g in root.iter(SVG + "g")}
    paths_group = next(g for i, g in groups.items() if i.startswith("kvg:StrokePaths_"))
    top = next(g for g in paths_group if g.tag == SVG + "g")
    return groups, top, top.get(KVG + "element")


def form(text, character):
    """[character]'s strokes, as stroke-forms.txt has them, from one KanjiVG SVG of it"""
    _, top, _ = top_group(ET.fromstring(text))
    return "|".join(path(p.get("d")) for p in top.iter(SVG + "path"))


def parse(text):
    """The kanji, its line, from one KanjiVG SVG; None for one that's not a kanji"""
    root = ET.fromstring(text)
    groups, top, character = top_group(root)
    if not character or len(character) != 1 or not kanji(character):
        return None, None
    strokes = [p for p in top.iter(SVG + "path")]
    stroke_index = {p.get("id"): i for i, p in enumerate(strokes)}
    whole = Part(character, None)
    pieces = []
    tree(top, stroke_index, whole, pieces)
    join_pieces(pieces)(whole)
    collapse(whole)
    numbers_group = next((g for i, g in groups.items() if i.startswith("kvg:StrokeNumbers_")), None)
    numbers = []
    for t in (numbers_group if numbers_group is not None else []):
        m = MATRIX.search(t.get("transform", ""))
        numbers.append(f"{number(m.group(1))},{number(m.group(2))}" if m else "")
    if len(numbers) != len(strokes):
        numbers = [""] * len(strokes)
    line = "\t".join([character, write(whole), "|".join(path(p.get("d")) for p in strokes), " ".join(numbers)])
    return character, line


def files(source):
    """The SVGs of KanjiVG's main release, as (name, text): the zip's, or a directory's"""
    if source.is_dir():
        for f in sorted(source.rglob("*.svg")):
            yield f.name, f.read_text(encoding="utf-8")
    else:
        with zipfile.ZipFile(source) as z:
            for name in sorted(z.namelist()):
                if name.endswith(".svg"):
                    yield Path(name).name, z.read(name).decode("utf-8")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    source = Path(sys.argv[1])
    out = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent.parent / "rust/crates/hiroi-base/data/japanese/kanji-strokes.txt"
    forms_out = Path(sys.argv[3]) if len(sys.argv) > 3 else out.with_name("stroke-forms.txt")

    lines = {}
    # The kana, and the other forms, by character: (form, strokes)
    forms = {}
    for name, text in files(source):
        stem = Path(name).stem
        code, _, variant = stem.partition("-")
        try:
            character = chr(int(code, 16))
        except ValueError:
            continue
        if kana(character):
            forms.setdefault(character, []).append((variant, form(text, character)))
            continue
        if variant:
            if kanji(character):
                forms.setdefault(character, []).append((variant, form(text, character)))
            continue
        character, line = parse(text)
        if character:
            lines[character] = line
    body = "\n".join(lines[c] for c in sorted(lines))
    out.write_text(HEADER + body + "\n", encoding="utf-8")
    print(f"{out}: {len(lines)} kanji, {out.stat().st_size // 1024} KB")
    # Only the other forms of kanji kept above, and those that differ from the main one
    main_strokes = {c: line.split("\t")[2] for c, line in lines.items()}
    rows = []
    for c in sorted(forms):
        if not kana(c) and c not in lines:
            continue
        seen = {main_strokes.get(c)}
        for variant, strokes in sorted(forms[c], key=lambda f: (f[0] != "", f[0])):
            if strokes and strokes not in seen:
                seen.add(strokes)
                rows.append(f"{c}\t{variant}\t{strokes}")
    forms_out.write_text(FORMS_HEADER + "\n".join(rows) + "\n", encoding="utf-8")
    print(f"{forms_out}: {len(rows)} forms of {len({r.split(chr(9))[0] for r in rows})} characters, {forms_out.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
