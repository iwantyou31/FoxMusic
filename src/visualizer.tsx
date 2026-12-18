import React, { useEffect, useRef } from 'react'
import { Data, cmd, modes } from './bridge'
let draw: ((a: number[]) => void) | undefined
export function frame(a: number[]) {
  draw?.(a)
}
export function Visualizer({ prefs }: { prefs: Data }) {
  const ref = useRef<HTMLCanvasElement>(null)
  useEffect(() => {
    const canvas = ref.current!,
      ctx = canvas.getContext('2d')!
    let last: number[] = []
    draw = (data) => {
      // Blur smooths the edges at display size. Bound pixel work on HiDPI screens.
      const scale = Math.min(
        1,
        (prefs.eco ? 560 : 1000) / Math.max(canvas.clientWidth, canvas.clientHeight),
      )
      const w = Math.round(scale * canvas.clientWidth),
        h = Math.round(scale * canvas.clientHeight)
      if (!w || !h) return
      if (canvas.width !== w || canvas.height !== h) {
        canvas.width = w
        canvas.height = h
      }
      ctx.clearRect(0, 0, w, h)
      const { smooth, sensitivity, mode } = prefs
      const a = data.map((n, i) => {
        const level = (n * sensitivity) / 100000,
          prev = last[i] ?? level
        return Math.max(-1, Math.min(1, level + ((prev - level) * smooth) / 100))
      })
      last = a
      const grad = ctx.createLinearGradient(0, h, 0, 0)
      grad.addColorStop(0, '#e8592d')
      grad.addColorStop(0.55, '#ff8838')
      grad.addColorStop(1, '#ffcc85')
      ctx.strokeStyle = grad
      ctx.lineCap = 'round'
      ctx.beginPath()
      if (mode === 1) {
        ctx.lineWidth = Math.max(3, h * 0.012)
        a.forEach((v, i) => ctx.lineTo((w * i) / (a.length - 1), h * (0.68 - v * 0.31)))
      } else if (mode === 2) {
        const diameter = Math.min(w, h)
        ctx.lineWidth = Math.max(2, Math.min(14, (diameter * 1.35) / a.length))
        a.forEach((v, i) => {
          const theta = (2 * Math.PI * i) / a.length
          const x = Math.cos(theta) * diameter,
            y = Math.sin(theta) * diameter
          ctx.moveTo(w / 2 + x * 0.23, h / 2 + y * 0.23)
          ctx.lineTo(w / 2 + x * (0.24 + 0.23 * v), h / 2 + y * (0.24 + 0.23 * v))
        })
      } else {
        const minimal = mode === 3
        ctx.lineWidth = Math.max(1.5, (w / a.length) * (minimal ? 0.29 : 0.68))
        a.forEach((v, i) => {
          const x = (w * (i + 0.5)) / a.length,
            y = h * (minimal ? 0.16 : 0.88) * v
          ctx.moveTo(x, minimal ? h * 0.79 - y : h)
          ctx.lineTo(x, minimal ? h * 0.79 + y : h - y)
        })
      }
      ctx.stroke()
    }
    return () => {
      draw = undefined
    }
  }, [prefs])
  return <canvas className={'ambient mode' + prefs.mode} ref={ref} aria-hidden="true" />
}
export function AudioSource({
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
    </div>
  )
}
