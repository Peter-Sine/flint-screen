"""Records docs/demo.gif and docs/video.gif: the real program at real speed, over made-up windows.

    python scripts/demo.py [picture | video] [folder for the frames]

Needs Pillow, numpy and ffmpeg, and a display of at least 1280x800. It builds the program with the
feature "demo", where the controls for recording can be filmed. Then it covers the screen and moves
the mouse for about 15 seconds each. Moving the mouse yourself stops it. The clipboard is put back
afterwards.
"""

import ctypes, os, shutil, subprocess, sys, tempfile, threading, time, tkinter
from ctypes import wintypes as w
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont, ImageGrab, ImageTk

ROOT = Path(__file__).resolve().parent.parent
W, H, FPS = 1080, 692, 25
CAPTION = H - 50  # below everything else
BACK, INK, SOFT, LINE = "#cfdcd8", "#16211f", "#6b7a77", "#dfe6e4"

u = ctypes.WinDLL("user32")
k = ctypes.WinDLL("kernel32")
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.GetAncestor.argtypes = [w.HWND, w.UINT]
u.GetAncestor.restype = w.HWND
u.SetWindowLongPtrW.argtypes = [w.HWND, ctypes.c_int, w.HWND]
u.WindowFromPoint.argtypes = [w.POINT]
u.WindowFromPoint.restype = u.GetForegroundWindow.restype = w.HWND
u.GetWindowThreadProcessId.argtypes = [w.HWND, ctypes.c_void_p]
u.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
u.GetClipboardData.restype = w.HANDLE
u.SetClipboardData.argtypes = [w.UINT, w.HANDLE]
k.GlobalLock.restype = k.GlobalAlloc.restype = ctypes.c_void_p
k.GlobalLock.argtypes = k.GlobalUnlock.argtypes = k.GlobalSize.argtypes = [ctypes.c_void_p]
k.GlobalSize.restype = ctypes.c_size_t
k.GlobalAlloc.argtypes = [w.UINT, ctypes.c_size_t]
SW, SH = u.GetSystemMetrics(0), u.GetSystemMetrics(1)
X0, Y0 = (SW - W) // 2, 0  # with the switch at the top of the screen


# ---------- the clipboard, to put it back ----------


def clipboard():
    for _ in range(100):
        if u.OpenClipboard(None):
            return
        time.sleep(0.01)
    sys.exit("The clipboard is busy.")


def save_clipboard():
    clipboard()
    formats, f = [], 0
    while f := u.EnumClipboardFormats(f):
        formats.append(f)
    saved, lost = [], {3, 9, 14}.intersection(formats)
    for f in formats:
        if f in (1, 2, 7, 16):  # Windows makes these from the others
            continue
        if f not in lost and (g := u.GetClipboardData(f)) and (at := k.GlobalLock(g)):
            saved.append((f, ctypes.string_at(at, k.GlobalSize(g))))
            k.GlobalUnlock(g)
        elif f in (8, 13, 15, 17):
            lost.add(f)
    u.CloseClipboard()
    if lost:
        sys.exit("The clipboard holds something that can't be put back. Copy some text first.")
    return saved


def restore_clipboard(saved):
    clipboard()
    u.EmptyClipboard()
    for f, data in saved:
        g = k.GlobalAlloc(2, len(data))
        ctypes.memmove(k.GlobalLock(g), data, len(data))
        k.GlobalUnlock(g)
        u.SetClipboardData(f, g)
    u.CloseClipboard()


# ---------- the made-up windows ----------


def font(size, bold=False):
    return ImageFont.truetype("seguisb.ttf" if bold else "segoeui.ttf", size)


def size(words, points, bold=False):
    return round(font(points, bold).getlength(words))


