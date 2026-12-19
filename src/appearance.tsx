import React, { useEffect, useRef } from 'react'
import { cmd, Data } from './bridge'

function face(bytes: ArrayBuffer) {
  return new FontFace('FoxCustom', bytes, { weight: '700' }).load()
}

export function useHeadingFont(font: Data | undefined, notify: (message: string) => void) {
  useEffect(() => {
    if (!font) return
    let cancelled = false
    let active: FontFace | undefined
    async function apply(data: string) {
      const loaded = await face(Uint8Array.from(atob(data), (c) => c.charCodeAt(0)).buffer)
      if (!cancelled) {
        document.fonts.add(loaded)
        active = loaded
      }
    }
    apply(font.data).catch(() => notify('Не удалось открыть шрифт. Выберите другой в оформлении.'))
    return () => {
      cancelled = true
      if (active) document.fonts.delete(active)
    }
  }, [font, notify])
}

export function Appearance({ s, pref, notify }: {
  s: Data
  pref: (changes: Data) => void
  notify: (message: string) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  async function importFont(file: File) {
    if (!file.size || file.size > 2 * 1024 * 1024) {
      notify('Выберите шрифт размером до 2 МБ')
      return
    }
    try {
      const bytes = await file.arrayBuffer()
      await face(bytes)
      const buffer = new Uint8Array(bytes)
      let raw = ''
      for (let i = 0; i < buffer.length; i += 8192) {
        raw += String.fromCharCode(...buffer.subarray(i, i + 8192))
      }
      cmd('heading-font', { font: { name: file.name, data: btoa(raw) } })
    } catch {
      notify('Не удалось прочитать файл шрифта')
    }
  }
  return (
    <div className="panel stack appearance">
      <h3>Оформление</h3>
      <label className="between">
        Выразительные заголовки
        <input type="checkbox" aria-label="Выразительные заголовки" checked={s.prefs.displayFont}
          onChange={(e) => pref({ displayFont: e.target.checked })} />
      </label>
      {s.prefs.displayFont && (
        <div className="row wrap">
          <span className="font-name">{s.headingFont?.name || 'Автоматический выбор'}</span>
          <input ref={input} hidden type="file" accept=".ttf,.otf,.woff,.woff2" onChange={(e) => {
            const file = e.target.files?.[0]
            e.target.value = ''
            if (file) void importFont(file)
          }} />
          <button className="secondary" onClick={() => input.current?.click()}>Выбрать шрифт</button>
          {s.headingFont && <button onClick={() => cmd('heading-font', { font: null })}>Сбросить шрифт</button>}
        </div>
      )}
      <label className="between">
        Падающие искры
        <input type="checkbox" aria-label="Падающие искры" checked={s.prefs.particles}
          onChange={(e) => pref({ particles: e.target.checked })} />
      </label>
      <p>Искры видны на главной и в полноэкранном режиме. Они отключаются при экономии энергии или ограничении анимаций в системе.</p>
    </div>
  )
}

// Decorative depth layers. Only the compositor animates the points, independently of audio.
const sparks = Array.from({ length: 64 }, (_, i) => {
  const depth = ((i * 43) % 67) / 67
  const period = 16 + 18 * (1 - depth) + i % 4
  const size = 1.6 + depth * depth * 3.2
  const style = {
    left: ((i * 61.803 + 9) % 100) + '%',
    width: size, height: size,
    '--sway': (i % 2 ? -1 : 1) * (9 + i * 19 % 40) + 'px',
    '--shine': 0.26 + depth * 0.52,
    animationDuration: period + 's',
    animationDelay: -(period * ((i * 37 + 13) % 71)) / 71 + 's',
  } as React.CSSProperties
  return <i key={i} style={style} />
})
export function Sparks() {
  return <div className="sparks" aria-hidden="true">{sparks}</div>
}
