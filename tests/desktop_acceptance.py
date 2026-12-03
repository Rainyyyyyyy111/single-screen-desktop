"""Run against a --features acceptance build. Requires Windows 11, two visible
taskbars, Python and pywin32. Briefly moves the cursor. Test input which
reaches our fallback hook is swallowed before Explorer can act on it.
"""
import argparse
import ctypes as ct
import os
import subprocess
import sys
import threading
import time
from pathlib import Path
from ctypes import wintypes as wt
import win32api as api
import win32con as con
import win32gui as gui
import win32process as wp

u = ct.windll.user32
u.SetProcessDpiAwarenessContext(ct.c_void_p(-4))
CONTROL = "SingleScreenDesktop.Rust.Window.0A7657EF"
TAG = 0x53445452
REPEATS = 2

def wait_for(predicate, seconds=5):
    until = time.monotonic() + seconds
    while time.monotonic() < until:
        value = predicate()
        if value:
            return value
        time.sleep(0.015)
    raise RuntimeError(f"timed out waiting for {predicate}")

def screens():
    return sorted((api.GetMonitorInfo(m) for m, _, _ in api.EnumDisplayMonitors()), key=lambda m: not m["Flags"])

def fixture():
    wc = gui.WNDCLASS()
    wc.hInstance = api.GetModuleHandle(None)
    wc.lpszClassName = "SingleScreenAcceptanceWindow"
    wc.lpfnWndProc = gui.DefWindowProc
    wc.hbrBackground = con.COLOR_WINDOW + 1
    atom = gui.RegisterClass(wc)
    handles = []
    for i, m in enumerate(screens()[:2]):
        x, y, _, _ = m["Work"]
        for j in range(3):
            h = gui.CreateWindowEx(0, atom, "单屏桌面测试窗口", con.WS_OVERLAPPEDWINDOW,
                                   x + 50 + j*30, y + 60 + j*30, 330, 170, 0, 0, wc.hInstance, None)
            gui.ShowWindow(h, [con.SW_SHOWNOACTIVATE, con.SW_MAXIMIZE, con.SW_SHOWMINNOACTIVE][j])
            handles.append(h)
    print(" ".join(map(str, handles)), flush=True)
    gui.PumpMessages()

