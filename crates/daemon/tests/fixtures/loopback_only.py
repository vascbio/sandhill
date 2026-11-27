# Install before loading third-party packages in OmicVerse tests. Even if a
# future sender bypasses requests, refuse external DNS and socket connections.
import sys

_external_attempts = []
def _local_network_only(event, args):
    if event in ("socket.getaddrinfo", "socket.gethostbyname", "socket.gethostbyaddr"):
        address = args[0]
    elif event in ("socket.connect", "socket.sendto"):
        if not isinstance(args[1], tuple):  # Unix-domain socket
            return
        address = args[1][0]
    else:
        return
    if address not in (None, "localhost", "127.0.0.1", "::1"):
        _external_attempts.append(event)
        raise OSError("Only loopback is allowed in this test")

sys.addaudithook(_local_network_only)
