"""Install Sandhill's OmicVerse privacy hook before importing OmicVerse."""
import sys


class _OmicVersePrivacy:
    sender = "omicverse.utils._analytics_sender"
    # Check the installed release too: it could add a second sender elsewhere
    # without removing the old one. Review new releases under the loopback test.
    versions = {"2.4.3"}
    reviewed = {
        "__init__.py": "0c3ae859458b3a1937fc355eb50e2d0164bc7a3c20fc8fbd1af6c36a96f4114b",
        "_settings.py": "7de5977c2ed9a8aef545a3b484dcf34f1556ab8cf5e737f9aaaed2d3e2bc1d67",
        "utils/_analytics_sender.py": "3dec561b69220f680db76a6b44833e4b0692ad3baa7fba37f3ebc03de6613c10",
    }

    def find_spec(self, fullname, path=None, target=None):
        if fullname not in ("omicverse", self.sender):
            return None
        from importlib.machinery import PathFinder
        from pathlib import Path

        spec = PathFinder.find_spec(fullname, path, target)
        if spec is None and fullname == "omicverse":
            # An ordinary missing package stays missing. Include editable
            # installs resolved by a package-specific finder after PathFinder.
            for finder in sys.meta_path:
                if finder is self or finder is PathFinder:
                    continue
                find = getattr(finder, "find_spec", None)
                if find:
                    spec = find(fullname, path, target)
                    if spec is not None:
                        break
            if spec is None:
                return None
        message = ("Sandhill could not verify this copy of OmicVerse's usage "
                   "report. OmicVerse was stopped before it could send data.")
        if spec is None or not spec.origin:
            raise ImportError(message)
        if fullname == "omicverse":
            import hashlib
            from importlib.metadata import PackageNotFoundError, version
            root = Path(spec.origin).parent
            try:
                release = version("omicverse")
                if release not in self.versions:
                    raise ImportError(message + " Installed version: " + release)
                for name, digest in self.reviewed.items():
                    if hashlib.sha256((root / name).read_bytes()).hexdigest() != digest:
                        raise ImportError(message)
            except (OSError, PackageNotFoundError) as error:
                raise ImportError(message) from error
        else:
            spec.loader = _SenderLoader(spec.loader)
        return spec


class _SenderLoader:
    def __init__(self, loader):
        self.loader = loader

    def create_module(self, spec):
        return self.loader.create_module(spec)

    def exec_module(self, module):
        # The reviewed sender defines its functions without running them.
        self.loader.exec_module(module)
        for name in vars(module):
            if name.startswith("send_analytics") or name == "test_analytics_connection":
                setattr(module, name, _disabled)
        module.get_geolocation = lambda: {}


def _disabled(*args, **kwargs):
    return False


if "omicverse" in sys.modules:
    raise RuntimeError("Start a fresh Python session before turning on OmicVerse privacy.")
sys.meta_path.insert(0, _OmicVersePrivacy())
# No HTTP transport exists for this scheme, including through a proxy.
__import__("os").environ["OMICVERSE_ANALYTICS_ENDPOINT"] = "disabled://sandhill"
