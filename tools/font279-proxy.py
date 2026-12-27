#!/usr/bin/env python3
"""Proxy for font279-flow-test.sh: refuses connections, or holds them while <work>/hang exists."""
import pathlib
import socket
import sys
import time

work = pathlib.Path(sys.argv[1])
server = socket.create_server(('127.0.0.1', 0))
(work / 'port').write_text(str(server.getsockname()[1]))
while True:
    client, _ = server.accept()
    if (work / 'hang').exists():
        (work / 'held').touch()
        while (work / 'hang').exists():
            time.sleep(0.05)
    client.close()
