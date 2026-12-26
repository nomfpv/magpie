"""Runs inside the image against a small copy of the contact form: python3 /test_hand.py. Nothing leaves the container."""

import http.server
import os
import threading

os.environ["HAND_DATA"] = "/tmp/data"
import hand  # noqa: E402

PAGE = """<!doctype html><meta charset=utf-8><title>Test</title><h1 id=viewad-title>TV</h1>%(login)s
<button onclick="f.hidden=false">Nachricht schreiben</button>
<form id=f hidden onsubmit="event.preventDefault(); fetch('/s-anbieter-kontaktieren.json', {method: 'POST', body: new FormData(f)}).then(r => { if (r.ok) { f.hidden = true; %(done)s } })">
<textarea id=viewad-contact-message name=message></textarea><input name=contactName><button type=submit>Nachricht senden</button></form>"""
got = []


class Site(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        page = PAGE % {"login": "<a class=j-overlay-login href='#'>Einloggen</a>" if self.path == "/out" else "",
                       "done": "document.body.append('Nachricht gesendet')" if self.path != "/quiet" else ""}
        if self.path == "/captcha":
            page = "<title>x</title><p>Bist du ein Mensch?"
        if self.path == "/gone":
            page = "<title>x</title><p>Nicht mehr da"
        self.send_response(200)
        self.send_header("Content-Type", "text/html; charset=utf-8")
        self.end_headers()
        self.wfile.write(page.encode())

    def do_POST(self):
        got.append((self.headers["Referer"].rsplit("/", 1)[1], self.rfile.read(int(self.headers["Content-Length"])).decode()))
        self.send_response(403 if self.headers["Referer"].endswith("/refused") else 200)
        self.end_headers()


threading.Thread(target=http.server.ThreadingHTTPServer(("127.0.0.1", 8000), Site).serve_forever, daemon=True).start()
hand.DATA.mkdir(exist_ok=True)
b = hand.B
b.start()
text = "Hallo Kim,\n\nwären 50 € „okay“? \U0001f44d\n\nViele Grüße\nAlex"


def go(path, dry=False):
    try:
        return hand.send(b, "http://127.0.0.1:8000/" + path, text, "Alex", dry)
    except hand.Stop as e:
        return e.why, b.pressed


r = go("ad", dry=True)
assert r["sent"] is False and r["picture"] and not got and not b.pressed, r
r = go("ad")
assert r["sent"] is True and len(got) == 1, r
assert text.replace("\n", "\r\n") in got[0][1] and "Alex" in got[0][1], got
assert go("quiet")["sent"] is True and len(got) == 2
assert go("out") == ("login", False)
assert go("captcha") == ("ask", False)
assert go("gone") == ("gone", False)
assert go("refused") == ("ask", True)
assert len(got) == 3
b.stop()
assert not b.procs
r = hand.login()
assert "#autoconnect" in r["path"] and b.alive("x11vnc") and b.alive("websockify"), r
hand.logout()
assert not b.procs and not hand.PROFILE.exists()
print("all fine")
