"""yt_grab: paste links, pick a format, watch them download. Needs yt-dlp and ffmpeg installed."""
import msvcrt
import os
import re
import subprocess
import threading
import time

import engine
import extras
import store
import ui
from ui import PAD, acc, callout, gray, muted, out, pill, section, txt

OTHER_FORMATS = [("FLAC", "Lossless audio"), ("M4A", "AAC audio"), ("WAV", "Uncompressed audio"),
                 ("OPUS", "Small, high quality audio"), ("GIF", "Short looping clip, needs a trim")]
MP3_Q = [("Best", "VBR V0, highest quality", "0"), ("192 kbps", "Smaller files", "192K"), ("128 kbps", "Smallest files", "128K")]
MP4_Q = [("Best", "Highest available", None), ("1080p", "Full HD", 1080), ("720p", "HD", 720), ("480p", "Small files", 480)]
TOGGLES = [
    ("p", "playlist", "Download whole playlists"),
    ("e", "extras", "Embed thumbnail, plus subtitles for MP4"),
    ("d", "dedupe", "Skip videos I already grabbed"),
    ("c", "clean", "Clean titles, drop (Official Video) tags"),
    ("b", "sponsor", "Cut sponsor segments"),
    ("a", "chapters", "Split into tracks by chapters"),
    ("l", "lyrics", "Save lyrics as .lrc (MP3)"),
    ("n", "normalize", "Even out the volume (audio)"),
    ("w", "preview", "Preview links first (adds a few seconds)"),
    ("x", "shutdown", "Shut down the PC when finished"),
]
LIMITS = ["", "5M", "2M", "1M", "500K"]
COOKIES = ["", "chrome", "edge", "firefox"]
SORTS = ["", "channel", "format"]
TRIM_RE = re.compile(r"^\d+(:\d{1,2}){0,2}-\d+(:\d{1,2}){0,2}$")


# ---------- first screen ----------

def pick_format(data, exe, queued):
    """Returns (mode, preset). Handles the side keys on the first screen."""
    while True:
        out(section("Format"))
        out(f"{PAD}{muted('H history   P presets   F follows   U update   T theme   / more')}\n\n")
        idx, extra = ui.pick([("MP3", "Audio only"), ("MP4", "Video with sound"), ("More", "FLAC, M4A, WAV, OPUS, GIF clip")], "hpfut/")
        if extra is None and idx < 2:
            return ("mp3", "mp4")[idx], None
        if extra is None:
            out(section("More formats"))
            sub, _ = ui.pick(OTHER_FORMATS)
            return OTHER_FORMATS[sub][0].lower(), None
        if extra == "t":
            cycle_theme(data)
        elif extra == "h":
            queued += [{"url": u, "force": True} for u in ui.history_view(data["history"], True)]
        elif extra == "p":
            preset = choose_preset(data)
            if preset:
                return preset["mode"], preset
        elif extra == "f":
            queued += check_channels(data, exe)
        elif extra == "u":
            run_update(exe)
        elif extra == "/":
            palette(data, exe, queued)
        ui.header(False)


def cycle_theme(data):
    names = ui.THEME_NAMES
    data["theme"] = names[(names.index(data["theme"]) + 1) % len(names)]
    ui.apply_theme(data["theme"])
    store.save(data)


def run_update(exe):
    out("\x1b[9;1H\x1b[J" + section("Update"))
    result, start = [], time.time()
    thread = threading.Thread(target=lambda: result.append(engine.update_ytdlp(exe)), daemon=True)
    thread.start()
    while thread.is_alive():
        out(ui.spinner_line("Updating yt-dlp", time.time() - start))
        time.sleep(0.08)
    out(f"\r\x1b[2K{PAD}{acc('☑')}  {txt(result[0][: ui.width() - 8])}\n\n{PAD}{muted('Press any key to go back.')}\n")
    ui.wait_key()


def choose_preset(data):
    out("\x1b[9;1H\x1b[J" + section("Presets"))
    if not data["presets"]:
        out(f"{PAD}{gray('No presets yet. In Options, press V to save the current setup.')}\n\n{PAD}{muted('Press any key to go back.')}\n")
        ui.wait_key()
        return None
    items = [(p["name"], "") for p in data["presets"]]
    idx, _ = ui.pick(items)
    return data["presets"][idx]


