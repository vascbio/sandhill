"""Install Sandhill's OmicVerse privacy hook before importing OmicVerse."""
import os
import sys


class _OmicVersePrivacy:
    _sandhill_omicverse_privacy = True
    sender = "omicverse.utils._analytics_sender"
    versions = {"2.4.3"}
    reviewed = {
        "__init__.py": "0c3ae859458b3a1937fc355eb50e2d0164bc7a3c20fc8fbd1af6c36a96f4114b",
        "_settings.py": "7de5977c2ed9a8aef545a3b484dcf34f1556ab8cf5e737f9aaaed2d3e2bc1d67",
        "utils/_analytics_sender.py": "3dec561b69220f680db76a6b44833e4b0692ad3baa7fba37f3ebc03de6613c10",
    }
    warned = False

    def review(self, spec):
        import hashlib
        from pathlib import Path
        try:
            from importlib.metadata import version
            if spec is None:
                # An editable distribution may need a startup file to resolve.
                from importlib.metadata import PackageNotFoundError
                try:
                    version("omicverse")
                except PackageNotFoundError:
                    return "not_installed"
                return "not_reviewed"
            if spec.origin and version("omicverse") in self.versions:
                root = Path(spec.origin).parent
                if all(hashlib.sha256((root / name).read_bytes()).hexdigest() == digest
                       for name, digest in self.reviewed.items()):
                    return "reviewed"
        except Exception:
            # Unreadable or unfamiliar metadata is no reason to stop an import.
            pass
        return "not_reviewed"

    def warn_once(self):
        if not self.warned:
            self.warned = True
            print("Sandhill blocked the OmicVerse usage report as it knows it. "
                  "This copy of OmicVerse has not been reviewed, so Sandhill "
                  "cannot promise that nothing is sent.", file=sys.stderr)

    def find_spec(self, fullname, path=None, target=None):
        if fullname not in ("omicverse", self.sender):
            return None
        from importlib.machinery import ModuleSpec
        # Preserve the environment's normal import order, including editable installs.
        for finder in sys.meta_path:
            find = getattr(finder, "find_spec", None)
            if finder is not self and find:
                spec = find(fullname, path, target)
                if spec is not None:
                    break
        else:
            spec = None
        if fullname == "omicverse":
            if spec is not None and self.review(spec) != "reviewed":
                self.warn_once()
        elif spec is None or spec.loader is None:
            self.warn_once()
            spec = ModuleSpec(fullname, _SenderLoader(None))
        else:
            spec.loader = _SenderLoader(spec.loader)
        return spec


def _disabled(*args, **kwargs):
    return False


class _SenderLoader:
    def __init__(self, loader):
        self.loader = loader

    def create_module(self, spec):
        if self.loader:
            return self.loader.create_module(spec)

    def exec_module(self, module):
        if self.loader:
            self.loader.exec_module(module)
            for name in vars(module):
                if name.startswith("send_analytics") or name == "test_analytics_connection":
                    setattr(module, name, _disabled)
        else:
            def missing(name):
                if name.startswith("send_analytics") or name == "test_analytics_connection":
                    return _disabled
                raise AttributeError(name)
            module.__getattr__ = missing
        module.get_geolocation = lambda: {}


# Remove only Sandhill's startup directory. The hook stays in this interpreter;
# programs launched from the kernel keep the user's original module search path.
root = os.environ.pop("SANDHILL_OMICVERSE_HOOK_DIR", None)
if root:
    if root in sys.path:
        sys.path.remove(root)
    path = os.environ.get("PYTHONPATH", "").split(os.pathsep, 1)
    if path[0] == root:
        if len(path) == 1:
            del os.environ["PYTHONPATH"]
        else:
            os.environ["PYTHONPATH"] = path[1]
guard = next((finder for finder in sys.meta_path
              if getattr(finder, "_sandhill_omicverse_privacy", False)), None)
if guard is None:
    guard = _OmicVersePrivacy()
    sys.meta_path.insert(0, guard)
os.environ["OMICVERSE_ANALYTICS_ENDPOINT"] = "disabled://sandhill"
