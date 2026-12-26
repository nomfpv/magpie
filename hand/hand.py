"""Sends the message you wrote in magpie, from a browser of its own in which you logged in yourself.

The browser only runs while there is something to do. It opens the ad, writes the text into the contact form and presses
the button, once per press in magpie. When the site asks for anything else (a code, a captcha), it stops and says so:
that is for the owner to answer, in the same window as the login.
"""

import base64
import hmac
import json
import os
import pathlib
import secrets
import shutil
import signal
import subprocess
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlparse

import websocket

DATA = pathlib.Path(os.environ.get("HAND_DATA", "/data"))
TOKEN = pathlib.Path(os.environ.get("HAND_TOKEN_FILE", "/data/hand.token"))
PROFILE = DATA / "profile"
MARK = DATA / "login"
CERT = DATA / "window.pem"     # key and certificate for the login window; without it the window is not encrypted
SITE = "https://www.kleinanzeigen.de"
INBOX = SITE + "/m-nachrichten.html"
IDLE = 150          # the browser closes this long after the last job
WINDOW = 15 * 60    # the login window closes after this


class Stop(Exception):
    """Something to tell the owner. `why` is login, ask, gone, form or browser."""

    def __init__(self, why, line):
        super().__init__(line)
        self.why, self.line = why, line


class Browser:
    def __init__(self):
        self.lock = threading.RLock()
        self.procs = {}
        self.ws = None
        self.n = 0
        self.events = []
        self.used = 0.0
        self.window_until = 0.0
        # whether the message may be out: only then an error is a doubtful one
        self.pressed = False

    # ---- processes

    def run(self, name, *cmd, **env):
        old = self.procs.get(name)
        if old and old.poll() is None:
            return
        self.procs[name] = subprocess.Popen(cmd, env={**os.environ, "DISPLAY": ":9", **env}, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    def alive(self, name):
        p = self.procs.get(name)
        return bool(p and p.poll() is None)

    def start(self):
        self.used = time.time()
        if self.alive("chromium") and self.ws:
            return
        self.ws = None
        if not self.alive("xvfb"):
            for lock in ("/tmp/.X9-lock", "/tmp/.X11-unix/X9"):
                pathlib.Path(lock).unlink(missing_ok=True)
            self.run("xvfb", "Xvfb", ":9", "-screen", "0", "1180x860x24", "-nolisten", "tcp")
            for _ in range(40):
                if os.path.exists("/tmp/.X11-unix/X9"):
                    break
                time.sleep(0.1)
        PROFILE.mkdir(parents=True, exist_ok=True)
        # left behind when the container was stopped hard
        for f in PROFILE.glob("Singleton*"):
            f.unlink(missing_ok=True)
        # the container is the sandbox: no rights, a read-only system, nothing but this one site to visit
        self.run("chromium", "chromium", "--no-sandbox", f"--user-data-dir={PROFILE}", "--remote-debugging-port=9222", "--remote-allow-origins=http://127.0.0.1:9222",
                 "--no-first-run", "--no-default-browser-check", "--disable-dev-shm-usage", "--disable-gpu", "--password-store=basic", "--lang=de-DE",
                 "--window-position=0,0", "--window-size=1180,860", "about:blank", LANGUAGE="de", TZ="Europe/Berlin")
        for _ in range(60):
            try:
                pages = json.load(urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=2))
                page = next(p for p in pages if p["type"] == "page")
                self.ws = websocket.create_connection(page["webSocketDebuggerUrl"], timeout=30, origin="http://127.0.0.1:9222")
                break
            except Exception:
                time.sleep(0.25)
        if not self.ws:
            self.stop()
            raise Stop("browser", "Der Browser auf dem Server startet nicht.")
        for domain in ("Page", "Runtime", "Network"):
            self.call(domain + ".enable")

    def stop(self):
        with self.lock:
            if self.ws and self.alive("chromium"):
                try:
                    # closing it properly writes the cookies to disk
                    self.call("Browser.close")
                    self.procs["chromium"].wait(8)
                except Exception:
                    pass
            self.ws = None
            self.window_until = 0
            for name in ("websockify", "x11vnc", "chromium", "xvfb"):
                p = self.procs.pop(name, None)
                if p and p.poll() is None:
                    p.terminate()
                    try:
                        p.wait(4)
                    except subprocess.TimeoutExpired:
                        p.kill()

    # ---- talking to it

    def call(self, method, **params):
        self.n += 1
        me = self.n
        self.ws.send(json.dumps({"id": me, "method": method, "params": params}))
        while True:
            r = json.loads(self.ws.recv())
            if r.get("id") == me:
                if "error" in r:
                    raise Stop("browser", "Der Browser meldet: " + r["error"].get("message", "Fehler"))
                return r["result"]
            if r.get("method") in ("Network.requestWillBeSent", "Network.responseReceived"):
                self.events.append(r)
                del self.events[:-400]

    def js(self, code):
        r = self.call("Runtime.evaluate", expression=f"(() => {{ {TOOLS} {code} }})()", returnByValue=True)
        if "exceptionDetails" in r:
            # the page is just being replaced by the next one
            return None
        return r["result"].get("value")

    def until(self, code, seconds):
        end = time.time() + seconds
        while time.time() < end:
            v = self.js(code)
            if v:
                return v
            time.sleep(0.35)
        return None

    def go(self, url):
        self.call("Page.navigate", url=url)
        time.sleep(0.6)
        self.until("return document.readyState === 'complete'", 25)

    def picture(self):
        try:
            return self.call("Page.captureScreenshot", format="jpeg", quality=60)["data"]
        except Exception:
            return None


