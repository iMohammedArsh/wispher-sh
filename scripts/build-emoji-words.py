#!/usr/bin/env python3
"""Build the keyboard's word -> emoji list from Unicode's own data.

    scripts/build-emoji-words.py <folder>

The folder holds emoji-test.txt (unicode.org/Public/emoji/15.1/) and annotations.json
(unicode-org/cldr-json, cldr-annotations-full/annotations/en). Writes
mobile/android/app/src/main/assets/emoji/words.txt, one "word<TAB>emoji emoji" a line.
The hand-written feelings.txt next to it is ranked first by the keyboard.
"""

import json
import re
import sys
from pathlib import Path

MOST = 6
# Words that are in a sentence about an emoji more often than they ask for one.
STOP = set(
    "a all an and any are as at be but by can do for from has have he her his i in is it its me my no not of on one "
    "or our out send she so some that the their them they this to up us use we what when which who with you your "
    "add get got make more new old other same very".split()
)


def main():
    source = Path(sys.argv[1])
    keywords = json.loads((source / "annotations.json").read_text("utf-8"))["annotations"]["annotations"]
    bare = lambda e: e.replace("\ufe0f", "")

    found = {}  # word -> [(rank, order, emoji)]

    def add(word, rank, order, emoji):
        word = word.lower().replace("\u2019", "'").strip()
        if len(word) < 2 or word in STOP or "\t" in word:
            return
        found.setdefault(word, []).append((rank, order, emoji))

    order = 0
    for line in (source / "emoji-test.txt").read_text("utf-8").splitlines():
        match = re.match(r"([0-9A-F ]+?)\s*; fully-qualified\s*# (\S+) E[\d.]+ (.+)$", line)
        if not match:
            continue
        emoji, name = match.group(2), match.group(3)
        if "skin tone" in name:
            continue
        order += 1
        if name.startswith("flag: "):
            add(name[6:], 0, order, emoji)
            continue
        entry = keywords.get(bare(emoji)) or keywords.get(emoji) or {}
        plain = name.lower().split(":")[0]
        add(plain, 0, order, emoji)
        for part in re.findall(r"[\w'-]+", plain):
            add(part, 1, order, emoji)
        for keyword in entry.get("default", []):
            add(keyword, 2, order, emoji)

    lines = []
    for word in sorted(found):
        picked = []
        for _, _, emoji in sorted(found[word]):
            if emoji not in picked:
                picked.append(emoji)
        lines.append(word + "\t" + " ".join(picked[:MOST]))

    out = Path(__file__).resolve().parent.parent / "mobile/android/app/src/main/assets/emoji/words.txt"
    out.write_text("\n".join(lines) + "\n", "utf-8")
    print(f"{len(lines)} words, {out.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