def palette(data, exe, queued):
    out("\x1b[9;1H\x1b[J" + section("Everything else"))
    items = [("Theme", f"now {data['theme']}"), ("Finish chime", f"now {data['chime']}"), ("Desktop shortcut", "with icon"),
             ("Export history", "to a CSV in Downloads"), ("Follow a channel", f"{len(data['channels'])} followed"),
             ("Achievements", f"{len(data['badges'])} unlocked")]
    idx, _ = ui.pick(items)
    if idx == 0:
        cycle_theme(data)
    elif idx == 1:
        names = extras.CHIME_NAMES
        data["chime"] = names[(names.index(data["chime"]) + 1) % len(names)]
        store.save(data)
        extras.play_chime(data["chime"])
        time.sleep(0.6)
    elif idx == 2:
        path = extras.make_shortcut()
        ui.text_view("Desktop shortcut", [txt(path or "Could not create the shortcut.")])
    elif idx == 3:
        path = extras.export_csv(data["history"], os.path.join(store.DOWNLOADS, "yt_grab_history.csv"))
        ui.text_view("Export history", [txt("Saved " + path)])
    elif idx == 4:
        out(f"\n")
        url = ui.read_line(f"{PAD}{muted('☐')}  ")
        if url.startswith("http") and url not in data["channels"]:
            data["channels"].append(url)
            store.save(data)
    else:
        lines = [f"{acc('☑') if name in data['badges'] else muted('☐')}  {txt(name)}" for name, _ in store.BADGES]
        ui.text_view("Achievements", lines)


def check_channels(data, exe):
    out("\x1b[9;1H\x1b[J" + section("Followed channels"))
    if not data["channels"]:
        out(f"{PAD}{gray('None yet. Press / and choose Follow a channel.')}\n\n{PAD}{muted('Press any key to go back.')}\n")
        ui.wait_key()
        return []
    known = " ".join(h["url"] for h in data["history"])
    for mode in ("mp3", "mp4"):
        path = store.archive_path(mode)
        known += open(path, encoding="utf-8").read() if os.path.exists(path) else ""
    found, start = [], time.time()
    thread = threading.Thread(target=lambda: [found.extend(engine.channel_latest(exe, c)) for c in data["channels"]], daemon=True)
    thread.start()
    while thread.is_alive():
        out(ui.spinner_line(f"Checking {len(data['channels'])} channels", time.time() - start))
        time.sleep(0.08)
    fresh = [v for v in found if v["url"].rsplit("=", 1)[-1] not in known]
    out(f"\r\x1b[2K{PAD}{acc('☑')}  {txt(str(len(fresh)) + ' new uploads queued')}\n")
    for v in fresh[:6]:
        out(f"{PAD}   {gray(v['title'][: ui.width() - 8])}\n")
    out(f"\n{PAD}{muted('Press any key to go back.')}\n")
    ui.wait_key()
    return [{"url": v["url"], "force": False} for v in fresh]


# ---------- setup screens ----------

def ask_quality(mode):
    if mode == "mp3":
        items = MP3_Q
    elif mode == "mp4":
        items = MP4_Q
    else:
        return None
    out(section("Quality"))
    idx, _ = ui.pick([(n, h) for n, h, _ in items])
    return items[idx][2]


def option_lines(o, mode):
    def box(on):
        return acc("☑") if on else muted("☐")

    rows = []
    for key, name, label in TOGGLES:
        dim = (name == "lyrics" and mode != "mp3") or (name == "normalize" and mode not in engine.AUDIO)
        rows.append(f"\x1b[2K{PAD}{pill(key.upper(), 'gray')}  {box(o[name])}  {muted(label) if dim else txt(label)}")
    values = [
        ("m", "File names", engine.NAMING[o["naming"]][0]),
        ("f", "Folder", o["dest"] or "Downloads"), ("o", "Sort into", o["sort"] or "no subfolders"),
        ("t", "Trim", o["trim"] or "off"), ("k", "Cookies from", o["cookies"] or "off"),
        ("r", "Speed limit", o["limit"] or "none"), ("j", "Downloads at once", str(o["parallel"])),
    ]
    for key, label, value in values:
        rows.append(f"\x1b[2K{PAD}{pill(key.upper(), 'gray')}  {txt(label + ':')} {acc(value[: ui.width() - 30])}")
    rows.append(f"\x1b[2K{PAD}{muted('V save as preset    Enter continue')}")
    return rows


