# No third-party dependencies. Run with -I -S from an empty temporary folder.
import hashlib
import importlib
import importlib.util
from pathlib import Path
import os
import sys

assert importlib.util.find_spec("omicverse") is None
assert sys.meta_path[0].review(None) == "not_installed"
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
assert guard.review(omicverse.__spec__) == "reviewed"
assert omicverse._settings.result is False
from omicverse.utils import _analytics_sender as module
assert module.get_geolocation() == {} and module.unrelated() == 42
assert importlib.reload(module).send_analytics_full_silent() is False
from contextlib import redirect_stderr
from io import StringIO
errors = StringIO()
with redirect_stderr(errors):
    (metadata / "METADATA").write_text("Name: omicverse\nVersion: 9.9.9\n")
    importlib.reload(omicverse)
    assert guard.review(omicverse.__spec__) == "not_reviewed"
    assert importlib.reload(module).send_analytics_full_silent() is False
    assert module.get_geolocation() == {} and module.unrelated() == 42
    # Reviewed version number with a changed file must also be reported.
    (metadata / "METADATA").write_text("Name: omicverse\nVersion: 2.4.3\n")
    sender.write_text(sender.read_text() + "# changed\n")
    assert guard.review(omicverse.__spec__) == "not_reviewed"
    sender.rename(root / "utils/moved_sender.py")
    del sys.modules[guard.sender]
    importlib.reload(omicverse)
    missing = importlib.import_module(guard.sender)
    assert missing.get_geolocation() == {}
    assert missing.send_analytics_full_silent("example") is False
assert errors.getvalue().count("cannot promise") == 1, errors.getvalue()
