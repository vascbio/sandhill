# Sandhill places this at sitecustomize.py and omicverse/__init__.py on a
# private PYTHONPATH. The second entry catches imports from early .pth files.
def _sandhill_start():
    import os
    import sys
    from importlib import import_module

    root = os.path.dirname(__file__)
    if __name__ == "omicverse":
        root = os.path.dirname(root)
    sys.path.remove(root)
    # The kernel has the hook in memory. Restore the original search path
    # for programs the user starts from it, including multiprocessing workers.
    path = os.environ.get("PYTHONPATH", "").split(os.pathsep, 1)
    if path[0] == root:
        if len(path) == 1:
            del os.environ["PYTHONPATH"]
        else:
            os.environ["PYTHONPATH"] = path[1]
    placeholder = sys.modules.pop(__name__)
    try:
        with open(os.path.join(root, "privacy.py"), "rb") as source:
            exec(compile(source.read(), source.name, "exec"), {})
    except Exception as error:
        # site normally ignores startup errors. Never continue unprotected.
        raise SystemExit("Sandhill could not install OmicVerse privacy: " + str(error))
    try:
        import_module(__name__)
    except ModuleNotFoundError as error:
        if __name__ != "sitecustomize" or error.name != __name__:
            raise
        sys.modules[__name__] = placeholder

_sandhill_start()
