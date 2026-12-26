#!/usr/bin/env python3
"""Stand-in phone for Claudesk's companion link (M21). DEV-ONLY: it drives the live checks.

It plays the phone's side of protocol v1 (workflow-system/product/arch/companion-link.md §D, §E):
a P-256 client certificate, TLS 1.3, Claudesk's certificate pinned by SHA-256, NDJSON lines.

  client.py pair '<claudesk-companion://pair?... URI>' [--label NAME] [--for SECONDS]
  client.py watch [--for SECONDS]
  client.py send '<json object>' [--for SECONDS]

Every command takes --via ts|lan (M21 WP5): dial the tailnet address (`ts`, the default) or the
trusted-Wi-Fi one (`lan`). Both come from the QR; `lan` is also refreshed from every `hello` that
carries it (and dropped when one does not). `hello.lan` is printed as "<present>".

WP4 commands (each sends ONE request, prints its `result` and exits 1 if it was refused):

  client.py activate
  client.py focus_workspace <ws-id>
  client.py run_command <ws-id> clear|session_restore|show_docs|show_prompt|remote_session|product_vision|session_start
                                                  (remote_session also waits for its push)
  client.py send '{"type":"list_projects","req_id":1}'   (projects: ids last one connection, so a
                                                  whole open needs a script on `paired_lines`)
  client.py new_workspace
  client.py picker up|down|enter|cancel
  client.py deliver_text <ws-id> <text>          (text "-" reads stdin)
  client.py keys <ws-id> [--panel left|right] <key-or-token> ...      (up down left right enter esc tab backspace, or text)
  client.py send_prompt <ws-id>
  client.py scroll <ws-id> left|right <lines>

Python stdlib only; the key and the self-signed certificate are made with the `openssl` CLI.
State (key, certificate, the pinned Claudesk fingerprint and address) lives OUTSIDE the repo,
in $CLAUDESK_COMPANION_CLIENT_DIR or ~/.cache/claudesk-companion-client. Nothing it prints
carries the pinned fingerprint, the pairing code or the address.
"""
import argparse
import hashlib
import json
import os
import socket
import ssl
import subprocess
import sys
import time
import urllib.parse
from pathlib import Path

STATE_DIR = Path(os.environ.get("CLAUDESK_COMPANION_CLIENT_DIR",
                                Path.home() / ".cache" / "claudesk-companion-client"))
KEY = STATE_DIR / "key.pem"
CERT = STATE_DIR / "cert.pem"
PAIRING = STATE_DIR / "pairing.json"


def ensure_identity():
    """A P-256 key + self-signed certificate, made once (two openssl steps: works on LibreSSL too)."""
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    os.chmod(STATE_DIR, 0o700)
    if KEY.exists() and CERT.exists():
        return
    subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout",
                    "-out", str(KEY)], check=True, capture_output=True)
    os.chmod(KEY, 0o600)
    subprocess.run(["openssl", "req", "-new", "-x509", "-key", str(KEY), "-out", str(CERT),
                    "-days", "3650", "-subj", "/CN=claudesk-stand-in-phone"],
                   check=True, capture_output=True)


def connect(host_port, pinned_fp_hex):
    """TLS 1.3 with our client certificate; Claudesk's certificate pinned by SHA-256."""
    host, _, port = host_port.rpartition(":")
    ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    ctx.minimum_version = ssl.TLSVersion.TLSv1_3
    ctx.check_hostname = False
    ctx.verify_mode = ssl.CERT_NONE  # pinned below instead of a CA
    ctx.load_cert_chain(str(CERT), str(KEY))
    raw = socket.create_connection((host, int(port)), timeout=10)
    tls = ctx.wrap_socket(raw, server_hostname="claudesk.invalid")
    der = tls.getpeercert(binary_form=True)
    if hashlib.sha256(der).hexdigest() != pinned_fp_hex.lower():
        tls.close()
        sys.exit("refusing: Claudesk's certificate does not match the pinned fingerprint")
    return tls