TOOLS = """
const seen = e => !!e && e.getClientRects().length > 0 && getComputedStyle(e).visibility !== 'hidden';
const button = (re, root = document) => [...root.querySelectorAll('button, a, input[type=submit]')].find(e => seen(e) && !e.disabled && re.test((e.innerText || e.value || '').trim()));
const box = () => [...document.querySelectorAll('textarea')].find(e => seen(e) && (e.name === 'message' || /message|nachricht/i.test(e.id + e.placeholder)));
"""
# where the site wants a person
ASKS = "return location.host.startsWith('login.') || /m-einloggen|m-verifi/.test(location.pathname) ? 'login' : /captcha|Bist du ein Mensch|IP-Bereich.{0,40}gesperrt|ungewöhnliche Aktivität/i.test(document.body ? document.body.innerText.slice(0, 4000) : '') ? 'ask' : ''"


def check(b):
    why = b.js(ASKS)
    if why == "login":
        raise Stop("login", "Du bist bei Kleinanzeigen nicht eingeloggt.")
    if why == "ask":
        raise Stop("ask", "Kleinanzeigen will etwas von dir wissen. Öffne das Fenster und antworte dort.")


def note(ok):
    if ok:
        MARK.write_text(str(int(time.time())))
    else:
        MARK.unlink(missing_ok=True)