class Sheet:
    """A picture with smooth shapes and sharp text."""

    def __init__(self, width, height, color="white"):
        self.im = Image.new("RGB", (width, height), color)

    def shape(self, kind, xy, **how):
        n = 4
        mask = Image.new("L", (self.im.width * n, self.im.height * n))
        color = how.pop("color")
        if "width" in how:
            how["width"] *= n
        if "radius" in how:
            how["radius"] *= n
        points = [tuple(c * n for c in q) for q in xy]
        getattr(ImageDraw.Draw(mask), kind)(points, fill=255, **how)
        self.im.paste(color, mask=mask.resize(self.im.size, Image.LANCZOS))

    def text(self, x, y, words, size, color=INK, bold=False, anchor="la"):
        ImageDraw.Draw(self.im).text((x, y), words, color, font(size, bold), anchor)

    def frame(self, title):
        d = ImageDraw.Draw(self.im)
        d.rectangle((0, 0, self.im.width, 34), "#f1f5f4")
        d.rectangle((0, 0, self.im.width - 1, self.im.height - 1), outline="#9fb0ab")
        self.text(14, 17, title, 14, SOFT, anchor="lm")
        x = self.im.width - 20
        d.line((x - 5, 12, x + 5, 22), SOFT)
        d.line((x - 5, 22, x + 5, 12), SOFT)


DASH = (120, 66, 720, 460)
CHAT = (690, 90, 370, 496)
SHOT = (142, 116, 818, 508)  # what gets captured
DAYS = [212, 231, 208, 226, 219, 188, 176, 224, 238, 229, 614, 402, 318, 291]


def spot(i):
    """Where day `i` is on the dashboard."""
    return 70 + i * 45, 414 - DAYS[i] * 0.42


MENU = (520, 92, 152, 100)
ITEMS = ["Refresh", "Export as CSV", "Print"]


def dashboard(button=False, menu=None, saved=False):
    """`menu` is the line the pointer is on, or -1."""
    s = Sheet(*DASH[2:])
    s.frame("Signups")
    s.text(40, 62, "Signups per day", 24, bold=True)
    s.text(40, 98, "Last 14 days", 15, SOFT)
    d = ImageDraw.Draw(s.im)
    for v in (0, 200, 400, 600):
        y = 414 - v * 0.42
        d.line((70, y, 662, y), LINE)
        s.text(58, y, str(v), 13, SOFT, anchor="rm")
    points = [spot(i) for i in range(len(DAYS))]
    s.shape("polygon", points + [(points[-1][0], 414), (70, 414)], color="#dcebe7")
    s.shape("line", points, color="#1f7a68", width=3, joint="curve")
    for x, y in points:
        s.shape("ellipse", [(x - 4, y - 4), (x + 4, y + 4)], color="#1f7a68")
    for i, day in enumerate("Mon Tue Wed Thu Fri Sat Sun".split() * 2):
        s.text(points[i][0], 422, day, 13, SOFT, anchor="ma")
    if button:
        if menu is not None:
            s.shape("rounded_rectangle", [(638, 58), (672, 88)], color="#edf2f0", radius=7)
        for x in (647, 655, 663):
            s.shape("ellipse", [(x - 2, 71), (x + 2, 75)], color=INK)
    if menu is not None:
        x, y, wide, high = MENU
        s.shape("rounded_rectangle", [(x, y), (x + wide, y + high)], color="#9fb0ab", radius=8)
        inside = [(x + 1, y + 1), (x + wide - 1, y + high - 1)]
        s.shape("rounded_rectangle", inside, color="white", radius=7)
        for i, name in enumerate(ITEMS):
            top = y + 5 + i * 30
            if i == menu:
                here = [(x + 5, top), (x + wide - 5, top + 30)]
                s.shape("rounded_rectangle", here, color="#dcebe7", radius=5)
            s.text(x + 16, top + 15, name, 15, anchor="lm")
    if saved:
        s.shape("rounded_rectangle", [(250, 366), (470, 404)], color=INK, radius=19)
        s.text(360, 384, "signups.csv saved", 15, "white", True, "mm")
    return s.im