class Lines:
    def __init__(self, tls):
        self.tls = tls
        self.buf = b""

    def send(self, obj):
        self.tls.sendall((json.dumps(obj) + "\n").encode())

    def next(self, deadline):
        """The next JSON line before `deadline` (monotonic), or None on close / timeout."""
        while b"\n" not in self.buf:
            left = deadline - time.monotonic()
            if left <= 0:
                return None
            self.tls.settimeout(left)
            try:
                chunk = self.tls.recv(65536)
            except (socket.timeout, TimeoutError):
                return None
            except (ssl.SSLError, OSError) as e:
                print(f"[closed: {type(e).__name__}]")
                return None
            if not chunk:
                print("[closed by Claudesk]")
                return None
            self.buf += chunk
        line, _, self.buf = self.buf.partition(b"\n")
        return json.loads(line)


def pump(lines, seconds):
    """Print every message for `seconds`, answering pings (so Claudesk keeps the link up)."""
    deadline = time.monotonic() + seconds
    while True:
        msg = lines.next(deadline)
        if msg is None:
            return
        if msg.get("type") == "ping":
            lines.send({"type": "pong"})
            continue
        remember(msg)
        show(msg)


def pick_address(p, via):
    """The address to dial: the asked-for one; `ts` falls back to `lan` when the QR had no ts."""
    addr = p.get(via) or (p.get("lan") if via == "ts" else None)
    if not addr:
        sys.exit(f"no {via} address stored (the QR or the last hello did not carry one)")
    return addr


def remember(msg):
    """A `hello` updates the stored Wi-Fi address (present = the listener is up)."""
    if msg.get("type") != "hello" or not PAIRING.exists():
        return
    p = json.loads(PAIRING.read_text())
    if msg.get("lan"):
        p["lan"] = msg["lan"]
    else:
        p.pop("lan", None)
    PAIRING.write_text(json.dumps(p))


def show(msg):
    """Print a message with no address in it."""
    if msg.get("type") == "hello" and "lan" in msg:
        msg = dict(msg, lan="<present>")
    print(json.dumps(msg))


def cmd_pair(args):
    ensure_identity()
    q = urllib.parse.parse_qs(urllib.parse.urlparse(args.uri).query)
    fp, code = q["fp"][0], q["code"][0]
    stored = {"fp": fp}
    for key in ("ts", "lan"):
        if key in q:
            stored[key] = q[key][0]
    lines = Lines(connect(pick_address(stored, args.via), fp))
    lines.send({"type": "pair", "req_id": 1, "code": code, "phone_label": args.label})
    print("[pair sent; confirm on the Mac]")
    deadline = time.monotonic() + 150
    reply = lines.next(deadline)
    if reply is None:
        sys.exit("no answer to pair")
    print(json.dumps(reply))
    if not reply.get("ok"):
        sys.exit(1)
    PAIRING.write_text(json.dumps(stored))
    os.chmod(PAIRING, 0o600)
    print("[paired; pin stored]")
    pump(lines, args.seconds)


def paired_lines(via):
    ensure_identity()
    if not PAIRING.exists():
        sys.exit("not paired: run `pair <uri>` first")
    p = json.loads(PAIRING.read_text())
    return Lines(connect(pick_address(p, via), p["fp"]))


def cmd_watch(args):
    pump(paired_lines(args.via), args.seconds)


def cmd_send(args):
    lines = paired_lines(args.via)
    lines.send(json.loads(args.json))
    pump(lines, args.seconds)