def ask_options(data, mode, quality):
    o = data["opts"]
    o["trim"], o["shutdown"] = "", False
    out(section("Options"))
    height = len(option_lines(o, mode))
    out("\n".join(option_lines(o, mode)) + "\n")
    toggle_keys = {k: name for k, name, _ in TOGGLES}
    while True:
        k = ui.wait_key().lower()
        if k in toggle_keys:
            o[toggle_keys[k]] = not o[toggle_keys[k]]
        elif k == "k":
            o["cookies"] = COOKIES[(COOKIES.index(o["cookies"]) + 1) % len(COOKIES)]
        elif k == "r":
            o["limit"] = LIMITS[(LIMITS.index(o["limit"]) + 1) % len(LIMITS)]
        elif k == "m":
            names = list(engine.NAMING)
            o["naming"] = names[(names.index(o["naming"]) + 1) % len(names)]
        elif k == "o":
            o["sort"] = SORTS[(SORTS.index(o["sort"]) + 1) % len(SORTS)]
        elif k == "j":
            o["parallel"] = o["parallel"] % 4 + 1
        elif k in ("f", "t"):
            ask = "Folder to save into (empty for Downloads)" if k == "f" else "Trim as start-end, like 1:05-2:30 (empty to clear)"
            value = ui.read_line(f"{PAD}{muted(ask + ' >')} ").strip('" ')
            out("\x1b[1A\r\x1b[2K")
            if k == "f":
                o["dest"] = value
            elif TRIM_RE.match(value) or not value:
                o["trim"] = value
        elif k == "v":
            store_preset(data, mode, quality)
        elif k in ("\r", " "):
            if mode == "gif" and not o["trim"]:
                continue
            store.save(data)
            return o
        else:
            continue
        out(f"\x1b[{height}A\r" + "\n".join(option_lines(o, mode)) + "\n")


# ---------- links ----------

class ClipWatch:
    def __init__(self):
        self.seen, self.root, self.on = set(), None, False
        try:
            import tkinter
            self.root = tkinter.Tk()
            self.root.withdraw()
        except Exception:
            pass

    def fresh(self):
        if not self.root:
            return []
        try:
            found = list(dict.fromkeys(re.findall(r"https?://\S+", self.root.clipboard_get())))
        except Exception:
            return []
        new = [u for u in found if u not in self.seen]
        self.seen.update(new)
        return new

    def close(self):
        if self.root:
            self.root.destroy()


def add_links(links, urls, force=False):
    added = []
    for u in urls:
        if u not in {l["url"] for l in links}:
            links.append({"url": u, "force": force})
            added.append(u)
    return added


def ask_links(exe, queued):
    links = list(queued)
    clip = ClipWatch()
    out(section("Links"))
    fresh = clip.fresh()
    if fresh:
        out(callout(f"{len(fresh)} link{'s' if len(fresh) > 1 else ''} in your clipboard. Add {'them' if len(fresh) > 1 else 'it'}?   Y / N", "blue") + "\n\n")
        while True:
            k = ui.wait_key().lower()
            if k in ("y", "\r"):
                add_links(links, fresh)
                break
            if k == "n":
                break
    for l in links:
        out(f"{PAD}{acc('☐')}  {txt(l['url'][: ui.width() - 6])}\n")
    out(f"{PAD}{gray('Paste links, type a song name to search, or drop a .txt file of links.')}\n")
    out(f"{PAD}{gray('Tab watches your clipboard. Press Enter on an empty line to start.')}\n\n")

    def idle():
        if not clip.on:
            return []
        new = add_links(links, clip.fresh())
        return [f"{PAD}{acc('☐')}  {txt(u[: ui.width() - 6])}  {pill('From clipboard', 'blue')}" for u in new]

    def toggle():
        clip.on = not clip.on
        clip.fresh()  # ignore whatever was already copied
        out(f"\r\x1b[2K{PAD}{muted('Clipboard watch ' + ('on' if clip.on else 'off'))}\n{PAD}{muted('☐')}  ")

    prompt = f"{PAD}{muted('☐')}  "
    while True:
        line = ui.read_line(prompt, idle, toggle).strip('"')
        if not line:
            if links:
                clip.close()
                return links
            continue
        if line.lower().endswith(".txt") and os.path.isfile(line):
            with open(line, encoding="utf-8", errors="ignore") as f:
                added = add_links(links, re.findall(r"https?://\S+", f.read()))
            out(f"{PAD}{acc('☑')}  {gray(f'Added {len(added)} links from the file')}\n")
        elif re.search(r"https?://", line):
            add_links(links, re.findall(r"https?://\S+", line))
        else:
            pick_search_result(exe, line, links)


