#!/usr/bin/env python3
"""Word lists for the Android keyboard's suggestions in languages other than English.

Source: FrequencyWords (github.com/hermitdave/FrequencyWords), counted from film
and TV subtitles, CC BY-SA 4.0. Each list keeps the commonest words written in the
alphabet of the language's own keys, as `word count` lines.

    python3 -I scripts/build-word-lists.py <empty download folder>
"""
import pathlib
import re
import sys
import unicodedata
import urllib.request

REPO = pathlib.Path(__file__).resolve().parent.parent
APP = REPO / "mobile/android/app/src/main"
OUT = APP / "assets/words/lang"
SOURCE = "https://raw.githubusercontent.com/hermitdave/FrequencyWords/master/content/2018"
# Left out: English has its own, fuller list; Thai is written without spaces between
# words and Korean, Japanese and Chinese have no keys, so words can't be followed.
LANGUAGES = """af ar bg bn br bs ca cs da de el es et eu fa fi fr gl he hi hr hu hy id is it
ka kk lt lv mk ml ms nl no pl pt ro ru si sk sl sq sr sv ta te tl tr uk ur vi""".split()
MOST = 30_000


def scripts_of():
    """Which alphabets each language's keys are written in, from the app's own layouts."""
    kotlin = (APP / "java/com/wusla/hams/ime/Layout.kt").read_text()
    own = dict(re.findall(r'"([a-z]{2,3})" to "([a-z]+)"', kotlin))

    def scripts(code):
        layout = (APP / "assets/layouts" / f"{own.get(code, 'qwerty')}.txt").read_text()
        line = next(line for line in layout.splitlines() if line.startswith("script "))
        return [name.replace("_", " ") for name in line.split()[1:]]

    return scripts


def fits(word, scripts):
    letters = 0
    for c in word:
        if c in "'‌‍":
            continue
        kind = unicodedata.category(c)[0]
        if kind not in "LM":
            return False
        if kind == "L":
            name = unicodedata.name(c, "")
            if not any(name.startswith(script) for script in scripts):
                return False
            letters += 1
    return letters > 0 and len(word) <= 30 and word[0] != "'"


def main():
    cache = pathlib.Path(sys.argv[1])
    cache.mkdir(parents=True, exist_ok=True)
    OUT.mkdir(parents=True, exist_ok=True)
    scripts = scripts_of()
    for code in LANGUAGES:
        raw = cache / f"{code}.txt"
        if not raw.exists():
            for name in (f"{code}_50k.txt", f"{code}_full.txt"):
                try:
                    with urllib.request.urlopen(f"{SOURCE}/{code}/{name}", timeout=60) as reply:
                        raw.write_bytes(reply.read(8_000_000))
                    break
                except OSError as problem:
                    print(code, name, problem)
        if not raw.exists():
            continue
        lines, seen = [], set()
        for line in raw.read_text(encoding="utf-8", errors="replace").splitlines():
            word, _, count = line.partition(" ")
            word = unicodedata.normalize("NFC", word)
            # A word seen only once or twice is as likely a slip as a word.
            if not count.strip().isdigit() or int(count) < 3 or word in seen or not fits(word, scripts(code)):
                continue
            seen.add(word)
            lines.append(f"{word} {int(count)}")
            if len(lines) == MOST:
                break
        (OUT / f"{code}.txt").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(code, len(lines))


if __name__ == "__main__":
    main()
