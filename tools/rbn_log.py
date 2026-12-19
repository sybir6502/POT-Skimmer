#!/usr/bin/env python3
"""Log RBN telnet spots with the time they arrived.

usage: rbn_log.py CALL OUT_FILE SECONDS

Connects to telnet.reversebeacon.net:7000, logs in with CALL (RBN asks for
a callsign) and appends every line to OUT_FILE as "<unix time>\\t<line>"
for SECONDS, reconnecting if the connection drops. All bands are logged;
tools/rbn_eval.py picks the band it needs.
"""
import socket
import sys
import time

call, out, secs = sys.argv[1], sys.argv[2], float(sys.argv[3])
end = time.time() + secs
with open(out, "a", buffering=1) as f:
    while time.time() < end:
        try:
            s = socket.create_connection(("telnet.reversebeacon.net", 7000), timeout=30)
            s.settimeout(30)
            buf = b""
            logged = False
            while time.time() < end:
                try:
                    d = s.recv(4096)
                except socket.timeout:
                    continue
                if not d:
                    break
                buf += d
                if not logged and b"call" in buf.lower():
                    s.sendall(call.encode() + b"\r\n")
                    logged = True
                    buf = b""
                    continue
                *lines, buf = buf.split(b"\n")
                for line in lines:
                    f.write(f"{time.time():.1f}\t{line.decode('latin1').rstrip()}\n")
            s.close()
        except OSError as e:
            f.write(f"{time.time():.1f}\t#ERR {e}\n")
            time.sleep(5)