def request(obj, via, seconds=8.0):
    """Send one WP4 request and print its result (pushes and pings in between are skipped)."""
    lines = paired_lines(via)
    obj = dict(obj, req_id=f"standin-{int(time.time() * 1000)}")
    lines.send(obj)
    deadline = time.monotonic() + seconds
    answered = False
    while True:
        msg = lines.next(deadline)
        if msg is None and answered:
            sys.exit("no remote_session push within 25s of its result")
        if msg is None:
            sys.exit(f"no result for {obj['type']} within {seconds}s")
        if msg.get("type") == "ping":
            lines.send({"type": "pong"})
            continue
        remember(msg)
        if msg.get("type") == "result" and msg.get("req_id") == obj["req_id"]:
            print(json.dumps(msg))
            if not msg.get("ok"):
                sys.exit(1)
            if obj.get("command") != "remote_session":
                sys.exit(0)
            answered, deadline = True, time.monotonic() + 25
        elif msg.get("type") == "remote_session" and msg.get("req_id") == obj["req_id"]:
            if not answered:
                sys.exit("the remote_session push came before its result")
            print(json.dumps(msg))
            sys.exit(0 if msg.get("state") == "on" else 1)


def cmd_request(args):
    t = args.cmd
    if t in ("activate", "new_workspace"):
        req = {"type": t}
    elif t == "picker":
        req = {"type": t, "action": args.action}
    elif t in ("focus_workspace", "send_prompt"):
        req = {"type": t, "workspace_id": args.ws}
    elif t == "run_command":
        req = {"type": t, "workspace_id": args.ws, "command": args.command}
    elif t == "deliver_text":
        text = sys.stdin.read() if args.text == "-" else args.text
        req = {"type": t, "workspace_id": args.ws, "text": text}
    elif t == "keys":
        req = {"type": t, "workspace_id": args.ws, "keys": args.keys}
        if args.panel:
            req["panel"] = args.panel
    elif t == "scroll":
        req = {"type": t, "workspace_id": args.ws, "panel": args.panel, "lines": args.lines}
    else:
        sys.exit(f"unknown request {t}")
    request(req, args.via)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    via = argparse.ArgumentParser(add_help=False)
    via.add_argument("--via", choices=["ts", "lan"], default="ts",
                     help="dial the tailnet (ts, default) or the trusted-Wi-Fi (lan) address")
    sub = ap.add_subparsers(dest="cmd", required=True)
    # Every subcommand takes --via.
    real_add_parser = sub.add_parser
    sub.add_parser = lambda *a, **k: real_add_parser(*a, parents=[via], **k)
    p = sub.add_parser("pair")
    p.add_argument("uri")
    p.add_argument("--label", default="stand-in phone")
    p.add_argument("--for", dest="seconds", type=float, default=3)
    p.set_defaults(func=cmd_pair)
    w = sub.add_parser("watch")
    w.add_argument("--for", dest="seconds", type=float, default=30)
    w.set_defaults(func=cmd_watch)
    s = sub.add_parser("send")
    s.add_argument("json")
    s.add_argument("--for", dest="seconds", type=float, default=3)
    s.set_defaults(func=cmd_send)
    for name in ("activate", "new_workspace"):
        sub.add_parser(name).set_defaults(func=cmd_request)
    pk = sub.add_parser("picker")
    pk.add_argument("action", choices=["up", "down", "enter", "cancel"])
    pk.set_defaults(func=cmd_request)
    for name in ("focus_workspace", "send_prompt"):
        q = sub.add_parser(name)
        q.add_argument("ws")
        q.set_defaults(func=cmd_request)
    rc = sub.add_parser("run_command")
    rc.add_argument("ws")
    rc.add_argument("command", choices=["clear", "session_restore", "show_docs", "show_prompt", "remote_session",
                                       "product_vision", "session_start"])
    rc.set_defaults(func=cmd_request)
    dt = sub.add_parser("deliver_text")
    dt.add_argument("ws")
    dt.add_argument("text")
    dt.set_defaults(func=cmd_request)
    ks = sub.add_parser("keys")
    ks.add_argument("ws")
    ks.add_argument("keys", nargs="+")
    ks.add_argument("--panel", choices=["left", "right"])
    ks.set_defaults(func=cmd_request)
    sc = sub.add_parser("scroll")
    sc.add_argument("ws")
    sc.add_argument("panel", choices=["left", "right"])
    sc.add_argument("lines", type=int)
    sc.set_defaults(func=cmd_request)
    args = ap.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
