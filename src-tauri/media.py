"""Vira's player engine. Finds playable YouTube links on this PC and serves them to the app.

YouTube refuses servers in data centres, and its links only work from the address that asked,
so this can't live in the hosted API. Only this PC can reach it, and only with the secret path.
Started by media.rs with a writable folder as its argument; stops when Vira closes.
"""
import hashlib, io, json, os, re, secrets, shutil, ssl, sys, threading, time, urllib.request, zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlsplit

HERE = os.path.dirname(os.path.abspath(sys.executable)) if sys.platform == "win32" else os.path.dirname(os.path.abspath(__file__))
DATA = os.path.abspath(sys.argv[1])
os.makedirs(DATA, exist_ok=True)
sys.pycache_prefix = os.path.join(DATA, "pycache")  # the install folder stays as installed
sys.path.insert(0, os.path.join(HERE, "lib"))

sys.stderr.reconfigure(encoding="utf-8", errors="replace")
TOKEN = secrets.token_urlsafe(24)
KB, MB = 1024, 1024 * 1024
FORMATS = {
    "audio": "bestaudio[ext=m4a][protocol^=http]/bestaudio[protocol^=http]",
    # Separate picture and sound, because YouTube has no combined files above 360p.
    "video": "bestvideo[vcodec^=avc1][height<=1080][protocol^=http]+bestaudio[ext=m4a][protocol^=http]",
}


def log(*parts):
    print(time.strftime("%H:%M:%S"), *parts, file=sys.stderr, flush=True)


# --- yt-dlp: the copy that came with Vira, or a newer one downloaded since

def version_of(name):
    return tuple(int(n) for n in re.findall(r"\d+", name))


def downloaded():
    """Newer copies in the data folder, newest first."""
    names = [n for n in os.listdir(DATA) if re.fullmatch(r"yt-dlp-[\d.]+", n)]
    return sorted(names, key=version_of, reverse=True)


def certificates():
    """Common certificates plus this PC's own, which antivirus and company networks can need."""
    import certifi
    path = os.path.join(DATA, "certificates.pem")
    with open(certifi.where(), encoding="utf-8") as f:
        text = f.read()
    if sys.platform == "win32":
        for cert, encoding, trust in ssl.enum_certificates("ROOT"):
            if encoding == "x509_asn" and (trust is True or "1.3.6.1.5.5.7.3.1" in trust):
                text += "\n" + ssl.DER_cert_to_PEM_cert(cert)
    with open(path, "w", encoding="utf-8") as f:
        f.write(text)
    certifi.where = lambda: path  # yt-dlp asks certifi too
    return ssl.create_default_context(cafile=path)


yt_dlp = None
context = None
loaded = threading.Event()


def load():
    global yt_dlp, context
    try:
        context = certificates()
        for name in downloaded():
            folder = os.path.join(DATA, name)
            sys.path.insert(0, folder)
            try:
                import yt_dlp as module
                yt_dlp = module
                break
            except Exception as error:
                log("Dropping a broken update:", name, error)
                sys.path.remove(folder)
                for key in [k for k in sys.modules if k.split(".")[0] == "yt_dlp"]:
                    del sys.modules[key]
                shutil.rmtree(folder, ignore_errors=True)
        if yt_dlp is None:
            import yt_dlp as module
            yt_dlp = module
        log("yt-dlp", yt_dlp.version.__version__)
    except Exception as error:
        log("Could not load yt-dlp:", error)
    finally:
        loaded.set()
    if yt_dlp:
        try:
            update()
        except Exception as error:
            log("Update check failed:", error)


def update():
    """YouTube changes often and breaks old versions. Fetch a newer yt-dlp for the next start."""
    stamp = os.path.join(DATA, "checked")
    if os.path.exists(stamp) and time.time() - os.path.getmtime(stamp) < 86400:
        return
    with urllib.request.urlopen("https://pypi.org/pypi/yt-dlp/json", timeout=20, context=context) as res:
        info = json.load(res)
    version = info["info"]["version"]
    current = version_of(yt_dlp.version.__version__)
    if re.fullmatch(r"[\d.]+", version) and version_of(version) > current:
        wheel = next(u for u in info["urls"] if u["packagetype"] == "bdist_wheel")
        if not wheel["url"].startswith("https://files.pythonhosted.org/"):
            raise ValueError("unexpected download address")
        with urllib.request.urlopen(wheel["url"], timeout=60, context=context) as res:
            data = res.read()
        if hashlib.sha256(data).hexdigest() != wheel["digests"]["sha256"]:
            raise ValueError("the download doesn't match its checksum")
        part = os.path.join(DATA, "update.part")
        shutil.rmtree(part, ignore_errors=True)
        zipfile.ZipFile(io.BytesIO(data)).extractall(part)
        os.replace(part, os.path.join(DATA, f"yt-dlp-{version}"))
        log("Downloaded yt-dlp", version)
    # Keep the newest only; the one in use stays until the next start.
    for name in downloaded()[1:]:
        if version_of(name) != current:
            shutil.rmtree(os.path.join(DATA, name), ignore_errors=True)
    with open(stamp, "w"):
        pass


# --- Links

class NotPlayable(Exception):
    pass


class File:
    def __init__(self, part):
        self.url = part["url"]
        self.headers = {k: v for k, v in (part.get("http_headers") or {}).items() if k.lower() != "accept-encoding"}
        query = parse_qs(urlsplit(self.url).query)
        self.type = query.get("mime", ["audio/mp4"])[0]
        self.size = int(query.get("clen", [0])[0])
        self.expires = int(query.get("expire", [time.time() + 3600])[0]) - 600
        if not self.size:
            with self.open(0, 0) as res:
                self.size = int(res.headers["Content-Range"].rsplit("/", 1)[1])

    def open(self, start, end):
        request = urllib.request.Request(self.url, headers={**self.headers, "Range": f"bytes={start}-{end}"})
        res = urllib.request.urlopen(request, timeout=15, context=context)
        if res.status != 206:
            res.close()
            raise OSError(f"expected part of the file, got {res.status}")
        return res


