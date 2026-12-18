import React, { useEffect, useRef, useState } from 'react'
import { cmd } from './bridge'
import { I } from './icons'

export function Transparency({ value, change }: { value: number; change: (n: number) => void }) {
  return (
    <label className="setting transparency">
      <span>Прозрачность</span>
      <input
        aria-label="Прозрачность мини-плеера"
        type="range"
        min={0}
        max={90}
        value={value}
        style={{ backgroundSize: (value / 90) * 100 + '% 100%' }}
        onChange={(e) => change(+e.target.value)}
      />
      <output>{value}%</output>
    </label>
  )
}

export function MiniPlayer({
  title, artist, cover, controls, progress, actions, transparency, setTransparency,
}: {
  title: string
  artist: string
  cover: React.ReactNode
  controls: React.ReactNode
  progress: React.ReactNode
  actions: React.ReactNode
  transparency: number
  setTransparency: (n: number) => void
}) {
  const [adjust, setAdjust] = useState(false)
  const [hovered, setHovered] = useState(false)
  const start = useRef<{ x: number; y: number } | null>(null)
  const moved = useRef(false)
  useEffect(() => {
    function leave() {
      setHovered(false)
      setAdjust(false)
      start.current = null
    }
    // During a native move GTK can receive the crossing instead of the web page.
    window.addEventListener('fox-mini-leave', leave)
    window.addEventListener('blur', leave)
    return () => {
      window.removeEventListener('fox-mini-leave', leave)
      window.removeEventListener('blur', leave)
    }
  }, [])
  return (
    <section
      className={hovered ? 'micro hovered' : 'micro'}
      aria-label="Мини-плеер"
      onPointerEnter={(e) => { if (!e.buttons) setHovered(true) }}
      onMouseDownCapture={() => { moved.current = false }}
      onPointerDownCapture={(e) => {
        moved.current = false
        start.current = null
        if (e.button !== 0 || (e.target as Element).closest('input, .transparency')) return
        start.current = { x: e.clientX, y: e.clientY }
      }}
      onPointerMoveCapture={(e) => {
        // The compositor can consume pointerup during a system move. WebKit
        // may only send mouse events until after the next button release.
        if (!e.buttons) {
          start.current = null
          moved.current = false
        }
        if (!moved.current) {
          const inside = e.clientX >= 0 && e.clientY >= 0 &&
            e.clientX < window.innerWidth && e.clientY < window.innerHeight
          if (inside !== hovered) setHovered(inside)
        }
        const origin = start.current
        if (!origin || !(e.buttons & 1)) return
        if (Math.hypot(e.clientX - origin.x, e.clientY - origin.y) < 4) return
        start.current = null
        moved.current = true
        setHovered(false)
        setAdjust(false)
        cmd('mini-drag')
      }}
      onPointerUpCapture={() => { start.current = null }}
      onPointerCancel={() => { start.current = null }}
      onClickCapture={(e) => {
        if (moved.current && e.detail) {
          e.preventDefault()
          e.stopPropagation()
        }
      }}
      onPointerLeave={(e) => {
        setHovered(false)
        if (!e.buttons) setAdjust(false)
      }}
      onMouseLeave={() => setHovered(false)}
    >
      <div className="micro-art" style={{ opacity: 1 - transparency / 100 }}>{cover}</div>
      <div className="micro-overlay">
        <div className="micro-tools row">
          <button
            className="icon"
            title="Прозрачность"
            aria-label="Прозрачность"
            aria-expanded={adjust}
            onClick={() => setAdjust(!adjust)}
          >
            <I name="opacity" size={17} />
          </button>
          {actions}
        </div>
        {adjust ? (
          <Transparency value={transparency} change={setTransparency} />
        ) : (
          <div className="details">
            <b>{title}</b>
            <span>{artist}</span>
          </div>
        )}
        {controls}
        {progress}
      </div>
    </section>
  )
}
