// WebKitGTK reports wheel steps in pixels or lines. Keep precise gestures native.
export function smoothWheel(view: HTMLElement) {
  const reduced = window.matchMedia?.('(prefers-reduced-motion: reduce)')
  let frame: number | undefined
  let start = 0
  let previousFrame = 0
  let from = 0
  let target = 0
  let last = 0
  let gestureUntil = 0

  function stop() {
    if (frame !== undefined) cancelAnimationFrame(frame)
    frame = undefined
  }
  function tick(now: number) {
    frame = undefined
    // A scrollbar drag, focus jump or keyboard scroll takes precedence.
    if (view.scrollTop !== last) return
    previousFrame = now
    const t = Math.min(1, Math.max(0, now - start) / 190)
    view.scrollTop = target + (from - target) * (1 - t) ** 3
    last = view.scrollTop
    if (t < 1 && Math.abs(last - target) >= 0.5) frame = requestAnimationFrame(tick)
  }
  function wheel(e: WheelEvent) {
    const mode = e.deltaMode
    const dy = e.deltaY
    const now = performance.now()
    // Trackpads often start with small or diagonal deltas and then accelerate.
    if (mode === 0 && (e.deltaX || Math.abs(dy) < 24)) gestureUntil = now + 120
    if (
      !e.cancelable || e.defaultPrevented || !dy || e.deltaX || e.ctrlKey || e.metaKey ||
      e.altKey || e.shiftKey || reduced?.matches ||
      (mode === 0 && now < gestureUntil) ||
      (e.target as Element)?.closest('.choice-list, textarea, input[type="range"], input[type="number"]')
    ) return stop()

    const height = view.clientHeight
    const max = view.scrollHeight - height
    if (max <= 0) return stop()
    const delta = dy * (mode === 1 ? 18 : mode === 2 ? height : 1)
    const current = view.scrollTop
    const continuing = frame !== undefined && last === current && (target - current) * delta > 0
    target = Math.min(max, Math.max(0, (continuing ? target : current) + delta))
    if (target === current) return stop()
    e.preventDefault()
    from = last = current
    // A burst of wheel events between paints must not keep restarting at t=0.
    if (frame === undefined) previousFrame = now
    start = previousFrame
    if (frame === undefined) frame = requestAnimationFrame(tick)
  }
  view.addEventListener('wheel', wheel, { passive: false })
  view.addEventListener('pointerdown', stop)
  view.addEventListener('keydown', stop)
  return () => {
    stop()
    view.removeEventListener('wheel', wheel)
    view.removeEventListener('pointerdown', stop)
    view.removeEventListener('keydown', stop)
  }
}
