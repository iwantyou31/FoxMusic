import React, { useEffect, useRef, useState } from 'react'
import { createRoot } from 'react-dom/client'
import { Landscape } from './art'
import { I } from './icons'
import { cmd, Data, format, names, initial } from './bridge'
import { smoothWheel } from './scroll'
import { Pages } from './pages'
import { MiniPlayer } from './mini'
import { Visualizer, frame } from './visualizer'

function Icon({
  name,
  label,
  run,
  active = false,
  disabled = false,
  size,
  extra = '',
}: {
  name: string
  label: string
  run: () => void
  active?: boolean
  disabled?: boolean
  size?: number
  extra?: string
}) {
  return (
    <button
      aria-label={label}
      title={label}
      className={'icon ' + extra + (active ? ' active' : '')}
      onClick={run}
      disabled={disabled}
    >
      <I name={name} size={size} fill={active && name === 'heart'} />
    </button>
  )
}
function Range({
  label,
  value,
  max,
  onChange,
  disabled,
}: {
  label: string
  value: number
  max: number
  onChange: (n: number) => void
  disabled: boolean
}) {
  const [draft, set] = useState<number>()
  const timer = useRef<number>(0)
  useEffect(() => () => clearTimeout(timer.current), [])
  return (
    <input
      type="range"
      min={0}
      max={max || 1}
      aria-label={label}
      disabled={disabled}
      value={draft ?? value}
      style={{ backgroundSize: (100 * (draft ?? value)) / (max || 1) + '% 100%' }}
      onChange={(e) => {
        const n = +e.target.value
        set(n)
        clearTimeout(timer.current)
        timer.current = window.setTimeout(() => {
          onChange(n)
          set(undefined)
        }, 160)
      }}
    />
  )
}
function Progress({ p }: { p: Data }) {
  const [now, set] = useState(performance.now())
  const length = (p.Metadata?.['mpris:length'] || 0) / 1e6
  const playing = p.PlaybackStatus === 'Playing'
  useEffect(() => {
    set(performance.now())
    if (playing) {
      let timer = setInterval(() => set(performance.now()), 500)
      return () => clearInterval(timer)
    }
  }, [p])
  const seconds = Math.min(
    length,
    (p.Position || 0) / 1e6 + (playing ? Math.max(0, now - p.stamp) / 1000 : 0),
  )
  return (
    <div className="progress">
      <Range
        label="Позиция"
        value={seconds}
        max={length}
        disabled={
          !p.CanControl || !p.CanSeek || !(p.Seek || p.SetPosition) || !length || p.Position == null
        }
        onChange={(n) => cmd('position', { value: n * 1e6 })}
      />
      <div className="between">
        <span>{p.Position != null ? format(seconds) : '–:––'}</span>
        <span>{length ? format(length) : '–:––'}</span>
      </div>
    </div>
  )
}
function palette(img: HTMLImageElement) {
  const ctx = document.createElement('canvas').getContext('2d')!
  ctx.drawImage(img, 0, 0, 24, 24)
  const data = ctx.getImageData(0, 0, 24, 24).data
  let r = 0,
    g = 0,
    b = 0,
    w = 0
  for (let i = 0; i < data.length; i += 4) {
    const a =
      Math.max(data[i], data[i + 1], data[i + 2]) - Math.min(data[i], data[i + 1], data[i + 2]) + 1
    r += data[i] * a
    g += data[i + 1] * a
    b += data[i + 2] * a
    w += a
  }
  document.documentElement.style.setProperty(
    '--tone',
    [r / w, g / w, b / w].map(Math.round).join(','),
  )
}
function App() {
  const [s, update] = useState<Data>({
    player: {},
    prefs: initial,
    library: [],
    history: [],
    stats: {},
  })
  const [page, go] = useState(0),
    [mode, modeSet] = useState('normal'),
    [pin, pinSet] = useState(false),
    [pinBusy, setPinBusy] = useState(false),
    [hidden, hide] = useState(false)
  const [toast, notify] = useState(''),
    [period, periodSet] = useState(2)
  const [smartBusy, setSmartBusy] = useState(false)
  const smartHelp = useRef<HTMLDialogElement>(null)
  const mini = mode === 'mini',
    full = mode === 'full',
    home = page === 0 || full
  const p = s.player,
    prefs = s.prefs,
    m = p.Metadata || {},
    online = p.status === 'online',
    playing = p.PlaybackStatus === 'Playing'
  const title = m['xesam:title'],
    artist = m['xesam:artist']?.join(', '),
    album = m['xesam:album'],
    art = m['mpris:artUrl'] === s.art?.url && s.art?.data
  const id = m['mpris:trackid']?.split('/').pop()
  const text = m['xesam:url'] || (/^[a-zA-Z0-9]{22}$/.test(id) ? 'spotify:track:' + id : '')
  const saved = s.library.find(
    (t: Data) => t.title === title && t.artist === (artist || '') && t.collection === 'Избранное',
  )
  const status = online
    ? 'Подключено'
    : ({ absent: 'Клиент закрыт', bus: 'Нет доступа к D-Bus', waiting: 'Ожидание MPRIS' } as Data)[
        p.status
      ] || 'Подключение…'
  function pref(changes: Data) {
    const prefs = { ...s.prefs, ...changes }
    update((v) => ({ ...v, prefs }))
    cmd('prefs', { prefs })
  }
  function size(next: string) {
    if (full) cmd('normal')
    if (mini) {
      if (pin || pinBusy) cmd('unpin')
      pinSet(false)
      setPinBusy(false)
      cmd('large')
    }
    if (next !== 'normal') cmd(next)
    if (next === 'mini' && prefs.miniPinned !== false) {
      setPinBusy(true)
      cmd('pin')
    }
    modeSet(next)
  }
  useEffect(() => {
    window.receive = (e) => {
      if (e.frame) {
        frame(e.frame)
        return
      }
      if (e.smartShuffle) {
        setSmartBusy(false)
        if (e.smartShuffle === 'manual') {
          smartHelp.current?.showModal()
        } else {
          notify(
            e.smartShuffle === 'already'
              ? 'Умное перемешивание уже включено в Spotify'
              : 'Команда отправлена. Проверьте значок со звёздочками в Spotify.',
          )
        }
        return
      }
      if ('pin' in e) {
        setPinBusy(false)
        if (typeof e.pin === 'boolean') pinSet(e.pin)
        return
      }
      if (e.error) {
        notify(e.error)
        return
      }
      if (e.player) e.player.stamp = performance.now()
      if (e.prefs) e.prefs = { ...initial, ...e.prefs }
      if (e.hidden !== undefined) hide(e.hidden)
      update((v) => ({ ...v, ...e }))
    }
    cmd('ready')
    const visible = () => hide(document.hidden)
    document.addEventListener('visibilitychange', visible)
    return () => document.removeEventListener('visibilitychange', visible)
  }, [])
  useEffect(() => {
    if (!art) document.documentElement.style.removeProperty('--tone')
  }, [art])
  useEffect(() => {
    if (toast) {
      const id = setTimeout(() => notify(''), 5500)
      return () => clearTimeout(id)
    }
  }, [toast])
  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && !smartHelp.current?.open && (full || mini)) size('normal')
    }
    window.addEventListener('keydown', key)
    return () => window.removeEventListener('keydown', key)
  }, [mode, pin, pinBusy])
  useEffect(() => {
    if (page < 2 || page > 3 || hidden || mini || full) return
    cmd('load', { period })
    if (!playing) return
    const id = setInterval(() => cmd('load', { period }), 30000)
    return () => clearInterval(id)
  }, [page, period, hidden, mini, full, playing])
  const viewport = useRef<HTMLElement>(null)
  useEffect(() => {
    if (viewport.current && !hidden && !prefs.eco) return smoothWheel(viewport.current)
  }, [page, mode, hidden, prefs.eco])
  const visual = (home || page === 4) && !mini && !hidden && playing && prefs.mode !== 4
  function soundSettings() {
    if (full) size('normal')
    go(4)
    requestAnimationFrame(() =>
      document.getElementById('visual-settings')?.scrollIntoView({ block: 'center' }),
    )
  }
  useEffect(() => cmd('visual', { enabled: visual }), [visual])
  const cover = (
    <div className="cover">
      {art ? (
        <img
          className="art"
          src={art}
          onLoad={(e) => palette(e.currentTarget)}
          alt={album || 'Обложка'}
        />
      ) : (
        <Landscape />
      )}
    </div>
  )
  const controls = (
    <div className="controls row">
      {!mini && <Icon
        name="shuffle"
        label="Перемешивание"
        disabled={!p.CanControl || p.Shuffle == null}
        active={p.Shuffle}
        run={() => cmd('Shuffle')}
      />}
      {home && !mini && (
        <Icon
          name="stars"
          label={smartBusy ? 'Ищу команду в Spotify…' : 'Умное перемешивание Spotify'}
          size={19}
          extra={smartBusy ? 'smart busy' : 'smart'}
          disabled={!online || smartBusy}
          run={() => {
            setSmartBusy(true)
            cmd('smart-shuffle')
          }}
        />
      )}
      <Icon
        name="prev"
        label="Предыдущий трек"
        size={27}
        disabled={!p.CanControl || !p.Previous || !p.CanGoPrevious}
        run={() => cmd('Previous')}
      />
      <Icon
        name={playing ? 'pause' : 'play'}
        label={playing ? 'Пауза' : 'Воспроизвести'}
        size={mini ? 20 : 29}
        extra="primary"
        disabled={
          !p.CanControl ||
          !(playing ? p.CanPause && (p.PlayPause || p.Pause) : p.CanPlay && (p.PlayPause || p.Play))
        }
        run={() => cmd('toggle')}
      />
      <Icon
        name="next"
        label="Следующий трек"
        size={27}
        disabled={!p.CanControl || !p.Next || !p.CanGoNext}
        run={() => cmd('Next')}
      />
      {!mini && <div className="loop">
        <Icon
          name="repeat"
          label={
            p.LoopStatus === 'Track'
              ? 'Повтор трека'
              : p.LoopStatus === 'Playlist'
                ? 'Повтор плейлиста'
                : 'Повтор'
          }
          active={!!p.LoopStatus && p.LoopStatus !== 'None'}
          disabled={!p.CanControl || p.LoopStatus == null}
          run={() => cmd('LoopStatus')}
        />
        {p.LoopStatus === 'Track' && <small>1</small>}
      </div>}
    </div>
  )
  const compact = (
    <div className="compact row">
      {cover}
      <div className="details">
        <b>{title || 'FoxMusic'}</b>
        <span>{artist || status}</span>
      </div>
      {controls}
      <Icon
        name="out"
        label="Развернуть"
        run={() => {
          size('normal')
          go(0)
        }}
      />
    </div>
  )
  return (
    <div className={['app', mode, hidden || prefs.eco ? 'eco' : ''].join(' ')}>
      {!full && !mini && (
        <aside>
          <div className="brand row">
            <svg width="37" height="37" viewBox="0 0 64 64">
              <path fill="#ff873f" d="M3 6 25 19Q32 17 39 19L61 6 55 38 32 58 9 38Z" />
              <path fill="#ffc185" d="M9 38 24 38 32 48 40 38 55 38 32 58Z" />
              <path
                fill="#19171a"
                d="M12 26 26 32 27 36 19 34Z M52 26 38 32 37 36 45 34Z M27 44H37L32 51Z"
              />
            </svg>
            <strong>
              Fox<span>Music</span>
            </strong>
          </div>
          <nav>
            {names.map((n, i) => (
              <button
                key={i}
                title={n}
                className={page === i ? 'current' : ''}
                onClick={() => go(i)}
              >
                <I name={['home', 'music', 'history', 'stats', 'settings'][i]} />
                <span>{n}</span>
              </button>
            ))}
          </nav>
          <div className="connection">
            <div className="row">
              <i className={online ? 'ok' : ''} />
              <b>Spotify</b>
            </div>
            <small>{status}</small>
            {online
              ? p.Raise && (
                  <button onClick={() => cmd('Raise')}>
                    Открыть <I name="out" size={15} />
                  </button>
                )
              : p.status === 'absent' && <button onClick={() => cmd('launch')}>Запустить</button>}
          </div>
        </aside>
      )}
      {mini ? (
        <MiniPlayer
          title={title || 'FoxMusic'}
          artist={artist || status}
          cover={cover}
          controls={controls}
          progress={<Progress p={p} />}
          transparency={prefs.miniTransparency}
          setTransparency={(miniTransparency) => pref({ miniTransparency })}
          actions={
            <>
              <Icon
                name="pin"
                label={pinBusy ? 'Ожидание ответа окна' : pin ? 'Снять закрепление' : 'Поверх окон'}
                disabled={pinBusy}
                active={pin}
                size={17}
                run={() => {
                  cmd(pin ? 'unpin' : 'pin')
                  setPinBusy(true)
                }}
              />
              {p.Stop && (
                <Icon name="stop" label="Стоп" size={16} disabled={!p.CanControl}
                  run={() => cmd('Stop')} />
              )}
              <Icon name="full" size={16} label="Развернуть" run={() => size('normal')} />
            </>
          }
        />
      ) : (
        <main>
          {home && visual && s.audio === 'active' && <Visualizer prefs={prefs} />}
          <header className="between">
            <h2>{full ? 'FoxMusic' : names[page]}</h2>
            <div className="row">
              {!full && <Icon name="mini" label="Мини-плеер" run={() => size('mini')} />}
              <Icon
                name={full ? 'back' : 'full'}
                label={full ? 'Вернуться' : 'На весь экран'}
                run={() => size(full ? 'normal' : 'full')}
              />
              {!full && s.trayAvailable && (
                <Icon name="tray" label="Свернуть в трей" run={() => cmd('hide')} />
              )}
            </div>
          </header>
          {home ? (
            <section ref={viewport} className="listen">
              <div className="deck">
                {cover}
                <article>
                  <button
                    className="eyebrow row"
                    onClick={soundSettings}
                    title="Настройки визуализатора"
                    aria-label="Настройки визуализатора"
                  >
                    <I name="wave" size={17} />
                    {playing
                      ? 'Сейчас играет'
                      : online
                        ? title
                          ? 'На паузе'
                          : 'Готово к прослушиванию'
                        : 'Подключение к Spotify'}
                  </button>
                  <div className="between track">
                    <h1 title={title}>{title || (online ? 'Выберите трек' : 'Ждём Spotify')}</h1>
                    <Icon
                      name="heart"
                      size={25}
                      label={saved ? 'Убрать из избранного' : 'В избранное'}
                      active={!!saved}
                      disabled={!title}
                      run={() =>
                        saved
                          ? cmd('delete', { id: saved.id })
                          : cmd('add', { text, title, artist, album, collection: 'Избранное' })
                      }
                    />
                  </div>
                  <div className="artist" title={artist}>
                    {artist || (online ? 'Включите музыку в Spotify' : status)}
                  </div>
                  <div className="album row">
                    {album && (
                      <>
                        <I name="disc" size={16} />
                        <span>{album}</span>
                      </>
                    )}
                  </div>
                  <Progress p={p} />
                  {controls}
                  <div className="volume row">
                    <I name="volume" size={19} />
                    <Range
                      label="Громкость"
                      value={Math.round(100 * (p.Volume || 0))}
                      max={100}
                      disabled={!p.CanControl || p.Volume == null}
                      onChange={(n) => cmd('Volume', { value: n / 100 })}
                    />
                    <span>{p.Volume == null ? '—' : Math.round(100 * p.Volume) + '%'}</span>
                  </div>
                </article>
              </div>
            </section>
          ) : (
            <>
              <section ref={viewport} className="pages" key={page}>
                <Pages {...{ page, s, pref, period, periodSet, notify }} />
              </section>
              {compact}
            </>
          )}
        </main>
      )}
      <dialog ref={smartHelp} className="smart-help" aria-labelledby="smart-title">
        <div className="row">
          <I name="stars" />
          <h3 id="smart-title">Умное перемешивание</h3>
        </div>
        <p>Spotify не предоставил отдельную команду. Режим можно выбрать в самом Spotify.</p>
        <p>
          Включите свой плейлист и нажимайте на пересекающиеся стрелки рядом с кнопкой
          воспроизведения до появления звёздочек. Spotify добавит рекомендации в очередь.
        </p>
        <div className="row wrap">
          <button className="secondary" onClick={() => smartHelp.current?.close()}>
            Закрыть
          </button>
          {online && p.Raise && (
            <button
              className="primary"
              onClick={() => {
                smartHelp.current?.close()
                if (full) size('normal')
                cmd('Raise')
              }}
            >
              Открыть Spotify <I name="out" size={16} />
            </button>
          )}
        </div>
      </dialog>
      {toast && (
        <button className="toast" onClick={() => notify('')}>
          {toast}
          <I name="close" />
        </button>
      )}
    </div>
  )
}
createRoot(document.getElementById('root')!).render(<App />)