def send(b, url, text, name, dry):
    b.pressed = False
    b.go(url)
    check(b)
    if b.js("return !!document.querySelector('.j-overlay-login') && seen(document.querySelector('.j-overlay-login'))"):
        raise Stop("login", "Du bist bei Kleinanzeigen nicht eingeloggt.")
    if not b.until("return !!document.querySelector('#viewad-title')", 6):
        raise Stop("gone", "Die Anzeige gibt es nicht mehr.")
    if not b.js("return !!box()"):
        if not b.until("const e = button(/^(Nachricht schreiben|Nachricht senden|Anbieter kontaktieren|Kontakt aufnehmen)/i); if (e) { e.scrollIntoView({block: 'center'}); e.click(); } return !!e", 8):
            raise Stop("form", "Bei dieser Anzeige finde ich keinen Knopf für eine Nachricht.")
    if not b.until("return !!box()", 10):
        check(b)
        raise Stop("form", "Das Nachrichtenfeld ist nicht aufgegangen.")
    b.js("const e = box(); e.scrollIntoView({block: 'center'}); e.focus(); e.select();")
    b.call("Input.insertText", text=text)
    if name:
        b.js("const f = (box().form || document).querySelector('input[name=contactName]'); if (f && !f.value) { f.focus(); f.value = " + json.dumps(name) + "; f.dispatchEvent(new Event('input', {bubbles: true})); f.dispatchEvent(new Event('change', {bubbles: true})); }")
    same = "return (box() || {}).value === " + json.dumps(text)
    if not b.until(same, 3):
        raise Stop("form", "Der Text steht nicht richtig im Feld. Ich habe nichts gesendet.")
    press = "const e = button(/^(Nachricht senden|Senden|Abschicken|Absenden)$/i, box().form || box().closest('[role=dialog], dialog, section') || document);"
    if not b.js(press + " return !!e"):
        raise Stop("form", "Ich finde den Knopf zum Senden nicht. Nichts gesendet.")
    if dry:
        return {"ok": True, "sent": False, "line": "Probe: alles ausgefüllt, nichts gesendet.", "picture": b.picture()}
    b.events.clear()
    b.pressed = True
    b.js(press + " e.click(); return true")
    # from here on it may be out: never say "not sent" without knowing
    end = time.time() + 20
    while time.time() < end:
        time.sleep(0.4)
        state = b.js("const t = document.body.innerText; return {done: /Nachricht (wurde )?(erfolgreich )?(gesendet|verschickt|versendet)/i.test(t), box: !!box(), error: [...document.querySelectorAll('.formerror, .outcomemessage-error, [role=alert]')].filter(seen).map(e => e.innerText.trim()).filter(Boolean)[0] || ''}") or {}
        posts = {e["params"]["requestId"]: e["params"]["request"]["url"] for e in b.events if e["method"] == "Network.requestWillBeSent" and e["params"]["request"]["method"] == "POST"}
        answers = [(posts[e["params"]["requestId"]], e["params"]["response"]["status"]) for e in b.events if e["method"] == "Network.responseReceived" and e["params"]["requestId"] in posts]
        ours = [s for u, s in answers if any(k in u for k in ("kontaktieren", "messag", "conversation", "nachricht"))]
        if state.get("done") or (ours and max(ours) < 300 and not state.get("box")):
            return {"ok": True, "sent": True, "line": "Nachricht ist raus."}
        if ours and max(ours) in (403, 429):
            raise Stop("ask", "Kleinanzeigen hat die Nachricht nicht angenommen. Öffne das Fenster und schau nach.")
        if state.get("error"):
            raise Stop("form", "Kleinanzeigen sagt: " + state["error"][:160])
        check(b)
    return {"ok": True, "sent": None, "line": "Vermutlich gesendet, aber ohne Bestätigung. Schau in deine Nachrichten.", "picture": b.picture()}


B = Browser()


def login():
    """Opens the site's own login page and shows this one browser for a while. Nobody but the owner types there."""
    with B.lock:
        B.start()
        word = secrets.token_urlsafe(6)[:8]
        old = B.procs.pop("x11vnc", None)
        if old and old.poll() is None:
            old.terminate()
            old.wait(4)
        pathlib.Path("/tmp/vnc").write_text(word + "\n")
        os.chmod("/tmp/vnc", 0o600)
        B.run("x11vnc", "x11vnc", "-display", ":9", "-localhost", "-rfbport", "5900", "-passwdfile", "/tmp/vnc", "-forever", "-shared", "-noxdamage", "-quiet")
        secure = ["--cert", str(CERT), "--ssl-only"] if CERT.exists() else []
        B.run("websockify", "websockify", *secure, "--web", "/usr/share/novnc", "3133", "127.0.0.1:5900")
        B.window_until = time.time() + WINDOW
        B.go(SITE + "/m-einloggen.html?targetUrl=%2Fm-nachrichten.html")
        # what follows # never leaves the owner's browser
        return {"ok": True, "secure": CERT.exists(), "path": "/vnc.html#autoconnect=1&resize=scale&reconnect=1&password=" + word}


