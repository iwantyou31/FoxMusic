import React, { useId, useLayoutEffect, useRef, useState } from 'react'
import { I } from './icons'

// Keep focus on the trigger so the editable picker also accepts new collection names.
export function Choice({ label, value, options, change, editable = false }: {
  label: string
  value: string
  options: string[]
  change: (value: string) => void
  editable?: boolean
}) {
  const id = useId()
  const box = useRef<HTMLDivElement>(null)
  const list = useRef<HTMLDivElement>(null)
  const [open, setOpen] = useState(false)
  const [index, highlight] = useState(0)
  const [query, search] = useState('')
  const items = query ? options.filter((o) => o.toLowerCase().includes(query)) : options
  const visible = open && items.length > 0
  const current = Math.min(index, items.length - 1)

  function toggle() {
    search('')
    highlight(Math.max(0, options.indexOf(value)))
    setOpen(!visible)
  }
  function choose(item: string) {
    change(item)
    setOpen(false)
    search('')
  }
  useLayoutEffect(() => {
    if (!visible) return
    const root = box.current!
    const menu = list.current!
    if (!menu.matches(':popover-open')) menu.showPopover()
    function place() {
      const rect = root.getBoundingClientRect()
      const below = window.innerHeight - rect.bottom - 12
      const above = rect.top - 12
      const up = below < Math.min(items.length * 42 + 12, 258) && above > below
      Object.assign(menu.style, {
        left: rect.left + 'px',
        width: rect.width + 'px',
        top: up ? 'auto' : rect.bottom + 6 + 'px',
        bottom: up ? window.innerHeight - rect.top + 6 + 'px' : 'auto',
        maxHeight: Math.min(258, Math.max(50, up ? above : below)) + 'px',
      })
    }
    function outside(e: Event) {
      if (!root.contains(e.target as Node)) setOpen(false)
    }
    place()
    window.addEventListener('resize', place)
    document.addEventListener('pointerdown', outside, true)
    document.addEventListener('scroll', outside, true)
    return () => {
      window.removeEventListener('resize', place)
      document.removeEventListener('pointerdown', outside, true)
      document.removeEventListener('scroll', outside, true)
    }
  }, [visible, items.length])
  useLayoutEffect(() => {
    if (visible) list.current?.children[current]?.scrollIntoView({ block: 'nearest' })
  }, [visible, current])

  const trigger = {
    role: 'combobox',
    'aria-label': label,
    'aria-expanded': visible,
    'aria-controls': visible ? id : undefined,
    'aria-activedescendant': visible ? id + '-' + current : undefined,
    onKeyDown(e: React.KeyboardEvent) {
      if (e.key === 'Escape') {
        setOpen(false)
        if (visible) e.stopPropagation()
        return
      }
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        if (!visible) return toggle()
        highlight((current + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length)
      } else if (visible && (e.key === 'Enter' || (!editable && e.key === ' '))) {
        e.preventDefault()
        choose(items[current])
      } else if (visible && !editable && (e.key === 'Home' || e.key === 'End')) {
        e.preventDefault()
        highlight(e.key === 'Home' ? 0 : items.length - 1)
      }
    },
  }
  return (
    <div className={'choice' + (editable ? ' editable' : '')} ref={box}
      onBlur={(e) => { if (!e.currentTarget.contains(e.relatedTarget)) setOpen(false) }}>
      {editable ? (
        <>
          <input {...trigger} value={value} placeholder={label} autoComplete="off"
            aria-autocomplete="list"
            onClick={() => { if (!visible) toggle() }}
            onChange={(e) => {
              const next = e.target.value
              change(next)
              highlight(0)
              search(next.toLowerCase())
              setOpen(true)
            }} />
          <button type="button" className="choice-arrow" tabIndex={-1}
            aria-label="Список подборок"
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => { box.current?.querySelector('input')?.focus(); toggle() }}>
            <I name="chevron" size={17} />
          </button>
        </>
      ) : (
        <button {...trigger} type="button" className="choice-trigger between" onClick={toggle}>
          {value}<I name="chevron" size={17} />
        </button>
      )}
      {visible && (
        <div ref={list} id={id} role="listbox" aria-label={label} className="choice-list"
          popover="manual" onMouseDown={(e) => e.preventDefault()}>
          {items.map((item, i) => (
            <div key={item} role="option" aria-selected={item === value} id={id + '-' + i}
              className={'between' + (i === current ? ' highlighted' : '')}
              onMouseEnter={() => highlight(i)} onClick={() => choose(item)}>
              <span>{item}</span>
              {item === value && <I name="check" size={16} />}
            </div>
          ))}
        </div>
      )}
    </div>
  )
}
