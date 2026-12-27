// Runs inside KWin, which alone knows where windows are on Wayland. It tells SnapLite once and is taken away again. Versions 5 and 6
// have different names for some things. First comes the size of everything, then a line for each window, from front to back.
const numbers = r => [r.x, r.y, r.width, r.height].join(" ");
const now = workspace.currentDesktop;
const isOnDesktop = w => w.onAllDesktops || (w.desktops ? w.desktops.some(d => d.id === now.id) : w.desktop === now);
const isInActivity = w => !w.activities || !w.activities.length || w.activities.indexOf(workspace.currentActivity) >= 0;
// KWin counts windows with the same title, which the app knows nothing of.
const title = w => String(w.caption).replace(/ <\d+>\u200e?$/, "").replace(/\s+/g, " ");

const lines = Array.from(workspace.windowList ? workspace.windowList() : workspace.clientList())
    .filter(w => !w.minimized && !w.hidden && !w.desktopWindow && isOnDesktop(w) && isInActivity(w))
    .sort((a, b) => b.stackingOrder - a.stackingOrder)
    .map(w => [w.pid, numbers(w.frameGeometry), numbers(w.bufferGeometry), title(w)].join(" "));
callDBus("$NAME", "$PATH", "$INTERFACE", "Windows", [numbers(workspace.virtualScreenGeometry)].concat(lines).join("\n"));
