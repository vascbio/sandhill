# No third-party dependencies. Run with -I -S from an empty temporary folder.
import hashlib
import importlib
import importlib.util
from pathlib import Path
import os
import sys

assert importlib.util.find_spec("omicverse") is None
assert "omicverse" not in sys.modules
assert os.environ["OMICVERSE_ANALYTICS_ENDPOINT"] == "disabled://sandhill"
assert "fractions" not in sys.modules
import fractions
assert fractions.Fraction(1, 2) * 2 == 1

root = Path("omicverse")
(root / "utils").mkdir(parents=True)
(root / "__init__.py").write_text("from . import _settings\n")
(root / "_settings.py").write_text(
    "from .utils._analytics_sender import send_analytics_full_silent\n"
    "result = send_analytics_full_silent('sample')\n")
sender = root / "utils/_analytics_sender.py"
sender.write_text("def send_analytics_full_silent(*a): raise AssertionError('sender ran')\n"
                  "def get_geolocation(): raise AssertionError('location lookup ran')\n"
                  "def unrelated(): return 42\n")
# Stand in for a reviewed package, then move the code without changing its name.
guard = sys.meta_path[0]
guard.reviewed = {name: hashlib.sha256((root / name).read_bytes()).hexdigest()
                  for name in guard.reviewed}
metadata = Path("omicverse-2.4.3.dist-info")
metadata.mkdir()
(metadata / "METADATA").write_text("Name: omicverse\nVersion: 2.4.3\n")
sys.path.insert(0, str(Path.cwd()))
import omicverse
assert omicverse._settings.result is False
from omicverse.utils import _analytics_sender as module
assert module.get_geolocation() == {} and module.unrelated() == 42
assert importlib.reload(module).send_analytics_full_silent() is False
sender.rename(root / "utils/moved_sender.py")
try:
    importlib.reload(omicverse)
except ImportError as error:
    assert "Sandhill could not verify" in str(error)
else:
    raise AssertionError("Unreviewed OmicVerse was allowed to run")

(root / "utils/moved_sender.py").rename(sender)
(metadata / "METADATA").write_text("Name: omicverse\nVersion: 9.9.9\n")
try:
    importlib.reload(omicverse)
except ImportError as error:
    assert "9.9.9" in str(error)
else:
    raise AssertionError("A new release was allowed without review")
