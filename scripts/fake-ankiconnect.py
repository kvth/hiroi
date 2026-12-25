#!/usr/bin/env python3
"""A stand-in for AnkiConnect with a small Japanese deck, for trying Hiroi's Anki
check and marks in the emulator (scripts/emulator.sh fake-anki). Answers deckNames,
findNotes, notesInfo, notesModTime, canAddNotes, addNote and storeMediaFile on
127.0.0.1:8765; canAddNotes (the duplicate check of a card format) after FAKE_ANKI_DELAY
seconds, if set. Notes added are new cards, and written to /tmp/fake-anki-added.json (one
per line) with the names of the media files stored.

Words with notes: 食べる, 届く, 友達, 教える (in HTML) and 使う (with furigana),
all in the deck "Japanese::Core" with the note type Japanese and the fields Word and Meaning. Their cards are
mature (食べる, 友達), learning (届く, 教える) or new (使う), so the default mark
rules give them different colours. The studied ones have FSRS's stability, recall and
difficulty (FSRS below), and 届く and 教える are due, 届く in its learning steps.

Searches: AND, OR and parentheses over deck:, note:, Field:text, Field:*text*, is:new, is:due,
is:learn, is:suspended (none), prop:ivl / prop:lapses / prop:s / prop:r / prop:d comparisons,
each optionally negated with -. Anything else is an invalid search, as Anki would report it.
"""
import json
import operator
import os
import re
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# id: (deck, fields, interval in days (0 = new), lapses)
NOTES = {
    1: ("Japanese::Core", {"Word": "食べる", "Meaning": "to eat"}, 40, 0),
    2: ("Japanese::Core", {"Word": "届く", "Meaning": "to reach"}, 3, 1),
    3: ("Japanese::Core", {"Word": "友達", "Meaning": "friend"}, 90, 0),
    4: ("Japanese::Core", {"Word": "<b>教える</b>", "Meaning": "to teach"}, 7, 9),
    5: ("Japanese::Core", {"Word": "使う[つかう]", "Meaning": "to use"}, 0, 0),
    6: ("Default", {"Front": "設定", "Back": "setting"}, 0, 0),
}

# id: (stability in days, chance of recall now, difficulty 0–1, due, in learning steps)
FSRS = {
    1: (45, 0.95, 0.4, False, False),
    2: (2.5, 0.8, 0.75, True, True),
    3: (120, 0.97, 0.2, False, False),
    4: (8, 0.65, 0.9, True, False),
}

DELAY = float(os.environ.get("FAKE_ANKI_DELAY") or 0)


def model(note):
    return "Basic" if note[0] == "Default" else "Japanese"


def plain(value):
    """A field's text as Anki's duplicate check compares it: without HTML and furigana"""
    return re.sub(r"\[[^\]]*\]", "", re.sub(r"<[^>]*>", "", value)).strip()


COMPARE = {">=": operator.ge, "<=": operator.le, ">": operator.gt, "<": operator.lt, "=": operator.eq, "!=": operator.ne}


class SearchError(Exception):
    pass


def unescape(text):
    return re.sub(r"\\(.)", r"\1", text)


def split(query, separator):
    """Splits at `separator` outside parentheses and quotes."""
    parts, current, depth, quoted, i = [], "", 0, False, 0
    while i < len(query):
        c = query[i]
        if c == "\\":
            current += query[i:i + 2]
            i += 2
            continue
        if c == '"':
            quoted = not quoted
        elif not quoted and c == "(":
            depth += 1
        elif not quoted and c == ")":
            depth -= 1
        if not quoted and depth == 0 and query.startswith(separator, i):
            parts.append(current)
            current = ""
            i += len(separator)
            continue
        current += c
        i += 1
    parts.append(current)
    return [p.strip() for p in parts if p.strip()]


def matches(note, query):
    alternatives = split(query, " OR ")
    if len(alternatives) > 1:
        return any(matches(note, a) for a in alternatives)
    terms = split(query, " ")
    if len(terms) > 1:
        return all(matches(note, t) for t in terms)
    if not terms:
        return True
    term = terms[0]
    if term.startswith("(") and term.endswith(")"):
        return matches(note, term[1:-1])
    negated = term.startswith("-")
    if negated:
        term = term[1:]
    if term.startswith('"') and term.endswith('"'):
        term = term[1:-1]
    return term_matches(note, term) != negated


