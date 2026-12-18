const assert = require('node:assert/strict')
const { transformSync } = require('esbuild')
const { readFileSync } = require('node:fs')
const code = transformSync(readFileSync('src/scroll.ts', 'utf8'), { loader: 'ts', format: 'cjs' })
const { smoothWheel } = new Function('module', code.code + ';return module.exports')({})
let now, pending
const media = { matches: false }
global.window = { matchMedia: () => media }
global.performance = { now: () => now }
global.requestAnimationFrame = (fn) => {
  assert.equal(pending, undefined)
  pending = fn
  return 42
}
global.cancelAnimationFrame = () => { pending = undefined }

for (const hz of [60, 165]) {
  const events = {}
  const view = {
    scrollHeight: 1400, clientHeight: 400, scrollTop: 0,
    addEventListener(name, fn) { events[name] = fn },
    removeEventListener(name) { delete events[name] },
  }
  now = 0
  const cleanup = smoothWheel(view)
  function wheel(deltaY, props = {}) {
    let intercepted = false
    events.wheel({
      deltaY, deltaMode: 0, cancelable: true, target: { closest: () => false },
      preventDefault() { intercepted = true }, ...props,
    })
    return intercepted
  }
  function frame() {
    now += 1000 / hz
    const fn = pending
    pending = undefined
    fn(now)
  }
  function finish() {
    for (let i = 0; pending && i < hz; i++) frame()
    assert(!pending)
  }
  assert(wheel(100))
  frame()
  assert(view.scrollTop > 0 && view.scrollTop < 100)
  for (let i = 0; i < 4; i++) {
    const before = view.scrollTop
    assert(wheel(50))
    frame()
    assert(view.scrollTop > before)
  }
  finish()
  assert(Math.abs(view.scrollTop - 300) < 0.5)
  wheel(3, { deltaMode: 1 })
  frame()
  const at = view.scrollTop
  wheel(-50)
  frame()
  assert(view.scrollTop < at)
  finish()
  wheel(5, { deltaMode: 2 })
  finish()
  assert(Math.abs(1000 - view.scrollTop) < 0.5)
  assert(!wheel(3))
  assert(!wheel(-50, { ctrlKey: true }))
  assert(!wheel(-50, { target: { closest: () => true } }))
  assert(!wheel(-50, { deltaX: 2 }))
  assert(!wheel(-80))
  now += 150
  media.matches = true
  assert(!wheel(-50))
  media.matches = false
  assert(wheel(-53.33))
  events.pointerdown()
  assert(!pending)
  assert(wheel(-90))
  view.scrollTop = 42
  frame()
  assert.equal(view.scrollTop, 42)
  assert(!pending)
  wheel(-90)
  cleanup()
  assert(!pending)
  assert.deepEqual(events, {})
}
console.log('Прокрутка · имитация кадров при 60 и 165 Гц прошла проверку')