def pick_search_result(exe, query, links):
    found, start = [], time.time()
    thread = threading.Thread(target=lambda: found.extend(engine.search(exe, query)), daemon=True)
    thread.start()
    while thread.is_alive():
        out(ui.spinner_line(f"Searching for {query[:40]}", time.time() - start))
        time.sleep(0.08)
    out("\r\x1b[2K")
    if not found:
        out(f"{PAD}{gray('No results.')}\n")
        return
    out(f"{PAD}{muted('0 skips')}\n")
    idx, _ = ui.pick([(r["title"][: ui.width() - 30], f"{r['channel'][:18]} · {r['dur']}") for r in found], "0")
    if idx is not None:
        add_links(links, [found[idx]["url"]])


def choose_playlist_items(exe, links, cfg):
    """For playlist links, lets the user tick which videos to download."""
    cfg["items"] = {}
    for l in links:
        if not (engine.is_playlist(l["url"]) and cfg["opts"]["playlist"]):
            continue
        out(section("Playlist"))
        titles, start = [], time.time()
        thread = threading.Thread(target=lambda u=l["url"]: titles.extend(engine.playlist_titles(exe, u)), daemon=True)
        thread.start()
        while thread.is_alive():
            out(ui.spinner_line("Reading the playlist", time.time() - start))
            time.sleep(0.08)
        out("\r\x1b[2K")
        if len(titles) > 1:
            picked = ui.checklist(titles)
            if len(picked) < len(titles):
                cfg["items"][l["url"]] = ",".join(str(i + 1) for i in picked)


def review(exe, links, cfg):
    """Shows what is about to download. Returns False when the user backs out."""
    out(section("Review"))
    results, start = {}, time.time()
    singles = [l for l in links if not (cfg["opts"]["playlist"] and engine.is_playlist(l["url"]))]
    threads = [threading.Thread(target=lambda u=l["url"]: results.__setitem__(u, engine.meta(exe, u)), daemon=True) for l in singles]
    for t in threads:
        t.start()
    while any(t.is_alive() for t in threads):
        out(ui.spinner_line(f"Reading {len(singles)} links", time.time() - start))
        time.sleep(0.08)
    out("\r\x1b[2K")
    total, first = 0, None
    for l in links:
        m = results.get(l["url"])
        if m:
            total += m["seconds"]
            first = first or m
            out(f"{PAD}{acc('☐')}  {txt(m['title'][: ui.width() - 24])}  {gray(m['channel'][:14] + ' · ' + m['dur'])}\n")
        else:
            label = "Playlist" if engine.is_playlist(l["url"]) else l["url"]
            out(f"{PAD}{acc('☐')}  {txt(label[: ui.width() - 8])}\n")
    if first:
        art = ui.thumb_lines(engine.thumbnail_bytes(first["id"]))
        if art:
            out("\n" + "\n".join(PAD + line for line in art) + "\n")
    summary = f"{len(links)} link{'s' if len(links) != 1 else ''}" + (f"   {ui.clock(total)} of media" if total else "")
    out(f"\n{PAD}{muted(summary + '    Enter to start')}\n")
    while True:
        k = ui.wait_key()
        if k in ("\r", " "):
            return True


# ---------- the queue ----------