files = {}  # (kind, video id) -> [File], the sound last
locks = {}
guard = threading.Lock()


def find(kind, video_id, stale=None):
    """The files for a video. `stale` is one that stopped working, so a new link is fetched."""
    key = (kind, video_id)
    with guard:
        lock = locks.setdefault(key, threading.Lock())
    with lock:  # the same song asked for twice is looked up once
        known = files.get(key)
        if known and stale not in known and all(f.expires > time.time() for f in known):
            return known
        if not loaded.wait(30) or yt_dlp is None:
            raise NotPlayable("The player engine couldn't start")
        options = {"quiet": True, "no_warnings": True, "noplaylist": True, "noprogress": True, "socket_timeout": 10,
                   "cachedir": False, "format": FORMATS[kind], "logger": Quiet()}
        try:
            # Always a new YoutubeDL: YouTube refuses links from one that was used before.
            with yt_dlp.YoutubeDL(options) as ydl:
                info = ydl.extract_info(f"https://www.youtube.com/watch?v={video_id}", download=False)
            found = [File(part) for part in info.get("requested_formats") or [info]]
        except Exception as error:
            raise NotPlayable(re.sub(r"\x1b\[[\d;]*m", "", str(error))[:300]) from error
        with guard:
            if len(files) > 300:
                files.clear()
            files[key] = found
        return found


class Quiet:
    debug = info = warning = error = lambda self, message: None


# --- Server

ROUTES = {"audio": ("audio", -1), "sound": ("video", -1), "picture": ("video", 0)}


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"
    timeout = 120

    def log_message(self, *args):
        pass

    def answer(self, status, text=""):
        body = text.encode()
        self.send_response(status)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        if self.command != "HEAD":
            self.wfile.write(body)

    def do_OPTIONS(self):
        self.send_response(204)
        self.send_header("Access-Control-Allow-Origin", "*")
        self.send_header("Access-Control-Allow-Methods", "GET, HEAD")
        self.send_header("Access-Control-Allow-Headers", "Range")
        self.send_header("Access-Control-Allow-Private-Network", "true")
        self.send_header("Content-Length", "0")
        self.end_headers()

    def do_HEAD(self):
        self.do_GET()

    def do_GET(self):
        url = urlsplit(self.path)
        match = re.fullmatch(r"/([\w-]+)/(ready|audio|sound|picture)/([\w-]{11})", url.path)
        if not match or not secrets.compare_digest(match[1], TOKEN):
            return self.answer(404)
        what, video_id = match[2], match[3]
        query = parse_qs(url.query)
        try:
            if what == "ready":
                kind = "video" if "video" in query else "audio"
                known = files.get((kind, video_id))
                find(kind, video_id, known[-1] if known and "fresh" in query else None)
                return self.answer(200, "ok")
            kind, index = ROUTES[what]
            self.send_file(kind, video_id, index)
        except NotPlayable as error:
            log(video_id, error)
            self.answer(502, str(error))
        except (ConnectionError, TimeoutError):
            self.close_connection = True  # the player moved on

    def send_file(self, kind, video_id, index):
        file = find(kind, video_id)[index]
        size = file.size
        wanted = re.fullmatch(r"bytes=(\d+)-(\d*)", self.headers.get("Range", ""))
        pos = int(wanted[1]) if wanted else 0
        end = min(int(wanted[2]), size - 1) if wanted and wanted[2] else size - 1
        if pos > end:
            self.send_response(416)
            self.send_header("Content-Range", f"bytes */{size}")
            self.send_header("Content-Length", "0")
            return self.end_headers()
        self.send_response(206 if wanted else 200)
        self.send_header("Content-Type", file.type)
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(end - pos + 1))
        self.send_header("Cross-Origin-Resource-Policy", "cross-origin")
        self.send_header("Access-Control-Allow-Origin", "*")  # the equalizer needs to hear it
        if wanted:
            self.send_header("Content-Range", f"bytes {pos}-{end}/{size}")
        self.end_headers()
        if self.command == "HEAD":
            return
        failures = 0
        while pos <= end:
            # YouTube slows down or refuses requests for a whole file, but not for pieces under 10 MB.
            try:
                with file.open(pos, min(pos + 4 * MB - 1, end)) as res:
                    while True:
                        try:
                            data = res.read1(64 * KB)
                        except Exception as error:
                            raise OSError(str(error)) from error
                        if not data:
                            break
                        try:
                            self.wfile.write(data)
                        except OSError as error:
                            raise ConnectionAbortedError from error
                        pos += len(data)
                        failures = 0
            except ConnectionAbortedError:
                raise
            except OSError as error:  # an expired link or a dropped connection: carry on from the same place
                failures += 1
                log(video_id, "piece failed:", error)
                if failures > 3:
                    self.close_connection = True
                    return
                time.sleep(0.3 * failures)
                try:
                    newer = find(kind, video_id, file)[index]
                except NotPlayable:
                    continue
                if newer.size != size:  # a different file wouldn't fit what was already sent
                    self.close_connection = True
                    return
                file = newer


def main():
    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    server.daemon_threads = True
    threading.Thread(target=load, daemon=True).start()
    threading.Thread(target=server.serve_forever, daemon=True).start()
    print(f"http://127.0.0.1:{server.server_port}/{TOKEN}", flush=True)
    sys.stdin.buffer.read()  # ends when Vira closes or crashes
    os._exit(0)


main()
