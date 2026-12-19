const assert = require('node:assert')
let strokes = 0
let scrolledTo
global.devicePixelRatio = 1
global.requestAnimationFrame = (fn) => setTimeout(fn, 1)
class Element {
  constructor(tag, type = 1) {
    this.tagName = this.nodeName = tag.toUpperCase()
    this.nodeType = type
    this.ownerDocument = global.document
    this.childNodes = []
    this.style = {
      setProperty(k, v) {
        this[k] = v
      },
      removeProperty(k) {
        delete this[k]
      },
    }
    this.namespaceURI = 'http://www.w3.org/1999/xhtml'
    this.attributes = {}
    this.handlers = {}
  }
  setAttribute(k, v) {
    this.attributes[k] = v
  }
  removeAttribute(k) {
    delete this.attributes[k]
  }
  addEventListener(k, v) {
    this.handlers[k] = v
  }
  removeEventListener() {}
  get children() { return this.childNodes }
  getBoundingClientRect() { return { left: 30, width: 185, top: 200, bottom: 240 } }
  matches() { return false }
  showPopover() { this.open = true }
  showModal() {
    this.open = true
  }
  close() {
    this.open = false
  }
  scrollIntoView() {
    scrolledTo = this.attributes.id
  }
  appendChild(e) {
    this.childNodes.push(e)
    e.parentNode = this
  }
  removeChild(e) {
    this.childNodes.splice(this.childNodes.indexOf(e), 1)
  }
  insertBefore(e, b) {
    this.childNodes.splice(this.childNodes.indexOf(b), 0, e)
    e.parentNode = this
  }
  get firstChild() {
    return this.childNodes[0]
  }
  get lastChild() {
    return this.childNodes.at(-1)
  }
  get options() {
    return this.childNodes
  }
  get textContent() {
    return this.nodeType === 3
      ? this.nodeValue
      : this.childNodes.map((n) => n.textContent).join(' ')
  }
  set textContent(t) {
    this.childNodes = []
    if (t) this.appendChild(document.createTextNode(t))
  }
  getContext() {
    this.clientWidth = 320
    this.clientHeight = 80
    return {
      scale() {},
      clearRect() {},
      createLinearGradient() {
        return { addColorStop() {} }
      },
      beginPath() {},
      moveTo() {},
      lineTo() {},
      stroke() {
        strokes++
      },
    }
  }
  *tree() {
    yield this
    for (const child of this.childNodes) yield* child.tree()
  }
  props() {
    return this[Object.keys(this).find((k) => k.startsWith('__reactProps'))]
  }
}
global.document = new Element('document', 9)
global.window = global
global.HTMLIFrameElement = class {}
global.HTMLElement = Element
global.Node = Element
global.addEventListener = global.removeEventListener = () => {}
global.location = { protocol: 'file:' }
const root = new Element('div')
Object.assign(document, {
  defaultView: global,
  documentElement: new Element('html'),
  body: new Element('body'),
  getElementById: (id) => id === 'root' ? root : [...root.tree()].find((el) => el.attributes.id === id),
  createElement: (t) => new Element(t),
  createElementNS: (ns, t) => Object.assign(new Element(t), { namespaceURI: ns }),
  createTextNode: (t) => Object.assign(new Element('text', 3), { nodeValue: t }),
})
const messages = []
global.webkit = { messageHandlers: { fox: { postMessage: (m) => messages.push(JSON.parse(m)) } } }
const wait = () => new Promise((r) => setTimeout(r, 60))
async function click(label) {
  const el = [...root.tree()].find(
    (n) =>
      n.tagName === 'BUTTON' &&
      (n.props()['aria-label'] === label || n.textContent.trim() === label),
  )
  if (!el || el.props().disabled) throw Error('button ' + label)
  el.props().onClick({})
  await wait()
}
async function test() {
  require('../dist/app.js')
  await wait()
  assert(root.textContent.includes('Ждём Spotify'))
  const sparks = () => [...root.tree()].find(n => n.props()?.className === 'sparks')
  assert.equal(sparks().children.length, 64)
  window.receive({ player: { status: 'absent', managedSpotify: true } })
  await wait()
  await click('Открыть')
  assert.equal(messages.at(-1).cmd, 'Raise')
  assert(messages.some((v) => v.cmd === 'ready'))
  window.receive({
    player: {
      status: 'online',
      PlaybackStatus: 'Playing',
      CanControl: true,
      Shuffle: false,
      Raise: true,
      CanPause: true,
      PlayPause: true,
      Stop: true,
      Metadata: { 'xesam:title': 'Testing', 'xesam:artist': ['A', 'B'], 'mpris:length': 220000000 },
      Position: 3000000,
      Next: true,
      CanGoNext: true,
    },
  })
  await wait()
  assert(root.textContent.includes('Testing'))
  assert(messages.some((m) => m.cmd === 'visual' && m.enabled))
  const dialog = [...root.tree()].find((n) => n.tagName === 'DIALOG')
  await click('Умное перемешивание Spotify')
  assert.deepEqual(messages.at(-1), { cmd: 'smart-shuffle' })
  window.receive({ smartShuffle: 'manual' })
  await wait()
  assert(dialog.open)
  await click('Открыть Spotify')
  assert(!dialog.open)
  assert.deepEqual(messages.at(-1), { cmd: 'Raise' })
  await click('Умное перемешивание Spotify')
  window.receive({ smartShuffle: 'requested' })
  await wait()
  assert(!dialog.open)
  assert(!messages.some((v) => v.cmd === 'Shuffle'))
  await click('Перемешивание')
  assert.deepEqual(messages.at(-1), { cmd: 'Shuffle' })
  window.receive({ audio: 'Поток не найден' })
  await wait()
  assert(!root.textContent.includes('Поток не найден'))
  assert(!root.textContent.includes('Эквалайзер'))
  assert(![...root.tree()].some((n) => n.tagName === 'FOOTER'))
  await click('Настройки визуализатора')
  assert.equal(scrolledTo, 'visual-settings')
  const find = (label) => [...root.tree()].find(n => n.props()?.['aria-label'] === label)
  const background = find('Запускать Spotify в фоне вместе с FoxMusic')
  assert.equal(background.props().checked, true)
  background.props().onChange({ target: { checked: false } })
  await wait()
  assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs.spotifyBackground, false)
  assert(!sparks())
  for (const [label, key] of [['Падающие искры', 'particles'], ['Выразительные заголовки', 'displayFont']]) {
    assert.equal(find(label).props().checked, true)
    find(label).props().onChange({ target: { checked: false } })
    await wait()
    assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs[key], false)
    find(label).props().onChange({ target: { checked: true } })
    await wait()
  }
  const presence = 'Показывать музыку в Discord'
  assert(find(presence).props().disabled)
  assert(root.textContent.includes('Слушает FoxMusic'))
  find('Application ID Discord').props().onChange({ target: { value: '1234567890123456789' } })
  await wait()
  await click(presence)
  assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs.discordId, '1234567890123456789')
  window.receive({ discordStatus: 'sent' })
  await wait()
  assert(root.textContent.includes('Discord принял карточку'))
  find('Название альбома').props().onChange({ target: { checked: false } })
  await wait()
  assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs.discordAlbum, false)
  await click(presence)
  assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs.discord, false)
  await click('Режим визуализации')
  assert.equal([...root.tree()].filter(n => n.props()?.role === 'option').length, 5)
  const key = (key) => find('Режим визуализации').props().onKeyDown({ key, preventDefault() {} })
  key('ArrowDown')
  await wait()
  key('Enter')
  await wait()
  assert.equal(messages.filter(m => m.cmd === 'prefs').at(-1).prefs.mode, 1)
  assert.equal(find('Режим визуализации').props()['aria-expanded'], false)
  assert(root.textContent.includes('Поток не найден'))
  assert(root.textContent.includes('Эквалайзер'))
  await click('Повторить')
  assert(messages.some((m) => m.cmd === 'retry-audio'))
  window.receive({ audioChoices: [{ serial: '667', label: 'audio-src · #667' }] })
  await wait()
  await click('audio-src · #667')
  assert.deepEqual(messages.at(-1), { cmd: 'audio-source', serial: '667' })
  window.receive({ audio: 'active', audioSelected: 'audio-src · #667' })
  await wait()
  window.receive({ frame: [100, 200, 300] })
  assert.equal(strokes, 0)
  await click('Главная')
  const canvas = [...root.tree()].find((n) => n.tagName === 'CANVAS')
  assert.equal(canvas.parentNode.tagName, 'MAIN')
  assert(canvas.props().className.includes('ambient'))
  assert(!root.textContent.includes('audio-src'))
  window.receive({ frame: [100, 200, 300] })
  assert.equal(strokes, 1)
  await click('Настройки')
  await click('Авто')
  assert.deepEqual(messages.at(-1), { cmd: 'audio-source', serial: '0' })
  window.receive({ audioSelected: null })
  await click('Визуализатор')
  assert.equal(messages.filter((m) => m.cmd === 'visual').at(-1).enabled, false)
  window.receive({ frame: [100, 200, 300] })
  assert.equal(strokes, 1)
  await click('Визуализатор')
  assert.equal(messages.filter((m) => m.cmd === 'visual').at(-1).enabled, true)
  await click('Главная')
  await click('Пауза')
  await click('Следующий трек')
  await click('В избранное')
  assert(messages.some((v) => v.cmd === 'add' && v.artist === 'A, B'))
  for (const tab of ['Моя музыка', 'История', 'Статистика', 'Настройки', 'Главная']) {
    await click(tab)
    assert(root.textContent.includes(tab))
  }
  await click('Мини-плеер')
  assert(!sparks())
  assert.deepEqual(messages.filter(m => ['pin', 'mini'].includes(m.cmd)).map(m => m.cmd), ['mini', 'pin'])
  assert(!find('Перемешивание'))
  await click('Стоп')
  assert.equal(messages.at(-1).cmd, 'Stop')
  const mini = find('Мини-плеер').props()
  assert.equal(mini.className, 'micro')
  mini.onPointerEnter({ buttons: 0 })
  await wait()
  assert.equal(find('Мини-плеер').props().className, 'micro hovered')
  const mouse = { button: 0, buttons: 1, clientX: 10, clientY: 10, target: { closest: () => null } }
  mini.onPointerDownCapture(mouse)
  mini.onPointerMoveCapture({ ...mouse, clientX: 12 })
  assert.equal(messages.at(-1).cmd, 'Stop')
  mini.onPointerMoveCapture({ ...mouse, clientX: 22 })
  assert.equal(messages.at(-1).cmd, 'mini-drag')
  let blocked = false
  mini.onClickCapture({ detail: 1, preventDefault() {}, stopPropagation() { blocked = true } })
  assert(blocked)
  await click('Прозрачность')
  find('Прозрачность мини-плеера').props().onChange({ target: { value: '65' } })
  await wait()
  assert.equal(messages.at(-1).prefs.miniTransparency, 65)
  const art = [...root.tree()].find(n => n.props()?.className === 'micro-art')
  assert.equal(art.props().style.opacity, 0.35)
  mini.onPointerLeave({ buttons: 0 })
  await wait()
  assert.equal(find('Мини-плеер').props().className, 'micro')
  assert(!find('Прозрачность мини-плеера'))
  const pin = () =>
    [...root.tree()].find(
      (n) => n.tagName === 'BUTTON' && n.props()['aria-label']?.includes('Ожидание ответа'),
    )
  assert(pin().props().disabled)
  window.receive({ pin: null })
  await wait()
  await click('Поверх окон')
  window.receive({ pin: true })
  await wait()
  await click('Снять закрепление')
  assert.equal(messages.at(-1).cmd, 'unpin')
  window.receive({ pin: false })
  await wait()
  await click('Развернуть')
  await click('На весь экран')
  assert(sparks())
  window.receive({ hidden: true })
  await wait()
  assert(!sparks())
  window.receive({ hidden: false })
  await wait()
  assert(sparks())
  window.receive({ frame: [20, 40, 60] })
  assert.equal(strokes, 2)
  await click('Вернуться')
  for (const key of ['toggle', 'Next', 'load', 'mini', 'large', 'full', 'normal']) {
    assert(
      messages.some((m) => m.cmd === key),
      key,
    )
  }
  console.log('React · команды воспроизведения, библиотека, разделы и режимы окна прошли проверку')
  process.exit(0)
}
test().catch((e) => {
  console.error(e)
  process.exit(1)
})