def term_matches(note, term):
    deck, fields, ivl, lapses = note
    memory = next((FSRS[i] for i, n in NOTES.items() if n is note and i in FSRS), None)
    if term.startswith("deck:"):
        name = unescape(term[5:])
        return deck == name or deck.startswith(name + "::")
    if term.startswith("note:"):
        return model(note) == unescape(term[5:])
    if term == "is:new":
        return ivl == 0
    if term == "is:due":
        return bool(memory and memory[3])
    if term == "is:learn":
        return bool(memory and memory[4])
    if term == "is:suspended":
        return False
    prop = re.fullmatch(r"prop:(ivl|lapses|s|r|d)(>=|<=|!=|>|<|=)(\d+(?:\.\d+)?)", term)
    if prop:
        name = prop.group(1)
        if name in ("ivl", "lapses"):
            value = ivl if name == "ivl" else lapses
        elif memory is None:
            return False
        else:
            value = memory["srd".index(name)]
        return COMPARE[prop.group(2)](value, float(prop.group(3)))
    field = re.fullmatch(r"((?:[^:\\]|\\.)+):\*((?:[^\\]|\\.)*)\*", term)
    if field:
        return unescape(field.group(2)) in fields.get(unescape(field.group(1)), "")
    field = re.fullmatch(r"((?:[^:\\]|\\.)+):((?:[^\\*]|\\.)*)", term)
    if field:
        return unescape(field.group(2)) == fields.get(unescape(field.group(1)))
    raise SearchError(f"Invalid search: {term}")


def find_notes(query):
    return [i for i, note in NOTES.items() if matches(note, query)]


def can_add(new):
    """Whether a new note can be added: not a duplicate of one with the same first field, by its options"""
    first = plain(next(iter(new["fields"].values()), ""))
    options = new.get("options", {})
    if not first:
        return False
    if options.get("allowDuplicate"):
        return True
    scope = options.get("duplicateScopeOptions", {})
    deck = scope.get("deckName") or new["deckName"]
    for note in NOTES.values():
        if not scope.get("checkAllModels") and model(note) != new["modelName"]:
            continue
        if options.get("duplicateScope") == "deck" and not (note[0] == deck or scope.get("checkChildren") and note[0].startswith(deck + "::")):
            continue
        if plain(next(iter(note[1].values()))) == first:
            return False
    return True


def can_add_notes(notes):
    time.sleep(DELAY)
    return [can_add(note) for note in notes]


def notes_info(ids):
    return [
        {"noteId": i, "modelName": model(NOTES[i]), "tags": [], "mod": 1,
         "fields": {name: {"value": value, "order": order} for order, (name, value) in enumerate(NOTES[i][1].items())}}
        for i in ids if i in NOTES
    ]


def add_note(note):
    """A note added: a new card in its deck, kept with the others and written to ADDED"""
    i = max(NOTES) + 1
    NOTES[i] = (note["deckName"], note["fields"], 0, 0)
    with open(ADDED, "a", encoding="utf-8") as out:
        out.write(json.dumps(note, ensure_ascii=False) + "\n")
    return i


def store_media_file(name):
    with open(ADDED, "a", encoding="utf-8") as out:
        out.write(json.dumps({"media": name}, ensure_ascii=False) + "\n")
    return name


ADDED = "/tmp/fake-anki-added.json"


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        request = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        params = request.get("params", {})
        actions = {
            "version": lambda: 6,
            "deckNames": lambda: sorted({note[0] for note in NOTES.values()}),
            "findNotes": lambda: find_notes(params["query"]),
            "notesInfo": lambda: notes_info(params["notes"]),
            "notesModTime": lambda: [{"noteId": i, "mod": 1} for i in params["notes"] if i in NOTES],
            "canAddNotes": lambda: can_add_notes(params["notes"]),
            "addNote": lambda: add_note(params["note"]),
            "storeMediaFile": lambda: store_media_file(params["filename"]),
        }
        action = actions.get(request.get("action"))
        try:
            reply = {"result": action(), "error": None} if action else {"result": None, "error": "unsupported action"}
        except SearchError as e:
            reply = {"result": None, "error": str(e)}
        body = json.dumps(reply, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        print("fake-ankiconnect:", format % args, flush=True)


if __name__ == "__main__":
    ThreadingHTTPServer(("127.0.0.1", 8765), Handler).serve_forever()
