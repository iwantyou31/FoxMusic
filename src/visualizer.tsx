import React, { useEffect, useRef } from 'react'
import { Data, cmd, modes } from './bridge'
let draw: ((a: number[]) => void) | undefined
export function frame(a: number[]) {
  draw?.(a)
}
export function Visualizer({
  active,
  prefs,
  audio,
  online,
  choices = [],
  selected,
}: {
  active: boolean
  prefs: Data
  audio?: string
  online: boolean
  choices?: { serial: string; label: string }[]
  selected?: string | null
}) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ref.current!,
      ctx = canvas.getContext('2d')!
    let last: number[] = []
    if (!active || audio !== 'active') return
    draw = (data) => {
      const scale = Math.min(2, window.devicePixelRatio)
      const w = canvas.clientWidth,
        h = canvas.clientHeight
      if (!w || !h) return
      if (canvas.width !== Math.round(w * scale) || canvas.height !== Math.round(h * scale)) {
        canvas.width = Math.round(w * scale)
        canvas.height = Math.round(h * scale)
        ctx.scale(scale, scale)
      }
      ctx.clearRect(0, 0, w, h)
      const { smooth, sensitivity, mode } = prefs
      const a = data.map((n, i) => {
        const level = (n * sensitivity) / 100000,
          prev = last[i] ?? level
        return Math.max(-1, Math.min(1, level + ((prev - level) * smooth) / 100))
      })
      last = a
      const grad = ctx.createLinearGradient(0, 0, w, 0)
      grad.addColorStop(0, '#ff7134')
      grad.addColorStop(0.55, '#ffb266')
      grad.addColorStop(1, '#ff753c')
      ctx.strokeStyle = grad
      ctx.lineCap = 'round'
      ctx.beginPath()
      if (mode === 1) {
        ctx.lineWidth = 2
        a.forEach((v, i) => ctx.lineTo((w * i) / (a.length - 1), h * (0.5 - v * 0.48)))
      } else if (mode === 2) {
        ctx.lineWidth = 2
        a.forEach((v, i) => {
          const theta = (2 * Math.PI * i) / a.length
          const x = Math.cos(theta) * h,
            y = Math.sin(theta) * h
          ctx.moveTo(w / 2 + x * 0.23, h / 2 + y * 0.23)
          ctx.lineTo(w / 2 + x * (0.24 + 0.23 * v), h / 2 + y * (0.24 + 0.23 * v))
        })
      } else {
        const minimal = mode === 3
        ctx.lineWidth = Math.min(minimal ? 3 : 7, (w / a.length) * 0.6)
        a.forEach((v, i) => {
          const x = (w * (i + 0.5)) / a.length,
            y = h * (minimal ? 0.2 : 0.8) * v
          ctx.moveTo(x, minimal ? h / 2 - y : h - 4)
          ctx.lineTo(x, minimal ? h / 2 + y + 0.1 : h - y - 4.1)
        })
      }
      ctx.stroke()
    }
    return () => {
      draw = undefined
    }
  }, [active, prefs, audio])
  const live = active && audio === 'active'
  const pending = !audio || audio === 'idle' || audio === 'connecting'
  const message = !online
    ? 'Нужен запущенный Spotify'
    : !active
      ? 'Включите трек на этом компьютере'
      : pending
        ? 'Подключение к звуку Spotify…'
        : audio
  return (
    <div className={'scope mode' + prefs.mode + (live ? ' live' : '')}>
      <div className="scope-status" role="status">
        <b>{modes[prefs.mode]}</b>
        {live ? <span>{selected || 'Spotify · PipeWire'}</span> : <span>{message}</span>}
        {active && selected && (
          <button
            title="Вернуться к автоматическому поиску Spotify"
            onClick={() => cmd('audio-source', { serial: '0' })}
          >
            Авто
          </button>
        )}
        {active && !live && !pending && (
          <button onClick={() => cmd('retry-audio')}>Повторить</button>
        )}
      </div>
      {active && !live && !pending && choices.length > 0 && (
        <div className="source-list">
          <span>Выберите поток, через который играет Spotify</span>
          {choices.map(({ serial, label }) => (
            <button
              key={serial}
              className="secondary"
              onClick={() => cmd('audio-source', { serial })}
            >
              {label}
            </button>
          ))}
        </div>
      )}
      <canvas hidden={!live} ref={ref} aria-label={modes[prefs.mode] + ' · Spotify'} />
    </div>
  )
}
