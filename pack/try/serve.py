"""Hands out folders on this computer alone, for iceoffs that are being tried: pack/try/serve.py FOLDER PORT"""

import functools
import http.server
import sys

handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=sys.argv[1])
http.server.ThreadingHTTPServer(("127.0.0.1", int(sys.argv[2])), handler).serve_forever()