def chat(draft=None, sent=None, asks="Why did signups jump last week?", note="Sent"):
    s = Sheet(*CHAT[2:])
    s.frame("Chat with Mara")
    s.shape("ellipse", [(16, 52), (46, 82)], color="#c9743b")
    s.text(31, 67, "M", 15, "white", True, "mm")
    s.shape("rounded_rectangle", [(56, 50), (84 + size(asks, 15), 88)], color="#edf2f0", radius=10)
    s.text(70, 69, asks, 15, anchor="lm")
    width = CHAT[2] - 32
    if sent:
        pic = sent.resize((width, round(sent.height * width / sent.width)), Image.LANCZOS)
        s.im.paste(pic, (16, 112))
        ImageDraw.Draw(s.im).rectangle(
            (15, 111, 16 + width, 112 + pic.height), outline="#9fb0ab"
        )
        s.text(16 + width, 118 + pic.height, note, 13, SOFT, anchor="ra")
    top = CHAT[3] - (134 if draft else 58)
    s.shape("rounded_rectangle", [(16, top), (354, CHAT[3] - 16)], color="#9fb0ab", radius=8)
    s.shape(
        "rounded_rectangle", [(17, top + 1), (353, CHAT[3] - 17)], color="white", radius=7
    )
    if draft:
        small = draft.copy()
        small.thumbnail((300, 98), Image.LANCZOS)
        s.im.paste(small, (26, top + 10))
    else:
        s.text(30, top + 21, "Message Mara", 15, SOFT, anchor="lm")
    return s.im


def movie(file):
    """Pictures of a video, and what to write below it."""
    ask = ["ffprobe", "-v", "error", "-show_entries", "stream=width,height"]
    ask += ["-select_streams", "v", "-of", "csv=p=0", file]
    wide, high = map(int, subprocess.check_output(ask, text=True).strip().split(",")[:2])
    raw = subprocess.check_output(
        ["ffmpeg", "-loglevel", "error", "-i", file, "-r", "12.5"]
        + ["-f", "rawvideo", "-pix_fmt", "rgb24", "-"]
    )
    n = wide * high * 3
    pictures = [Image.frombytes("RGB", (wide, high), raw[i : i + n]) for i in range(0, len(raw), n)]
    return pictures, f"MP4, {os.path.getsize(file) / 1e6:.1f} MB"


def with_sign(picture):
    """With a triangle, as chats show a video that isn't playing."""
    s = Sheet(*picture.size)
    s.im.paste(picture)
    x, y = picture.width // 2, picture.height // 2
    s.shape("ellipse", [(x - 48, y - 48), (x + 48, y + 48)], color=INK)
    s.shape("polygon", [(x - 14, y - 24), (x - 14, y + 24), (x + 26, y)], color="white")
    return s.im


def outer(window):
    return u.GetAncestor(window.winfo_id(), 2)


