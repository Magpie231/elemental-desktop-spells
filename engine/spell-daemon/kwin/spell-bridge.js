// Elemental Desktop Spells: KWin -> spell-daemon bridge.
//
// Loaded ad hoc by spell-daemon (org.kde.kwin.Scripting.loadScript), never
// installed as a package. It reports two things over the session bus:
//   Windows(s json)  screens, hero work area and visible windows, on change, <= 30 Hz
//   Cursor(s "x,y")  true cursor position, <= 125 Hz, as an anchor for the
//                    daemon's 1000 Hz evdev integration
// Both calls return a bool: false asks the script to stop sending cursor
// anchors (the daemon is inhibited); the next window snapshot re-arms it.

var SVC = "org.elementalspells.Daemon";
var OBJ = "/Bridge";
var IFC = "org.elementalspells.Bridge1";
var HERO = "%HERO%";
// Our own surfaces must never count as windows (a layer-shell client is
// reported by KWin scripting as a normal window).
var OWN = { "spell-overlay": true };

var WINDOW_INTERVAL_MS = 33;
var CURSOR_INTERVAL_MS = 8;

function heroScreen() {
    var best = null;
    for (var i = 0; i < workspace.screens.length; i++) {
        var s = workspace.screens[i];
        if (s.name === HERO) return s;
        if (!best || s.geometry.width * s.geometry.height > best.geometry.width * best.geometry.height) best = s;
    }
    return best;
}

function onCurrentDesktop(w) {
    if (w.onAllDesktops) return true;
    var d = w.desktops;
    for (var i = 0; i < d.length; i++) if (d[i] === workspace.currentDesktop) return true;
    return false;
}

function snapshot() {
    var out = { screens: [], wins: [] };
    for (var i = 0; i < workspace.screens.length; i++) {
        var s = workspace.screens[i];
        out.screens.push({ n: s.name, x: s.geometry.x, y: s.geometry.y, w: s.geometry.width, h: s.geometry.height, s: s.devicePixelRatio });
    }
    var hero = heroScreen();
    if (hero) {
        var a = workspace.clientArea(KWin.MaximizeArea, hero, workspace.currentDesktop);
        out.area = [a.x, a.y, a.width, a.height];
    }
    var stack = workspace.stackingOrder;
    var active = workspace.activeWindow;
    for (var j = 0; j < stack.length; j++) {
        var w = stack[j];
        if (w.desktopWindow || w.minimized || w.deleted || OWN[w.resourceClass]) continue;
        if (!w.dock && !w.normalWindow && !w.dialog && !w.utility && !w.splash) continue;
        if (!onCurrentDesktop(w)) continue;
        var g = w.frameGeometry;
        if (g.width <= 0 || g.height <= 0) continue;
        var e = { id: "" + w.internalId, c: "" + w.resourceClass, p: w.pid, x: g.x, y: g.y, w: g.width, h: g.height, o: w.output ? w.output.name : "" };
        if (w === active) e.a = true;
        if (w.fullScreen) e.f = true;
        if (w.dock) e.d = true;
        if (w.noBorder) e.b = true;
        if (w.keepBelow) e.k = true;
        out.wins.push(e);
    }
    return out;
}

var cursorWanted = true;
var cursorPending = 0;   // time the unanswered Cursor call was sent, or 0
var lastCursor = 0;
var lastWindows = 0;

function setWanted(reply) { cursorWanted = (reply !== false); }

var wtimer = new QTimer();
wtimer.singleShot = true;
function flushWindows() {
    lastWindows = Date.now();
    callDBus(SVC, OBJ, IFC, "Windows", JSON.stringify(snapshot()), setWanted);
}
wtimer.timeout.connect(flushWindows);
function mark() {
    if (wtimer.active) return;
    var wait = WINDOW_INTERVAL_MS - (Date.now() - lastWindows);
    if (wait <= 0) { flushWindows(); return; }
    wtimer.interval = wait;
    wtimer.start();
}

var ctimer = new QTimer();
ctimer.singleShot = true;
function sendCursor() {
    var now = Date.now();
    lastCursor = now;
    cursorPending = now;
    var p = workspace.cursorPos;
    callDBus(SVC, OBJ, IFC, "Cursor", p.x + "," + p.y, function (reply) { cursorPending = 0; setWanted(reply); });
}
ctimer.timeout.connect(sendCursor);
function onCursor() {
    if (!cursorWanted || ctimer.active) return;
    var now = Date.now();
    // No reply means no daemon: probe once a second instead of every motion.
    if (cursorPending && now - cursorPending < 1000) return;
    var wait = CURSOR_INTERVAL_MS - (now - lastCursor);
    if (wait <= 0) { sendCursor(); return; }
    ctimer.interval = wait;
    ctimer.start();
}

function hook(w) {
    w.frameGeometryChanged.connect(mark);
    w.minimizedChanged.connect(mark);
    w.fullScreenChanged.connect(mark);
    w.outputChanged.connect(mark);
    w.desktopsChanged.connect(mark);
}

var existing = workspace.windowList();
for (var k = 0; k < existing.length; k++) hook(existing[k]);
workspace.windowAdded.connect(function (w) { hook(w); mark(); });
workspace.windowRemoved.connect(mark);
workspace.windowActivated.connect(mark);
workspace.currentDesktopChanged.connect(mark);
workspace.screensChanged.connect(mark);
workspace.cursorPosChanged.connect(onCursor);

flushWindows();
sendCursor();
