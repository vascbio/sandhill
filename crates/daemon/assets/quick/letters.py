"""The fonts for letters that a figure's own font lacks, as a Chinese name's.

They are the computer's, as in stats.R's sandhill_font but for Hiragino Sans GB:
it has no regular weight, and matplotlib would say so under every figure.
Matplotlib looks for each letter in its list of fonts one by one, so that plain
English stays in the first of them as before.
"""

LETTERED = ("Arial Unicode MS", "Heiti SC", "Hiragino Sans", "Apple SD Gothic Neo",
            "Noto Sans CJK SC", "Noto Sans CJK JP", "Noto Sans CJK KR", "Noto Sans SC", "Source Han Sans SC", "Source Han Sans CN",
            "WenQuanYi Micro Hei", "WenQuanYi Zen Hei", "Droid Sans Fallback", "AR PL UMing CN", "IPAGothic", "NanumGothic", "Unifont")


def lettered_fonts():
    """Those of them on this computer."""
    from matplotlib import font_manager

    here = {font.name for font in font_manager.fontManager.ttflist}
    return [name for name in LETTERED if name in here]


def font_file(family):
    """The file of a font on this computer, else none."""
    from matplotlib import font_manager

    try:
        # In a list: a name by itself is read as a pattern, "sans-serif" too.
        return font_manager.findfont(font_manager.FontProperties(family=[family]), fallback_to_default=False)
    except ValueError:
        return None


def letters_lacking(words, families):
    """The letters of `words` that none of the fonts `families` has."""
    import unicodedata
    from matplotlib import font_manager

    # Not those that show nothing: spaces, joiners, marks for a picture's look.
    left = [letter for letter in dict.fromkeys("".join(words)) if unicodedata.category(letter)[0] in "LNPS"]
    for family in families:
        if not left:
            break
        if file := font_file(family):
            font = font_manager.get_font(file)
            left = [letter for letter in left if not font.get_char_index(ord(letter))]
    return left


def no_font_for(letters):
    """The sentence for a figure whose fonts lack `letters`: the first five by name."""
    named = letters[:5] + ([f"{len(letters) - 5} other letters"] if len(letters) > 5 else [])
    said = named[0] if len(named) == 1 else f"{', '.join(named[:-1])} and {named[-1]}"
    return f"Python finds no font for {said} on this computer: the figure has an empty box for each."
