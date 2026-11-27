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
    placeholder = sys.modules.pop(__name__)
    try:
        with open(os.path.join(root, "privacy.py"), "rb") as source:
            exec(compile(source.read(), source.name, "exec"), {})
    except Exception as error:
        print("Sandhill: OmicVerse protection not confirmed for this kernel:",
              error, file=sys.stderr)
    try:
        import_module(__name__)
    except ModuleNotFoundError as error:
        if __name__ != "sitecustomize" or error.name != __name__:
            raise
        sys.modules[__name__] = placeholder

_sandhill_start()