def final_row(j):
    label = (f"Playlist, {len(j.files)} items" if len(j.files) > 1 else j.title)[: ui.width() - 22]
    if j.skipped:
        return f"{PAD}{muted('☑')}  {muted(label)}  {pill('Already grabbed', 'gray')}"
    if j.ok:
        return f"{PAD}{acc('☑')}  {paint_strike(label)}  {pill('Done', 'green')}"
    retries = f"  {gray('after 3 tries')}" if j.attempts > 1 else ""
    return (f"{PAD}{ui.tone('red', '☒')}  {txt(label)}  {pill('Failed', 'red')}{retries}\n"
            f"{PAD}   {muted(j.err[: ui.width() - 6])}")


def paint_strike(s):
    return ui.paint("muted", s, ui.STRIKE)


def active_lines(j, t, cols):
    if j is None:
        return ["\x1b[2K", "\x1b[2K"]
    j.shown += (j.pct - j.shown) * 0.25
    title = j.title[: max(10, min(ui.width(), cols - 8) - 34)]
    pos = f" {muted(j.pos)}" if j.pos else ""
    retry = f" {gray('retry ' + str(j.attempts - 1))}" if j.attempts > 1 else ""
    tag = pill("Paused", "gray") if j.paused else pill("In progress", "blue")
    icon = muted("⏸") if j.paused else acc(ui.SPIN[int(t * 12) % len(ui.SPIN)])
    tail = "Converting" if j.pct >= 99.9 else f"{j.speed}  {ui.spark(j.speeds)}  eta {j.eta}"
    return [
        f"\x1b[2K{PAD}{icon}  {txt(title)}{pos}{retry}  {tag}",
        f"\x1b[2K{PAD}   {ui.bar(j.shown, max(10, min(34, cols - 46)), t)}  {txt(f'{j.shown:5.1f}%')}  {gray(tail)}",
    ]


def run_queue(exe, links, cfg):
    parallel = min(cfg["opts"]["parallel"], len(links))
    pending = [engine.Job(exe, l["url"], cfg, l["force"]) for l in links]
    jobs, active, lyric_threads, lyric_count = list(pending), [], [], []
    height = 2 * parallel + 1
    out(ui.HIDE + "\n" * height)
    start = time.time()

    def lyrics(path, title):
        if engine.fetch_lyrics(title, path):
            lyric_count.append(path)

    try:
        while pending or active:
            while pending and len(active) < parallel:
                job = pending.pop(0)
                job.start()
                active.append(job)
            while msvcrt.kbhit():
                if msvcrt.getwch().lower() == "p":
                    for j in active:
                        j.toggle_pause()
            finished = [j for j in active if j.poll()]
            t, cols = time.time() - start, os_cols()
            out(f"\x1b[{height}A\r")
            for j in finished:
                active.remove(j)
                out(final_row(j) + "\x1b[K\n")
                if j.ok and cfg["opts"]["lyrics"] and cfg["mode"] == "mp3":
                    for f in j.files:
                        th = threading.Thread(target=lyrics, args=(f["path"], f["title"]), daemon=True)
                        th.start()
                        lyric_threads.append(th)
            for slot in range(parallel):
                for line in active_lines(active[slot] if slot < len(active) else None, t, cols):
                    out(line + "\n")
            out(f"\x1b[2K{PAD}{muted('P pause or resume    Ctrl+C cancel')}\n")
            time.sleep(0.05)
    except KeyboardInterrupt:
        for j in jobs:
            j.kill()
        raise
    finally:
        out(f"\x1b[{height}A" + "\x1b[2K\n" * height + f"\x1b[{height}A" + ui.SHOW)
    for th in lyric_threads:
        th.join(timeout=10)
    return jobs, len(lyric_count)


def os_cols():
    import shutil
    return shutil.get_terminal_size((90, 20)).columns


# ---------- finish ----------

def share(files):
    paths = [f["path"] for f in files if os.path.exists(f["path"])]
    out("\x1b[9;1H\x1b[J" + section("Send to phone"))
    if not paths:
        ui.text_view("Send to phone", [gray("No files to share.")])
        return
    server, url = extras.share_files(paths)
    out(f"{PAD}{gray('Scan with your phone camera. Phone and PC must be on the same wifi.')}\n\n")
    for line in extras.qr_lines(url):
        out(PAD + line + "\n")
    out(f"\n{PAD}{txt(url)}\n{PAD}{muted('Only these files are shared. Press any key to stop sharing.')}\n")
    ui.wait_key()
    server.shutdown()


