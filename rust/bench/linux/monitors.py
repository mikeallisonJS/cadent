"""Give the X server named by DISPLAY monitors of our choosing, as `xrandr --setmonitor` does, where xrandr is not installed.

    python monitors.py NAME:WIDTHxHEIGHT+LEFT+TOP ...   define them; the first takes the server's one output
    python monitors.py --delete NAME ...                take them away again
    python monitors.py --list                           print what the server lists

Only ever for a private X server a test started: it changes what every client of that server is told.
"""

import ctypes
import re
import sys

x11 = ctypes.CDLL("libX11.so.6")
randr = ctypes.CDLL("libXrandr.so.2")


class Monitor(ctypes.Structure):
    _fields_ = [("name", ctypes.c_ulong), ("primary", ctypes.c_int), ("automatic", ctypes.c_int),
                ("noutput", ctypes.c_int), ("x", ctypes.c_int), ("y", ctypes.c_int), ("width", ctypes.c_int),
                ("height", ctypes.c_int), ("mwidth", ctypes.c_int), ("mheight", ctypes.c_int),
                ("outputs", ctypes.POINTER(ctypes.c_ulong))]


class Resources(ctypes.Structure):
    _fields_ = [("timestamp", ctypes.c_ulong), ("config_timestamp", ctypes.c_ulong), ("ncrtc", ctypes.c_int),
                ("crtcs", ctypes.POINTER(ctypes.c_ulong)), ("noutput", ctypes.c_int),
                ("outputs", ctypes.POINTER(ctypes.c_ulong)), ("nmode", ctypes.c_int), ("modes", ctypes.c_void_p)]


x11.XOpenDisplay.restype = ctypes.c_void_p
x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x11.XDefaultRootWindow.restype = ctypes.c_ulong
x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
x11.XInternAtom.restype = ctypes.c_ulong
x11.XGetAtomName.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x11.XGetAtomName.restype = ctypes.c_char_p
x11.XSync.argtypes = [ctypes.c_void_p, ctypes.c_int]
randr.XRRGetScreenResourcesCurrent.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
randr.XRRGetScreenResourcesCurrent.restype = ctypes.POINTER(Resources)
randr.XRRAllocateMonitor.argtypes = [ctypes.c_void_p, ctypes.c_int]
randr.XRRAllocateMonitor.restype = ctypes.POINTER(Monitor)
randr.XRRSetMonitor.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.POINTER(Monitor)]
randr.XRRDeleteMonitor.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_ulong]
randr.XRRGetMonitors.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.POINTER(ctypes.c_int)]
randr.XRRGetMonitors.restype = ctypes.POINTER(Monitor)

display = x11.XOpenDisplay(None)
if not display:
    sys.exit("monitors: no X server")
root = x11.XDefaultRootWindow(display)
if sys.argv[1:2] == ["--list"]:
    count = ctypes.c_int(0)
    listed = randr.XRRGetMonitors(display, root, 1, ctypes.byref(count))
    print(" | ".join(f"{x11.XGetAtomName(display, listed[i].name).decode()} {listed[i].width}x{listed[i].height}"
                     f"+{listed[i].x}+{listed[i].y}" for i in range(count.value)))
elif sys.argv[1:2] == ["--delete"]:
    for name in sys.argv[2:]:
        randr.XRRDeleteMonitor(display, root, x11.XInternAtom(display, name.encode(), 0))
else:
    resources = randr.XRRGetScreenResourcesCurrent(display, root)
    for index, wanted in enumerate(sys.argv[1:]):
        name, width, height, left, top = re.fullmatch(r"([^:]+):(\d+)x(\d+)\+(\d+)\+(\d+)", wanted).groups()
        outputs = 1 if index == 0 and resources.contents.noutput else 0
        monitor = randr.XRRAllocateMonitor(display, outputs)
        monitor.contents.name = x11.XInternAtom(display, name.encode(), 0)
        monitor.contents.primary = int(index == 0)
        monitor.contents.x, monitor.contents.y = int(left), int(top)
        monitor.contents.width, monitor.contents.height = int(width), int(height)
        monitor.contents.mwidth, monitor.contents.mheight = int(width) * 264 // 1000, int(height) * 264 // 1000
        if outputs:
            monitor.contents.outputs[0] = resources.contents.outputs[0]
        randr.XRRSetMonitor(display, root, monitor)
x11.XSync(display, 0)