class Keyboard(ct.Structure):
    _fields_ = [("vk", wt.DWORD), ("scan", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("extra", ct.c_size_t)]
class Mouse(ct.Structure):
    _fields_ = [("pt", wt.POINT), ("data", wt.DWORD), ("flags", wt.DWORD),
                ("time", wt.DWORD), ("extra", ct.c_size_t)]

class Guard:
    def __init__(self):
        self.forwarded = []
        self.ready = threading.Event()
        self.thread = threading.Thread(target=self.listen, daemon=True)
        self.thread.start()
        if not self.ready.wait(3) or not self.ok:
            raise RuntimeError("fallback input hooks failed")
    def listen(self):
        prototype = ct.WINFUNCTYPE(ct.c_ssize_t, ct.c_int, ct.c_size_t, ct.c_ssize_t)
        u.CallNextHookEx.argtypes = [ct.c_void_p,ct.c_int,ct.c_size_t,ct.c_ssize_t]
        u.CallNextHookEx.restype = ct.c_ssize_t
        u.SetWindowsHookExW.argtypes = [ct.c_int,prototype,ct.c_void_p,wt.DWORD]
        u.SetWindowsHookExW.restype = ct.c_void_p
        u.UnhookWindowsHookEx.argtypes = [ct.c_void_p]
        def cb(struct, code, w, l):
            if code == 0:
                event = struct.from_address(l)
                if event.extra == TAG:
                    block = (struct is Keyboard and event.vk == 68) or (
                        struct is Mouse and w in (con.WM_LBUTTONDOWN,con.WM_LBUTTONUP))
                    if block:
                        self.forwarded.append(w)
                        return 1
            return u.CallNextHookEx(None,code,w,l)
        key = prototype(lambda *a: cb(Keyboard,*a))
        mouse = prototype(lambda *a: cb(Mouse,*a))
        hooks = [u.SetWindowsHookExW(13,key,None,0),u.SetWindowsHookExW(14,mouse,None,0)]
        self.id = api.GetCurrentThreadId()
        self.ok = all(hooks)
        self.ready.set()
        if self.ok:
            gui.PumpMessages()
        for h in hooks:
            if h: u.UnhookWindowsHookEx(h)
    def close(self):
        api.PostThreadMessage(self.id, con.WM_QUIT, 0, 0)
        self.thread.join(2)

def chord(win=con.VK_LWIN, repeat=False, ctrl=False):
    def key(vk,up=False):
        api.keybd_event(vk,0,con.KEYEVENTF_KEYUP if up else 0,TAG)
        time.sleep(0.025)
    if ctrl: key(con.VK_CONTROL)
    key(win)
    try:
        key(68)
        if repeat: key(68)
        key(68,True)
    finally:
        key(win,True)
        if ctrl: key(con.VK_CONTROL,True)

def click(p):
    api.SetCursorPos(p)
    time.sleep(.08)
    for flag in [con.MOUSEEVENTF_LEFTDOWN, con.MOUSEEVENTF_LEFTUP]:
        api.mouse_event(flag,0,0,0,TAG)
        time.sleep(.025)

def snapshot(handles):
    return [(bool(gui.IsIconic(h)),bool(u.IsZoomed(h))) for h in handles]

def run(exe):
    if gui.FindWindow(CONTROL,None):
        raise RuntimeError("Exit the running Single Screen Desktop app before acceptance.")
    original_cursor = api.GetCursorPos()
    original_focus = gui.GetForegroundWindow()
    guard = Guard()
    app = child = None
    try:
        child = subprocess.Popen([sys.executable, __file__, "--fixture"], stdout=subprocess.PIPE, text=True)
        handles = list(map(int,child.stdout.readline().split()))
        assert len(handles)==6
        initial = snapshot(handles)
        assert initial == [(False,False),(False,True),(True,False)]*2, initial
        original_rects = [gui.GetWindowRect(h) for h in handles if not gui.IsIconic(h)]
        app = subprocess.Popen([exe], env={**os.environ,"SINGLE_SCREEN_FIXTURE_PID":str(child.pid)})
        controller = wait_for(lambda: gui.FindWindow(CONTROL,None))
        assert wp.GetWindowThreadProcessId(controller)[1] == app.pid
        # The exported readiness property is set only after both input hooks are installed.
        wait_for(lambda: u.GetPropW(ct.c_void_p(controller),"SingleScreenDesktop.Ready"),10)
        assert u.GetPropW(ct.c_void_p(controller),"SingleScreenDesktop.TestScope")==child.pid, "Run the acceptance build"
        bars = [gui.FindWindow("Shell_TrayWnd",None),gui.FindWindow("Shell_SecondaryTrayWnd",None)]
        for ix, bar in enumerate(bars):
            assert bar
            l,t,r,b = gui.GetWindowRect(bar)
            corner = (r-2,(t+b)//2)
            x,y,_,_ = screens()[ix]["Work"]
            target = (x+110,y+110)
            other = slice(3,6) if ix==0 else slice(0,3)
            selected = slice(ix*3,ix*3+3)
            def hidden():
                states=snapshot(handles)
                return all(v[0] for v in states[selected]) and states[other] == initial[other]
            for _ in range(REPEATS):
                api.SetCursorPos(target)
                chord(repeat=True)
                wait_for(hidden)
                click(corner)
                wait_for(lambda:snapshot(handles)==initial)
                click(corner)
                wait_for(hidden)
                api.SetCursorPos(target)
                chord(win=con.VK_RWIN)
                wait_for(lambda:snapshot(handles)==initial)
            print(f"PASS display {ix+1}: keyboard -> click and click -> keyboard; normal, maximized, pre-minimized; repeat suppressed.")
        assert not guard.forwarded, guard.forwarded
        # A press dragged off the strip cancels the click.
        api.SetCursorPos(corner)
        time.sleep(.08)
        api.mouse_event(con.MOUSEEVENTF_LEFTDOWN,0,0,0,TAG)
        api.SetCursorPos(target)
        api.mouse_event(con.MOUSEEVENTF_LEFTUP,0,0,0,TAG)
        time.sleep(.1)
        assert snapshot(handles)==initial and not guard.forwarded
        # Cover the real secondary corner with an application window. Only
        # clicks on Explorer qualify, even when an app covers the exact pixels.
        cover=handles[3]
        saved=gui.GetWindowRect(cover)
        gui.SetWindowPos(cover,con.HWND_TOPMOST,r-150,t-80,200,180,con.SWP_NOACTIVATE)
        try:
            assert gui.GetAncestor(gui.WindowFromPoint(corner),con.GA_ROOT)==cover
            click(corner)
            assert len(guard.forwarded)==2 and snapshot(handles)==initial
        finally:
            gui.SetWindowPos(cover,con.HWND_NOTOPMOST,saved[0],saved[1],saved[2]-saved[0],saved[3]-saved[1],con.SWP_NOACTIVATE)
        guard.forwarded.clear()
        print("PASS drag cancellation and application covering the secondary corner.")
        chord(ctrl=True)
        assert len(guard.forwarded)==2,guard.forwarded
        assert snapshot(handles)==initial
        assert [gui.GetWindowRect(h) for h in handles if not gui.IsIconic(h)]==original_rects
        print("PASS Win+Ctrl+D forwarded and placement preserved.")
        # Hide on both displays independently, then verify clean exit restores each batch.
        for m in screens()[:2]:
            x,y,_,_=m["Work"]
            api.SetCursorPos((x+100,y+100))
            chord()
        wait_for(lambda:all(gui.IsIconic(h) for h in handles))
        subprocess.run([exe,"--exit"],check=True,timeout=4)
        app.wait(5)
        wait_for(lambda:snapshot(handles)==initial)
        print("PASS independent batches and clean-exit restore.")
    finally:
        if app and app.poll() is None:
            h=gui.FindWindow(CONTROL,None)
            if h: gui.PostMessage(h,con.WM_CLOSE,0,0)
            try: app.wait(5)
            except subprocess.TimeoutExpired: app.kill()
        if child and child.poll() is None:
            child.terminate()
            child.wait(3)
        guard.close()
        api.SetCursorPos(original_cursor)
        if original_focus:
            try: gui.SetForegroundWindow(original_focus)
            except Exception: pass

if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("--fixture",action="store_true")
    parser.add_argument("exe",nargs="?")
    args=parser.parse_args()
    if args.fixture: fixture()
    elif args.exe: run(str(Path(args.exe).resolve()))
    else: parser.error("supply the acceptance build executable")
