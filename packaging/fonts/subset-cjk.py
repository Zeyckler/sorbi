#!/usr/bin/env python3
"""Cuts Noto Sans CJK down to the characters Sorbi's Chinese and Japanese translations use.

The full fonts hold tens of thousands of characters (20 MB); the interface needs a few hundred.
Run it again after changing locales/zh.json or locales/ja.json:

    python3 packaging/fonts/subset-cjk.py NotoSansCJK-Regular.ttc NotoSansCJK-Bold.ttc

The .ttc collections come with most Linux distributions (fonts-noto-cjk) and from
https://github.com/notofonts/noto-cjk. It uses HarfBuzz's subsetter (libharfbuzz-subset).
"""
import ctypes
import ctypes.util
import json
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
# (face in the Noto Sans CJK collections, translation that uses it)
FACES = {"SC": (2, "zh"), "JP": (0, "ja")}
# punctuation a translation may add later, so it does not show as boxes, and the names in the
# language menu (Lang::name in src/i18n.rs)
EXTRA = "…、。，．：；！？「」『』（）［］〜ー・％" + "中文简体日本語"

hb = ctypes.CDLL(ctypes.util.find_library("harfbuzz") or "libharfbuzz.so.0")
hbs = ctypes.CDLL(ctypes.util.find_library("harfbuzz-subset") or "libharfbuzz-subset.so.0")
P = ctypes.c_void_p
hb.hb_blob_create_from_file.restype = P
hb.hb_blob_create_from_file.argtypes = [ctypes.c_char_p]
hb.hb_face_create.restype = P
hb.hb_face_create.argtypes = [P, ctypes.c_uint]
hb.hb_set_add.argtypes = [P, ctypes.c_uint32]
hb.hb_face_reference_blob.restype = P
hb.hb_face_reference_blob.argtypes = [P]
hb.hb_blob_get_data.restype = ctypes.c_void_p
hb.hb_blob_get_data.argtypes = [P, ctypes.POINTER(ctypes.c_uint)]
for name in ("hb_blob_destroy", "hb_face_destroy"):
    getattr(hb, name).argtypes = [P]
hbs.hb_subset_input_create_or_fail.restype = P
hbs.hb_subset_input_unicode_set.restype = P
hbs.hb_subset_input_unicode_set.argtypes = [P]
hbs.hb_subset_input_destroy.argtypes = [P]
hbs.hb_subset_or_fail.restype = P
hbs.hb_subset_or_fail.argtypes = [P, P]


def subset(collection, index, chars, out):
    blob = hb.hb_blob_create_from_file(str(collection).encode())
    face = hb.hb_face_create(blob, index)
    plan = hbs.hb_subset_input_create_or_fail()
    codepoints = hbs.hb_subset_input_unicode_set(plan)
    for c in chars:
        hb.hb_set_add(codepoints, ord(c))
    cut = hbs.hb_subset_or_fail(face, plan)
    if not cut:
        sys.exit(f"could not cut {collection}")
    data = hb.hb_face_reference_blob(cut)
    size = ctypes.c_uint()
    out.write_bytes(ctypes.string_at(hb.hb_blob_get_data(data, ctypes.byref(size)), size.value))
    for obj, destroy in ((data, hb.hb_blob_destroy), (cut, hb.hb_face_destroy), (face, hb.hb_face_destroy), (blob, hb.hb_blob_destroy)):
        destroy(obj)
    hbs.hb_subset_input_destroy(plan)


def main():
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    weights = {"Regular": pathlib.Path(sys.argv[1]), "Bold": pathlib.Path(sys.argv[2])}
    for script, (index, code) in FACES.items():
        texts = json.loads((ROOT / "locales" / f"{code}.json").read_text(encoding="utf-8")).values()
        chars = sorted({c for text in texts for c in text if ord(c) > 0x7F} | set(EXTRA))
        for weight, collection in weights.items():
            out = ROOT / "assets" / "fonts" / f"NotoSans{script}-{weight}.otf"
            subset(collection, index, chars, out)
            print(f"{out.relative_to(ROOT)}: {len(chars)} characters, {out.stat().st_size // 1024} KB")


main()
