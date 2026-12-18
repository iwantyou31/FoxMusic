import React, { useState } from 'react'
import { cmd, Data } from './bridge'
const flat = Array(10).fill(0) as number[]
export function Equalizer({ s, pref }: { s: Data; pref: (v: Data) => void }) {
  const { prefs } = s
  const [gains, set] = useState<number[]>(prefs.gains || flat),
    [name, rename] = useState('')
  function select(g: number[]) {
    set(g)
    pref({ gains: g })
  }
  const presets: Record<string, number[]> = {
    'Усиление баса': [6, 5, 4, 2, 0, 0, 0, 0, 0, 0],
    'Высокие частоты': [0, 0, 0, 0, 0, 1, 2, 3, 5, 6],
    ...prefs.presets,
  }
  return (
    <div id="eq" className="panel stack">
      <div className="between">
        <h3>Эквалайзер</h3>
        <span className={s.eq ? 'active' : 'dim'}>{s.eq ? 'Включён' : 'Выключен'}</span>
      </div>
      <p>
        Применяется к текущему потоку Spotify. При смене выхода фильтр может отключиться. Для защиты
        от перегрузки громкость снижается с учётом усиления.
      </p>
      <div className="wrap row">
        {Object.entries(presets).map(([k, v]) => (
          <button key={k} className="secondary" onClick={() => select(v)}>
            {k}
          </button>
        ))}
        <button
          onClick={() => {
            select(flat)
            cmd('eq')
          }}
        >
          Сбросить
        </button>
      </div>
      <div className="bands">
        {['31', '62', '125', '250', '500', '1к', '2к', '4к', '8к', '16к'].map((f, i) => (
          <label key={i}>
            <span>
              {gains[i] > 0 ? '+' : ''}
              {gains[i]}
            </span>
            <input
              aria-label={f + ' Гц'}
              type="range"
              min={-12}
              max={12}
              value={gains[i]}
              onChange={(e) => set(gains.map((v, j) => (j === i ? +e.target.value : v)))}
              style={{ backgroundSize: ((gains[i] + 12) * 100) / 24 + '% 100%' }}
            />
            <small>{f}</small>
          </label>
        ))}
      </div>
      <div className="row wrap">
        <input
          placeholder="Название пресета"
          value={name}
          onChange={(e) => rename(e.target.value)}
          maxLength={48}
        />
        <button
          className="secondary"
          disabled={!name.trim()}
          onClick={() => {
            pref({ presets: { ...prefs.presets, [name.trim()]: gains }, gains })
            rename('')
          }}
        >
          Сохранить
        </button>
      </div>
      <div className="row wrap">
        <button
          className="primary"
          onClick={() => {
            select(gains)
            cmd('eq', { gains })
          }}
        >
          Применить и включить
        </button>
        <button disabled={!s.eq} onClick={() => cmd('eq')}>
          Отключить
        </button>
      </div>
    </div>
  )
}
