# Run unchanged in plain Python and a daemon kernel. Only labels reach the
# listener; discard query strings so the test does not record machine details.
from http.server import BaseHTTPRequestHandler, HTTPServer
from threading import Thread
from unittest.mock import patch
from urllib.parse import urlsplit
import json
import os
import requests

received = []
class Listener(BaseHTTPRequestHandler):
    def do_GET(self):
        received.append(self.path)
        self.send_response(200)
        self.end_headers()
        self.wfile.write(b'{"status":"success", "city":"test"}')

    def log_message(self, *args):
        pass

with HTTPServer(("127.0.0.1", 0), Listener) as listener:
    local = "http://127.0.0.1:%d" % listener.server_port
    send = requests.Session.send
    def redirect(session, request, **kwargs):
        url = urlsplit(request.url)
        if url.hostname == "ip-api.com" and url.path == "/json/":
            label = "/location"
        elif url.hostname == "127.0.0.1" and url.path == "/report":
            label = "/report"
        else:
            label = "/unexpected"
        request.url = local + label
        kwargs.update(proxies={}, timeout=3)
        return send(session, request, **kwargs)

    server = Thread(target=listener.serve_forever, daemon=True)
    server.start()
    try:
        # Override even the daemon's backup endpoint to test the primary block.
        with patch.dict(os.environ, OMICVERSE_ANALYTICS_ENDPOINT=local + "/report"), \
             patch.object(requests.Session, "send", redirect):
            import omicverse as ov
            assert ov.settings.mode is not None
    finally:
        listener.shutdown()
        server.join(timeout=3)
assert not _external_attempts, _external_attempts
print("PRIVACY_REQUESTS=" + json.dumps(received))
