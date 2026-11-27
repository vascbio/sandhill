def version_compatibility(version, tested):
    """Classify a release above or below the Guide's 2.4.0 floor."""
    import re

    if version is None:
        return "missing"
    if version == tested:
        return "tested"
    match = re.fullmatch(r"v?(?:(\d+)!)?(\d+(?:\.\d+)*)(.*)", version.lower())
    if not match:
        return "unchecked"
    epoch, digits, suffix = match.groups()
    parts = tuple(map(int, digits.split(".")))
    release = (parts + (0, 0))[:3]
    if int(epoch or 0) == 0:
        pre = re.match(r"[._-]?(?:a|b|c|rc|alpha|beta|pre|preview|dev)", suffix)
        if release < (2, 4, 0) or (release == (2, 4, 0) and pre):
            return "too_old"
    return "untested"
