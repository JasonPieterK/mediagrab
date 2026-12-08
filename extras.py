"""Side features: desktop shortcut and icon, CSV export, phone sharing, sounds, notifications, shutdown."""
import csv
import http.server
import os
import secrets
import socket
import struct
import subprocess
import threading
import urllib.parse
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))
NO_WINDOW = 0x08000000
CHIMES = {
    "soft": [(880, 90), (1175, 90), (1568, 160)],
    "arcade": [(523, 70), (659, 70), (784, 70), (1047, 180)],
    "bell": [(1319, 300), (988, 380)],
    "silent": [],
}
CHIME_NAMES = list(CHIMES)


def play_chime(name, ok=True):
    def play():
        try:
            import winsound
            for freq, ms in (CHIMES.get(name, []) if ok else [(330, 200), (247, 260)]):
                winsound.Beep(freq, ms)
        except Exception:
            pass
    if ok and name == "silent":
        return
    threading.Thread(target=play, daemon=True).start()


def toast(message):
    script = ("Add-Type -AssemblyName System.Windows.Forms,System.Drawing;"
              "$n=New-Object System.Windows.Forms.NotifyIcon;$n.Icon=[System.Drawing.SystemIcons]::Information;$n.Visible=$true;"
              f"$n.ShowBalloonTip(5000,'Grab media','{message}',[System.Windows.Forms.ToolTipIcon]::None);Start-Sleep 6;$n.Dispose()")
    try:
        subprocess.Popen(["powershell", "-NoProfile", "-WindowStyle", "Hidden", "-Command", script],
                         creationflags=NO_WINDOW, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    except OSError:
        pass


def _icon_png(size=256):
    """Blue rounded square with a white download arrow, as PNG bytes."""
    top, bottom = (91, 163, 245), (35, 131, 226)
    rows = []
    for y in range(size):
        row = bytearray([0])
        for x in range(size):
            hits = 0
            for sy in (0.25, 0.75):
                for sx in (0.25, 0.75):
                    u, v = (x + sx) / size * 256, (y + sy) / size * 256
                    cx, cy = min(max(u, 68), 188), min(max(v, 68), 188)
                    if (u - cx) ** 2 + (v - cy) ** 2 <= 56 ** 2:
                        hits += 1
            alpha = hits * 255 // 4
            u, v = (x + 0.5) / size * 256, (y + 0.5) / size * 256
            arrow = (112 <= u <= 144 and 64 <= v <= 140) or (130 <= v <= 186 and abs(u - 128) <= (186 - v) * 48 / 56) \
                or (72 <= u <= 184 and 198 <= v <= 212)
            t = v / 256
            r, g, b = (int(top[i] + (bottom[i] - top[i]) * t) for i in range(3))
            if arrow and alpha:
                r, g, b = 255, 255, 255
            row += bytes((r, g, b, alpha))
        rows.append(bytes(row))
    raw = b"".join(rows)

    def chunk(tag, data):
        body = tag + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(raw, 9)) + chunk(b"IEND", b""))


def make_shortcut():
    """Writes grab.ico next to the app and a desktop shortcut that launches yt_grab.bat. Returns the shortcut path."""
    png = _icon_png()
    ico = os.path.join(HERE, "grab.ico")
    with open(ico, "wb") as f:
        f.write(struct.pack("<HHH", 0, 1, 1) + struct.pack("<BBBBHHII", 0, 0, 0, 0, 1, 32, len(png), 22) + png)
    bat = os.path.join(HERE, "yt_grab.bat")
    script = ("$d=[Environment]::GetFolderPath('Desktop');$p=Join-Path $d 'YT Grab.lnk';"
              "$s=(New-Object -ComObject WScript.Shell).CreateShortcut($p);"
              f"$s.TargetPath='{bat}';$s.WorkingDirectory='{HERE}';$s.IconLocation='{ico}';$s.Description='Grab media';$s.Save();$p")
    res = subprocess.run(["powershell", "-NoProfile", "-Command", script], capture_output=True, text=True, creationflags=NO_WINDOW)
    return res.stdout.strip() if res.returncode == 0 else ""


def export_csv(history, path):
    with open(path, "w", newline="", encoding="utf-8-sig") as f:
        writer = csv.writer(f)
        writer.writerow(["date", "format", "title", "size_bytes", "url", "file"])
        for h in history:
            writer.writerow([h["date"], h["fmt"], h["title"], h["size"], h["url"], h["path"]])
    return path


def local_ip():
    sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    try:
        sock.connect(("10.255.255.255", 1))  # no packet is sent, this just picks the wifi interface
        return sock.getsockname()[0]
    except OSError:
        return "127.0.0.1"
    finally:
        sock.close()


def share_files(paths):
    """Serves only the given files on the local network under a random token. Returns (server, index_url)."""
    token = secrets.token_urlsafe(6)
    allowed = {f"/{token}/{urllib.parse.quote(os.path.basename(p))}": p for p in paths if os.path.exists(p)}

    class Handler(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            if self.path == f"/{token}/":
                links = "".join(f'<p><a href="{k}">{os.path.basename(v)}</a></p>' for k, v in allowed.items())
                body = ('<meta name="viewport" content="width=device-width"><body style="font:18px sans-serif;padding:16px">'
                        f"<h3>Grab media</h3>{links}").encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            elif self.path in allowed:
                path = allowed[self.path]
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(os.path.getsize(path)))
                self.end_headers()
                with open(path, "rb") as f:
                    while chunk := f.read(1 << 20):
                        self.wfile.write(chunk)
            else:
                self.send_error(404)

        def log_message(self, *args):
            pass

    server = http.server.ThreadingHTTPServer(("0.0.0.0", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, f"http://{local_ip()}:{server.server_address[1]}/{token}/"


def qr_lines(url):
    """QR code as half-block text lines (black on white), or [] when the qrcode package is missing."""
    try:
        import qrcode
        qr = qrcode.QRCode(border=2)
        qr.add_data(url)
        qr.make()
        grid = qr.get_matrix()
    except Exception:
        return []
    if len(grid) % 2:
        grid.append([False] * len(grid[0]))
    glyph = {(True, True): "█", (True, False): "▀", (False, True): "▄", (False, False): " "}
    return ["\x1b[38;2;0;0;0m\x1b[48;2;255;255;255m" + "".join(glyph[(grid[y][x], grid[y + 1][x])] for x in range(len(grid[0]))) + "\x1b[0m"
            for y in range(0, len(grid), 2)]


def schedule_shutdown(seconds=60):
    subprocess.run(["shutdown", "/s", "/t", str(seconds)], creationflags=NO_WINDOW)


def cancel_shutdown():
    subprocess.run(["shutdown", "/a"], creationflags=NO_WINDOW)
