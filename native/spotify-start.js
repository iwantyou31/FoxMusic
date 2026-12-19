// Runs in KWin for one launch only. No settings or persistent rules.
function backgroundSpotify(pid, owner, plugin) {
  const deadline = new QTimer()
  deadline.singleShot = true
  let target = null
  let changed = false
  let finished = false

  function finish() {
    if (finished) return
    finished = true
    deadline.stop()
    if (target && changed) target.skipTaskbar = false
    callDBus('org.kde.KWin', '/Scripting', 'org.kde.kwin.Scripting', 'unloadScript', plugin)
  }

  function consider(w) {
    if (finished || target || w.pid !== pid || !w.normalWindow || w.transient || !w.minimizable) return
    target = w
    deadline.stop()
    workspace.windowAdded.disconnect(consider)
    w.minimized = true
    if (!w.minimized || w.skipTaskbar) return finish()
    w.minimizedChanged.connect(() => {
      if (!w.minimized) finish()
    })
    changed = true
    w.skipTaskbar = true
  }

  workspace.windowRemoved.connect(w => {
    if (w === target) {
      target = null
      finish()
    } else if (w.pid === owner && w.normalWindow) {
      // Keep Spotify accessible from the taskbar after FoxMusic exits.
      finish()
    }
  })
  deadline.timeout.connect(finish)
  deadline.start(20000)
  workspace.windowAdded.connect(consider)
  workspace.windowList().forEach(consider)
}