class Scene:
    def __init__(self, video):
        self.root = tkinter.Tk()
        self.root.withdraw()
        self.windows = {}
        self.draft = None
        self.window("back", (-X0, -Y0, SW, SH), Image.new("RGB", (SW, SH), BACK))
        # Tells the recording when the clock started; outside the part that is kept
        self.window("mark", (0, H, 40, 16), Image.new("RGB", (40, 16), "black"))
        self.asks = {"asks": "Where can I export this?"} if video else {}
        self.menu = None
        self.window("chat", CHAT, chat(**self.asks))
        self.window("dash", DASH, dashboard(video))
        if video:
            d = self.windows["dash"][0]
            d.bind("<Motion>", self.point)
        c = self.windows["chat"][0]
        c.bind("<Button-1>", lambda _: (c.lift(), c.focus_force()))
        c.bind("<Control-v>", lambda _: self.paste())
        c.bind("<Return>", lambda _: self.send())

    def window(self, name, place, picture):
        t = tkinter.Toplevel(self.root)
        t.overrideredirect(True)
        t.geometry(f"{place[2]}x{place[3]}+{X0 + place[0]}+{Y0 + place[1]}")
        t.attributes("-topmost", True)
        label = tkinter.Label(t, bd=0)
        label.pack()
        self.windows[name] = (t, label)
        self.show(name, picture)
        t.update()
        if name != "back":  # stays above the backdrop, whichever of them Windows activates
            back = self.windows["back"][0]
            u.SetWindowLongPtrW(outer(t), -8, outer(back))
        t.lift()
        t.update()

    def show(self, name, picture):
        label = self.windows[name][1]
        label.image = ImageTk.PhotoImage(picture)
        label.configure(image=label.image)

    def paste(self):
        got = ImageGrab.grabclipboard()
        if isinstance(got, list):
            self.film, self.note = movie(got[0])
            self.draft = with_sign(self.film[len(self.film) // 2])
        else:
            self.film, self.draft = None, got.convert("RGB")
        self.show("chat", chat(draft=self.draft, **self.asks))

    def send(self):
        if not self.film:
            return self.show("chat", chat(sent=self.draft))
        # The video itself, playing
        start = time.perf_counter()

        def turn():
            n = min(int((time.perf_counter() - start) * 12.5), len(self.film) - 1)
            self.show("chat", chat(sent=self.film[n], note=self.note, **self.asks))
            self.root.after(20, turn)

        turn()

    # The menu in the window that is recorded

    def line(self, e):
        x, y = e.x - MENU[0], e.y - MENU[1] - 5
        return y // 30 if 0 <= x < MENU[2] and 0 <= y < 90 else -1

    def point(self, e):
        if self.menu is not None and self.line(e) != self.menu:
            self.menu = self.line(e)
            self.show("dash", dashboard(True, self.menu))

    def press(self):
        """Not a real click: that would lift the window above the frame and the controls."""
        done = self.menu == 1
        self.menu = -1 if self.menu is None else None
        self.show("dash", dashboard(True, self.menu, done))


# ---------- mouse and keyboard ----------


class Moved(Exception):
    pass


def idle_for():
    class Last(ctypes.Structure):
        _fields_ = [("size", w.UINT), ("time", w.DWORD)]

    last = Last(8, 0)
    u.GetLastInputInfo(ctypes.byref(last))
    return ((k.GetTickCount() - last.time) & 0xFFFFFFFF) / 1000


class Hand:
    def __init__(self, x, y):
        self.at = (x, y)
        u.SetCursorPos(X0 + x, Y0 + y)

    def check(self):
        q = w.POINT()
        u.GetCursorPos(ctypes.byref(q))
        if abs(q.x - X0 - self.at[0]) + abs(q.y - Y0 - self.at[1]) > 12:
            raise Moved

    def wait(self, seconds):
        end = time.perf_counter() + seconds
        while time.perf_counter() < end:
            self.check()
            time.sleep(0.005)

    def to(self, x, y, seconds, bend=0.0):
        """Speeds up and slows down like a hand, on a slightly bent path."""
        self.check()
        (a, b), start = self.at, time.perf_counter()
        while True:
            t = min((time.perf_counter() - start) / seconds, 1.0)
            s = t * t * t * (10 - 15 * t + 6 * t * t)
            side = bend * 4 * s * (1 - s)
            self.at = (
                round(a + (x - a) * s - (y - b) * side),
                round(b + (y - b) * s + (x - a) * side),
            )
            u.SetCursorPos(X0 + self.at[0], Y0 + self.at[1])
            if t == 1.0:
                return
            time.sleep(0.006)
            self.check()

    def button(self, flag):
        self.check()
        if flag in (2, 8):
            q = w.POINT()
            u.GetCursorPos(ctypes.byref(q))
            ours(u.GetAncestor(u.WindowFromPoint(q), 2))
        u.mouse_event(flag, 0, 0, 0, 0)

    def click(self):
        self.button(2)
        self.wait(0.06)
        self.button(4)


def ours(window):
    """Nothing may ever be clicked or typed in somebody's real windows."""
    owner, name = w.DWORD(), ctypes.create_unicode_buffer(40)
    u.GetWindowThreadProcessId(window, ctypes.byref(owner))
    u.GetClassNameW(window, name, 40)
    if owner.value != os.getpid() and not name.value.startswith("Flint"):
        raise RuntimeError(f"Another window is in front: {name.value}")


def keys(*codes):
    if codes != (0x11, 0x12, 0x7A):  # the shortcut works anywhere
        ours(u.GetForegroundWindow())
    for c in codes:
        u.keybd_event(c, 0, 0, 0)
    for c in reversed(codes):
        u.keybd_event(c, 0, 2, 0)


def find(pid, name):
    """A window of our copy of the program, or of any process: whether it is visible and where."""
    found = []

    @ctypes.WINFUNCTYPE(ctypes.c_bool, w.HWND, w.LPARAM)
    def each(h, _):
        owner, text, at = w.DWORD(), ctypes.create_unicode_buffer(40), w.RECT()
        u.GetWindowThreadProcessId(h, ctypes.byref(owner))
        u.GetClassNameW(h, text, 40)
        if pid in (None, owner.value) and text.value == name:
            u.GetWindowRect(h, ctypes.byref(at))
            place = (at.left, at.top, at.right - at.left, at.bottom - at.top)
            found.append((h, bool(u.IsWindowVisible(h)), place))
        return True

    u.EnumWindows(each, 0)
    return found[0] if found else (None, False, None)


def until(what, seconds=4.0):
    end = time.perf_counter() + seconds
    while time.perf_counter() < end:
        if got := what():
            return got
        time.sleep(0.004)
    raise RuntimeError("Something on the screen did not appear.")


def play_video(pid, say, scene):
    seen = lambda name: find(None, name)[1]
    hand = Hand(560, 300)
    hand.wait(0.9)
    say("PrtSc")
    keys(0x11, 0x12, 0x7A)
    until(lambda: find(pid, "FlintOverlay")[1])
    hand.wait(0.7)
    say("R for video")
    keys(0x52)
    hand.wait(0.9)
    hand.to(138, 112, 0.6, 0.08)
    hand.wait(0.15)
    say("Drag an area")
    hand.button(2)
    hand.to(822, 510, 0.8, -0.04)
    hand.wait(0.12)
    hand.button(4)
    until(lambda: seen("FlintAim"))
    hand.wait(0.7)
    say("Enter to record")
    keys(0x0D)
    until(lambda: seen("FlintEdge"))
    hand.wait(0.7)
    hand.to(DASH[0] + 655, DASH[1] + 73, 0.7, 0.06)
    hand.wait(0.2)
    say("")
    scene.root.after(0, scene.press)
    hand.wait(0.5)
    hand.to(DASH[0] + 590, DASH[1] + 142, 0.5, 0.08)
    hand.wait(0.35)
    scene.root.after(0, scene.press)
    hand.wait(1.5)
    say("PrtSc to stop")
    hand.wait(0.3)
    keys(0x11, 0x12, 0x7A)
    until(lambda: find(pid, "FlintChip")[1])
    hand.wait(0.3)
    say("Small, and already on the clipboard")
    hand.wait(1.5)
    hand.to(930, 556, 0.6, 0.05)
    hand.click()
    hand.wait(0.3)
    say("Ctrl+V")
    keys(0x11, 0x56)
    hand.wait(1.1)
    keys(0x0D)
    say("")
    hand.wait(5.5)


def play_picture(pid, say, _):
    """The story. `say` notes what to write over the picture from now on."""
    seen = lambda name: find(pid, name)[1]
    hand = Hand(300, 330)
    hand.wait(0.9)
    say("PrtSc")
    keys(0x11, 0x12, 0x7A)
    until(lambda: seen("FlintOverlay"))
    hand.wait(0.35)
    hand.to(SHOT[2], SHOT[1], 0.6, 0.08)
    hand.wait(0.15)
    say("Drag an area")
    hand.button(2)
    # Ending on the left leaves room for the whole little window
    hand.to(SHOT[0], SHOT[3], 0.8, -0.04)
    hand.wait(0.12)
    hand.button(4)
    say("Already on the clipboard")
    x, y, wide, high = until(lambda: (c := find(pid, "FlintChip"))[1] and c[2])
    hand.wait(0.8)
    hand.to(x - X0 + wide - 75, y - Y0 + high // 2, 0.35)
    say("Click to edit in place")
    hand.wait(0.1)
    hand.click()
    until(lambda: seen("FlintOverlay") and not seen("FlintChip"))
    hand.wait(0.45)
    top = DASH[0] + spot(10)[0], DASH[1] + spot(10)[1]
    tail = 454, 250
    hand.to(*tail, 0.55, 0.06)
    say("Drag an arrow")
    hand.button(2)
    hand.to(round(top[0]) - 10, round(top[1]) + 5, 0.55, 0.03)
    hand.wait(0.08)
    hand.button(4)
    hand.wait(0.3)
    hand.to(400, 330, 0.4, 0.08)
    say("Hold the right button for all tools")
    hand.button(8)
    hand.wait(0.45)
    hand.to(330, 331, 0.35)
    hand.wait(0.45)
    hand.button(16)
    hand.wait(0.1)
    hand.to(268, 246, 0.35, 0.06)
    hand.click()
    say("Type")
    hand.to(300, 330, 0.25)
    for c in "Newsletter sent":
        keys(*([0x10] if c.isupper() else []), ord(c.upper()))
        hand.wait(0.055)
    hand.wait(0.45)
    middle = (SHOT[0] + SHOT[2]) // 2
    hand.to(middle + 380, SHOT[3] + 38, 0.6, -0.06)
    hand.wait(0.1)
    say("Copy and close")
    hand.click()
    until(lambda: not seen("FlintOverlay"))
    hand.wait(0.3)
    hand.to(930, 556, 0.35)
    hand.click()
    hand.wait(0.3)
    say("Ctrl+V")
    keys(0x11, 0x56)
    hand.wait(0.7)
    keys(0x0D)
    say("")
    hand.wait(2.4)


# ---------- recording ----------


def record(folder, video):
    # In its own folder: this is not what gets released
    target = ROOT / "target" / "demo"
    build = ["cargo", "build", "-q", "--release", "--features", "demo", "--target-dir", target]
    subprocess.run(build, cwd=ROOT, check=True)
    program = target / "release" / "FlintScreen.exe"
    home = Path(tempfile.mkdtemp(prefix="flintscreen-demo-"))
    shutil.copy(program, home / program.name)
    # A shortcut nobody has, and nothing of the settings in daily use
    ini = "hotkey = 3 122\nrecent = 5\nlanguage = en\nupdates = off\n"
    (home / "FlintScreen.ini").write_text(ini)
    until(lambda: idle_for() > 10, 90)
    saved, notes, problem = save_clipboard(), [], []
    film = folder / "film.mkv"
    app = subprocess.Popen([home / program.name, "--apart"])
    camera = None
    ctypes.WinDLL("winmm").timeBeginPeriod(1)
    before = w.POINT()
    u.GetCursorPos(ctypes.byref(before))
    try:
        until(lambda: find(app.pid, "FlintMain")[0])
        scene = Scene(video)
        grab = f"ddagrab=framerate=50:offset_x={X0}:offset_y={Y0}:video_size={W}x{H + 16}"
        camera = subprocess.Popen(
            ["ffmpeg", "-y", "-loglevel", "error", "-filter_complex"]
            + [grab + ",hwdownload,format=bgra", "-c:v", "libx264rgb"]
            + ["-preset", "ultrafast", "-qp", "0", film],
            stdin=subprocess.PIPE,
        )

        def work():
            try:
                time.sleep(1.5)
                scene.root.after(0, lambda: scene.show("mark", Image.new("RGB", (40, 16), "white")))
                start = time.perf_counter()
                play = play_video if video else play_picture
                say = lambda s: notes.append((time.perf_counter() - start, s))
                play(app.pid, say, scene)
                notes.append((time.perf_counter() - start, None))
            except BaseException as e:
                problem.append(e)
            scene.root.after(0, scene.root.quit)

        threading.Thread(target=work, daemon=True).start()
        # Whatever hangs, the clipboard is put back
        late = lambda: (problem.append(TimeoutError("It took too long.")), scene.root.quit())
        scene.root.after(45000, late)
        scene.root.mainloop()
        camera.communicate(b"q", timeout=20)
        scene.root.destroy()
    finally:
        for flag in (4, 16):
            if problem:
                u.mouse_event(flag, 0, 0, 0, 0)
        if camera and camera.poll() is None:
            camera.kill()
        main = find(app.pid, "FlintMain")[0]
        if main:
            u.PostMessageW(main, 0x10, 0, 0)
        try:
            app.wait(4)
        except subprocess.TimeoutExpired:
            app.kill()
            app.wait()
        restore_clipboard(saved)
        if not (problem and isinstance(problem[0], Moved)):
            u.SetCursorPos(before.x, before.y)
        shutil.rmtree(home, ignore_errors=True)
    if problem:
        film.unlink(missing_ok=True)  # it may show somebody's real windows
        moved = isinstance(problem[0], Moved)
        sys.exit("Stopped, because the mouse was moved." if moved else repr(problem[0]))
    return film, notes


def caption(picture, words):
    size = ImageDraw.Draw(picture).textlength(words, font(19, True))
    s = Sheet(W, 48)
    s.im = picture.crop((0, CAPTION, W, CAPTION + 48))
    left = (W - size) / 2
    s.shape(
        "rounded_rectangle",
        [(left - 18, 4), (left + size + 18, 42)],
        color=INK,
        radius=19,
    )
    s.text(W / 2, 22, words, 19, "white", True, "mm")
    picture.paste(s.im, (0, CAPTION))


def main():
    args = sys.argv[1:]
    stories = [args.pop(0)] if args and args[0] in ("picture", "video") else ["picture", "video"]
    folder = Path(args[0] if args else tempfile.mkdtemp()).resolve()
    for story in stories:
        make(folder / story, story == "video")


def make(folder, video):
    out = ROOT / "docs" / ("video.gif" if video else "demo.gif")
    folder.mkdir(parents=True, exist_ok=True)
    film, notes = record(folder, video)
    raw = subprocess.run(
        ["ffmpeg", "-loglevel", "error", "-i", film, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        capture_output=True,
        check=True,
    ).stdout
    frames = np.frombuffer(raw, np.uint8).reshape(-1, H + 16, W, 3)
    start = int(np.argmax(frames[:, H + 8, 20].min(axis=1) > 200))
    assert start > 0, "The start mark is not in the recording."
    for old in folder.glob("frame-*.png"):
        old.unlink()
    step, end = 50 // FPS, notes[-1][0]
    for n, at in enumerate(range(start, min(len(frames), start + int(end * 50)), step)):
        picture = Image.fromarray(frames[at, :H])
        words = [s for t, s in notes if t <= (at - start) / 50]
        if words and words[-1]:
            caption(picture, words[-1])
        picture.save(folder / f"frame-{n:04}.png", compress_level=1)
    palette = "split[a][b];[a]palettegen=stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle"
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-framerate", str(FPS)]
        + ["-i", folder / "frame-%04d.png", "-filter_complex", palette, "-loop", "0", out],
        check=True,
    )
    for t, s in notes:
        print(f"{t:6.2f}  {s}")
    print(f"{out.relative_to(ROOT)}: {n + 1} frames, {out.stat().st_size / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