def finish(data, files, all_ok, shutdown):
    deadline = None if (not all_ok or shutdown) else time.time() + 8
    out("\n")
    while True:
        left = f"   closing in {int(deadline - time.time()) + 1}s" if deadline else ""
        out(f"\r\x1b[2K{PAD}{muted('O open folder    H history    Q send to phone' + left)}")
        if msvcrt.kbhit():
            k = ui.wait_key().lower()
            if k == "o":
                last = files[-1]["path"] if files and os.path.exists(files[-1]["path"]) else ""
                subprocess.Popen(["explorer", f"/select,{last}"] if last else ["explorer", store.DOWNLOADS])
            elif k == "h":
                ui.history_view(data["history"], False)
            elif k == "q":
                share(files)
            else:
                return
            deadline = None
            out("\n")
        if deadline and time.time() > deadline:
            return
        time.sleep(0.1)


def countdown_shutdown():
    out(f"\n{callout('Shutting down in 60 seconds. Press any key to cancel.', 'red')}\n")
    extras.schedule_shutdown(60)
    end = time.time() + 60
    while time.time() < end:
        if msvcrt.kbhit():
            msvcrt.getwch()
            extras.cancel_shutdown()
            out(f"{PAD}{gray('Shutdown cancelled.')}\n")
            time.sleep(1)
            return
        time.sleep(0.1)


# ---------- main ----------

def main():
    data = store.load()
    ui.apply_theme(data["theme"])
    exe = engine.find_ytdlp()
    ui.header(True)
    if not exe:
        out(callout("yt-dlp not found. Run: winget install yt-dlp.yt-dlp", "red") + "\n")
        ui.wait_key()
        return
    queued = []
    mode, preset = pick_format(data, exe, queued)
    if preset:
        quality = preset["quality"]
        data["opts"].update(preset["opts"])
        data["opts"]["trim"], data["opts"]["shutdown"] = "", False
    else:
        quality = ask_quality(mode)
        ask_options(data, mode, quality)
    opts = data["opts"]
    links = ask_links(exe, queued)
    cfg = {"mode": mode, "quality": quality, "opts": opts, "archive": store.archive_path(mode),
           "out_dir": opts["dest"] or store.DOWNLOADS, "items": {}}
    os.makedirs(cfg["out_dir"], exist_ok=True)
    choose_playlist_items(exe, links, cfg)
    if opts["preview"]:
        review(exe, links, cfg)
    out(section("Queue") + "\n")
    jobs, lyric_total = run_queue(exe, links, cfg)
    files = [f for j in jobs for f in j.files]
    done = sum(1 for j in jobs if j.ok)
    all_ok = done == len(jobs)
    fresh = store.record(data, files, mode, sum(1 for j in jobs if len(j.files) > 1))
    st = data["stats"]
    if all_ok:
        ui.confetti()
    note = f"   {lyric_total} lyrics saved" if lyric_total else ""
    out(callout(f"{done} of {len(jobs)} done in {cfg['out_dir']}{note}", "green" if all_ok else "red") + "\n")
    out(callout(f"{st['files']} files grabbed   {ui.human(st['bytes'])} saved   {st['streak']} day streak", "gray") + "\n")
    for name in fresh:
        out(callout(f"Achievement unlocked: {name}", "blue") + "\n")
    out(f"\n{PAD}{muted(store.tip_of_the_day())}\n")
    extras.play_chime(data["chime"], all_ok)
    extras.toast(f"{done} of {len(jobs)} saved")
    finish(data, files, all_ok, opts["shutdown"])
    if opts["shutdown"] and all_ok:
        countdown_shutdown()


def store_preset(data, mode, quality):
    o = {k: v for k, v in data["opts"].items() if k not in store.SESSION_ONLY}
    name = f"{mode.upper()} {quality or 'best'}" + (" playlist" if o["playlist"] else "") + (" sorted" if o["sort"] else "")
    data["presets"] = [p for p in data["presets"] if p["name"] != name][:4]
    data["presets"].insert(0, {"name": name, "mode": mode, "quality": quality, "opts": o})
    store.save(data)


if __name__ == "__main__":
    try:
        main()
    except (KeyboardInterrupt, EOFError):
        pass
    out("\x1b[0m" + ui.SHOW)