def logout():
    with B.lock:
        B.stop()
        note(False)
        if PROFILE.exists():
            shutil.rmtree(PROFILE)
        return {"ok": True}


def tidy():
    """Closes what nobody needs any more, and notices when the login is done."""
    while True:
        time.sleep(3)
        if not B.lock.acquire(timeout=1):
            continue
        try:
            if B.window_until and B.ws:
                if not MARK.exists() and B.js("return location.host === 'www.kleinanzeigen.de' && location.pathname.startsWith('/m-nachrichten')"):
                    note(True)
                    # a moment to see that it worked
                    B.window_until = min(B.window_until, time.time() + 20)
                if time.time() > B.window_until:
                    B.stop()
            elif B.procs and time.time() - B.used > IDLE:
                B.stop()
        except Exception as e:
            print("tidy:", e)
            B.stop()
        finally:
            B.lock.release()


class Door(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def answer(self, code, body):
        data = json.dumps(body).encode()
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def allowed(self):
        try:
            token = TOKEN.read_text().strip()
        except OSError:
            token = ""
        return bool(token) and hmac.compare_digest(self.headers.get("X-Magpie", "").encode(), token.encode())

    def do_GET(self):
        if not self.allowed():
            return self.answer(401, {"ok": False, "line": "Falscher Schlüssel."})
        self.answer(200, {"ok": True, "login": MARK.exists(), "window": B.window_until > time.time()})

    def do_POST(self):
        if not self.allowed():
            return self.answer(401, {"ok": False, "line": "Falscher Schlüssel."})
        try:
            body = json.loads(self.rfile.read(min(int(self.headers.get("Content-Length", 0)), 20000)) or b"{}")
            if self.path == "/login":
                note(False)
                return self.answer(200, login())
            if self.path == "/logout":
                return self.answer(200, logout())
            if self.path != "/send":
                return self.answer(404, {"ok": False, "line": "Das kann ich nicht."})
            url, text = str(body["url"]), str(body["text"]).strip()
            u = urlparse(url)
            if u.scheme != "https" or u.netloc != "www.kleinanzeigen.de" or not u.path.startswith("/s-anzeige/") or not 3 <= len(text) <= 2000:
                return self.answer(400, {"ok": False, "line": "Adresse oder Text passen nicht."})
            with B.lock:
                B.pressed = False
                if B.window_until:
                    raise Stop("login", "Das Login-Fenster ist noch offen.")
                B.start()
                r = send(B, url, text, str(body.get("name") or "")[:60], bool(body.get("dry")))
                note(True)
                B.used = time.time()
            self.answer(200, r)
        except Stop as e:
            if e.why == "login" and not B.window_until:
                note(False)
            self.answer(200, {"ok": False, "why": e.why, "line": e.line, "pressed": B.pressed, "picture": B.picture() if B.ws and e.why in ("form", "ask") else None})
        except (KeyError, ValueError, TypeError):
            self.answer(400, {"ok": False, "line": "Die Anfrage ist unvollständig."})
        except Exception as e:
            print("error:", repr(e))
            B.stop()
            line = "Der Browser auf dem Server hat aufgegeben. " + ("Schau bei Kleinanzeigen nach, ob die Nachricht raus ist." if B.pressed else "Nichts gesendet.")
            self.answer(200, {"ok": False, "why": "browser", "line": line, "pressed": B.pressed})


def bye(*_):
    B.stop()
    os._exit(0)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, bye)
    DATA.mkdir(exist_ok=True)
    threading.Thread(target=tidy, daemon=True).start()
    print("hand on 3132, window on 3133")
    ThreadingHTTPServer(("0.0.0.0", 3132), Door).serve_forever()
