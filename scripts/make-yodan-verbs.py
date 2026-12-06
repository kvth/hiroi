#!/usr/bin/env python3
"""Builds core/src/main/resources/io/github/kvth/hiroi/japanese/yodan-verbs.txt: the
archaic yodan verbs ending in る (JMdict's "v4r": おじゃる, 恐る, 漁る read すなどる), whose
forms lookups take back to them as godan る verbs' (Deinflector.kt), as JL does.

Usage: scripts/make-yodan-verbs.py <jitendex-yomitan.zip> [out.txt]
Jitendex: https://jitendex.org (JMdict's data, CC BY-SA 4.0)

Jitendex gives these verbs no Yomitan rules, so Yomitan's own rules never reach them; only
their definitions' part-of-speech tags say what they are. Every spelling and reading of an
entry with "v4r" in any sense is listed, with the reading Jitendex gives (none for a word
in kana).
"""
import json
import sys
import zipfile
from pathlib import Path

HEADER = """\
# Archaic yodan verbs ending in る (JMdict's "v4r"): written, then its reading if it has kanji.
# Made by scripts/make-yodan-verbs.py from Jitendex (https://jitendex.org), which is JMdict
# (https://www.edrdg.org/jmdict/j_jmdict.html, Electronic Dictionary Research and Development
# Group), CC BY-SA 4.0; so is this file.
"""


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    out_path = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent.parent / "core/src/main/resources/io/github/kvth/hiroi/japanese/yodan-verbs.txt"
    verbs = set()
    with zipfile.ZipFile(sys.argv[1]) as z:
        for name in z.namelist():
            if not name.startswith("term_bank_"):
                continue
            for row in json.loads(z.read(name)):
                written, reading = row[0], row[1]
                if written.endswith("る") and '"code": "v4r"' in json.dumps(row[5], ensure_ascii=False):
                    verbs.add((written, "" if reading == written else reading))
    lines = ["\t".join(v).rstrip("\t") for v in sorted(verbs, key=lambda v: (v[1] or v[0], v[0]))]
    out_path.write_text(HEADER + "\n".join(lines) + "\n", encoding="utf-8")
    print(f"{len(verbs)} verbs -> {out_path}")


if __name__ == "__main__":
    main()
