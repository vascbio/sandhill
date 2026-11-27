# Used by R and Python and the Guide, in a separate python -I -B -S.
# Inspect metadata and source files without importing OmicVerse or running
# .pth commands, sitecustomize, usercustomize, or a kernel launcher.
import json
from importlib.machinery import PathFinder
from importlib import metadata  # Load the standard library before adding package paths.
import hashlib
from pathlib import Path
import site

use_site, user_site, extra, names, tested = json.loads(sys.argv[1])
def read_path_file(sitedir, name, known):
    # Plain path entries can point at another installation. Executable entries
    # (including editable-install finders) belong to the user's actual session.
    try:
        for line in (Path(sitedir) / name).read_text().splitlines():
            if line.strip() and not line.startswith(("#", "import ", "import\t")):
                folder = str((Path(sitedir) / line.rstrip()).resolve())
                if folder not in known and os.path.isdir(folder):
                    sys.path.append(folder)
                    known.add(folder)
    except (OSError, UnicodeError):
        pass
    return known

if use_site:
    site.ENABLE_USER_SITE = user_site
    site.addpackage = read_path_file
    site.execsitecustomize = lambda: None
    site.execusercustomize = lambda: None
    site.main()
sys.path[:0] = extra
spec = PathFinder.find_spec("omicverse")
packages = {}
for name in names:
    try:
        packages[name] = metadata.version(name)
    except metadata.PackageNotFoundError:
        pass
print(json.dumps({
    "prefix": sys.prefix,
    "python_version": ".".join(map(str, sys.version_info[:3])),
    "privacy": guard.review(spec),
    "compatibility": version_compatibility(packages.get("omicverse"), tested),
    "packages": packages,
}))
