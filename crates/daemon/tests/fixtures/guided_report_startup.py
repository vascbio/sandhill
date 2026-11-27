"""Allow Jupyter's loopback and check the Guide and Quarto Python startups."""
import os
import sys

audit_file = os.environ["SANDHILL_QUARTO_TEST_AUDIT"]


def log(event):
    with open(audit_file, "a") as stream:
        print(event, file=stream)


protected = any(getattr(finder, "_sandhill_omicverse_privacy", False) for finder in sys.meta_path)
if "ipykernel_launcher" in sys.orig_argv:
    log("kernel protected" if protected else "privacy block missing at kernel startup")
elif any(arg.endswith("/jupyter.py") for arg in sys.orig_argv):
    log("Quarto protected" if protected else "privacy block missing at Quarto startup")


def local_only(event, args):
    if event == "import" and args[0] == "omicverse" and not protected:
        log("unprotected OmicVerse import")
        raise RuntimeError("OmicVerse needs the Sandhill privacy block in this test")
    if event in ("socket.getaddrinfo", "socket.gethostbyname", "socket.gethostbyaddr"):
        address = args[0]
    elif event in ("socket.connect", "socket.sendto"):
        if not isinstance(args[1], tuple):
            return
        address = args[1][0]
    else:
        return
    if address not in (None, "localhost", "127.0.0.1", "::1"):
        log("network attempt: " + event + " " + repr(address))
        raise OSError("Only Jupyter loopback is allowed for this report test")


sys.addaudithook(local_only)
