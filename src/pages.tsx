import React, { useState } from 'react'
import { Data, cmd, format, modes } from './bridge'
import { I } from './icons'
import { AudioSource } from './visualizer'
import { Equalizer } from './eq'
import { Transparency } from './mini'
import { Choice } from './choice'
import { Discord } from './discord'
import { Appearance } from './appearance'
function duration(ms = 0) {
  const minutes = Math.floor(ms / 60000)
  return minutes < 1
    ? Math.floor(ms / 1000) + ' с'
    : (minutes >= 60 ? Math.floor(minutes / 60) + ' ч ' : '') + (minutes % 60) + ' мин'
}
export function Pages({
  page,
  s,
  pref,
  period,
  periodSet,
  notify,
}: {
  page: number
  s: Data
  pref: (v: Data) => void
  period: number
  periodSet: (i: number) => void
  notify: (s: string) => void
}) {
  const [group, select] = useState('Избранное'),
    [text, set] = useState(''),
    [filter, search] = useState(''),
    [all, show] = useState(false)
  const library = page === 1,
    p = s.player,
    prefs = s.prefs
  const canOpen = p.CanControl && p.OpenUri
  if (page <= 2) {
    const groups = Array.from(
      new Set<string>(['Избранное', ...s.library.map((t: Data) => t.collection)]),
    )
    const list: Data[] = (library ? s.library : s.history).filter(
      (t: Data) =>
        (!library || all || t.collection === group) &&
        [t.artist, t.title, t.album, t.uri].join(' ').toLowerCase().includes(filter.toLowerCase()),
    )
    function add(value: string) {
      if (!group.trim()) return notify('Укажите название подборки')
      cmd('add', { text: value, collection: group })
      set('')
      show(false)
    }
    return (
      <>
        {library && (
          <div className="panel stack">
            <h3>Сохранить в подборку</h3>
            <div className="row wrap">
              <Choice
                label="Подборка"
                editable
                value={group}
                options={groups}
                change={(name) => {
                  select(name)
                  show(false)
                }}
              />
              <label className="file">
                Импорт TXT
                <input
                  type="file"
                  accept=".txt,text/plain"
                  onChange={async (e) => {
                    const f = e.currentTarget.files?.[0]
                    e.currentTarget.value = ''
                    if (!f) return
                    if (f.size > 2000000) return notify('Файл больше 2 МБ')
                    try {
                      add(await f.text())
                    } catch {
                      notify('Не удалось прочитать файл')
                    }
                  }}
                />
              </label>
            </div>
            <div className="row wrap">
              <input
                className="grow"
                placeholder="Spotify URI, ссылка или Исполнитель - Трек"
                value={text}
                onChange={(e) => set(e.target.value)}
              />
              {/^(spotify:|https:\/\/open\.spotify\.com\/)/.test(text.trim()) && (
                <button
                  className="secondary"
                  disabled={!canOpen}
                  onClick={() => cmd('open', { text })}
                >
                  Открыть
                </button>
              )}
              <button className="primary" disabled={!text.trim()} onClick={() => add(text)}>
                <I name="plus" size={18} />
                Сохранить
              </button>
            </div>
            <p>
              В TXT укажите по одной композиции или ссылке на строку. Для записей без URI откроется
              поиск в Spotify. Каталог и плейлисты аккаунта требуют доступа к Spotify Web API.
            </p>
          </div>
        )}
        <div className="row wrap">
          <input
            type="search"
            className="grow"
            placeholder="Найти по названию или исполнителю"
            value={filter}
            onChange={(e) => search(e.target.value)}
          />
          {library ? (
            <button
              className="secondary"
              disabled={!filter.trim() || !canOpen}
              onClick={() => cmd('search', { text: filter })}
            >
              <I name="search" size={17} />
              Искать в Spotify
            </button>
          ) : (
            <button className="secondary" onClick={() => cmd('load', { period })}>
              Обновить
            </button>
          )}
        </div>
        {library && (
          <div className="row wrap tabs">
            <button className={all ? 'active' : ''} onClick={() => show(true)}>
              Все
            </button>
            {groups.map((g) => (
              <button
                key={g}
                className={!all && g === group ? 'active' : ''}
                onClick={() => {
                  select(g)
                  show(false)
                }}
              >
                {g}
              </button>
            ))}
          </div>
        )}
        {!canOpen && <p>Для открытия ссылок нужен подключённый Spotify с поддержкой OpenUri.</p>}
        {list.map((t) => (
          <div key={t.id} className="row item">
            <button
              className="icon secondary"
              disabled={!canOpen}
              title={t.uri ? 'Открыть в Spotify' : 'Искать в Spotify'}
              onClick={() =>
                cmd(t.uri ? 'open' : 'search', { text: t.uri || t.artist + ' ' + t.title })
              }
            >
              <I name={t.uri ? 'out' : 'search'} size={18} />
            </button>
            <div className="details">
              <b title={t.title}>{t.title}</b>
              <span>{[t.artist, t.album].filter(Boolean).join(' · ') || t.collection}</span>
            </div>
            {library ? (
              <>
                <small>{t.collection}</small>
                <button
                  aria-label="Удалить из подборки"
                  className="icon"
                  onClick={() => cmd('delete', { id: t.id })}
                >
                  <I name="close" size={17} />
                </button>
              </>
            ) : (
              <small>
                {new Date(1000 * t.last).toLocaleString('ru-RU')} · {format(t.ms / 1000)}
              </small>
            )}
          </div>
        ))}
        {!list.length && (
          <div className="empty">
            <I name={library ? 'music' : 'history'} size={39} />
            <h3>
              {filter ? 'Совпадений нет' : library ? 'Здесь пока нет музыки' : 'История пока пуста'}
            </h3>
            <p>
              {library
                ? 'Добавьте ссылку или отметьте трек на главной.'
                : 'Здесь появятся треки, прослушанные при открытом FoxMusic.'}
            </p>
          </div>
        )}
      </>
    )
  }
  if (page === 3) {
    const { total, artists = [], tracks = [], chart = [] } = s.stats
    const peak = Math.max(1, ...chart.map((d: Data) => d.ms))
    return (
      <>
        <div className="tabs row wrap">
          {['Сегодня', '7 дней', '30 дней', '365 дней', 'Всё время'].map((name, i) => (
            <button key={i} className={period === i ? 'active' : ''} onClick={() => periodSet(i)}>
              {name}
            </button>
          ))}
          <button onClick={() => cmd('load', { period })}>Обновить</button>
        </div>
        <div className="metrics">
          {[duration(total?.ms), total?.count || 0, total?.artists || 0].map((n, i) => (
            <div className="panel" key={i}>
              <p>{['Время', 'Прослушивания', 'Исполнители'][i]}</p>
              <h2>{n}</h2>
            </div>
          ))}
        </div>
        <div className="panel">
          <h3>Время прослушивания</h3>
          {!chart.length ? (
            <div className="empty">За этот период данных нет</div>
          ) : (
            <div className="chart">
              {chart.map((d: Data) => (
                <div key={d.x} title={d.x + ' · ' + duration(d.ms)}>
                  <i style={{ height: Math.max(3, (100 * d.ms) / peak) + '%' }} />
                  <small>{d.x}</small>
                </div>
              ))}
            </div>
          )}
        </div>
        <div className="ranks">
          {[artists, tracks].map((data, i) => (
            <div className="panel" key={i}>
              <h3>{i ? 'Популярные треки' : 'Любимые исполнители'}</h3>
              {data.map((t: Data, j: number) => (
                <div className="row item" key={j}>
                  <small>{j + 1}</small>
                  <div className="details">
                    <b>{(i ? t.title : t.artist) || 'Без исполнителя'}</b>
                    <span>
                      {i ? t.artist + ' · ' : ''}
                      {duration(t.ms)}
                    </span>
                  </div>
                  <b className="active">×{t.count}</b>
                </div>
              ))}
            </div>
          ))}
        </div>
      </>
    )
  }
  return (
    <>
      <div className="panel stack">
        <h3>Приложение</h3>
        {Object.entries({
          auto: 'Запускать при входе в систему',
          spotifyBackground: 'Запускать Spotify в фоне вместе с FoxMusic',
          tray: 'При закрытии сворачивать в трей',
          eco: 'Экономия энергии',
        }).map(([k, label]) => (
          <label key={k} className="between">
            {label}
            <input
              type="checkbox"
              aria-label={label}
              checked={!!prefs[k]}
              disabled={k === 'tray' && !s.trayAvailable}
              onChange={(e) => pref({ [k]: e.target.checked })}
            />
          </label>
        ))}
        <p>Включите «При закрытии сворачивать» в Spotify. При автоматическом запуске FoxMusic закроет окно Spotify после подключения. Если настройка не подтверждена, FoxMusic только свернёт окно.</p>
        <p>В режиме экономии ограничивается частота визуализации и отключаются переходы.</p>
      </div>
      <Appearance {...{ s, pref, notify }} />
      <div className="panel stack">
        <h3>Мини-плеер</h3>
        <label className="between">
          Закреплять поверх окон при открытии
          <input type="checkbox" checked={prefs.miniPinned !== false}
            onChange={(e) => pref({ miniPinned: e.target.checked })} />
        </label>
        <Transparency value={prefs.miniTransparency}
          change={(miniTransparency) => pref({ miniTransparency })} />
        <p>Потяните за обложку, чтобы переместить окно. Наведите курсор для управления музыкой.</p>
      </div>
      <Discord s={s} pref={pref} />
      <div className="panel stack" id="visual-settings">
        <h3 className="between">
          Визуализатор
          <button
            className="scope-toggle"
            aria-pressed={prefs.mode !== 4}
            aria-label="Визуализатор"
            title={prefs.mode === 4 ? 'Включить' : 'Выключить'}
            onClick={() =>
              pref(
                prefs.mode === 4
                  ? { mode: prefs.lastMode ?? 0 }
                  : { mode: 4, lastMode: prefs.mode },
              )
            }
          >
            <i aria-hidden="true" />
          </button>
        </h3>
        <p>Музыка оживляет фон главного экрана и полноэкранного плеера.</p>
        {prefs.mode !== 4 && (
          <AudioSource
            active={p.PlaybackStatus === 'Playing'}
            online={p.status === 'online'}
            prefs={prefs}
            audio={s.audio}
            choices={s.audioChoices}
            selected={s.audioSelected}
          />
        )}
        <div className="between">
          Режим
          <Choice label="Режим визуализации" options={modes} value={modes[prefs.mode]}
            change={(value) => {
              const mode = modes.indexOf(value)
              pref({ mode, lastMode: mode === 4 ? prefs.mode : mode })
            }} />
        </div>
        {(
          [
            ['sensitivity', 'Чувствительность, %', 10, 240],
            ['smooth', 'Плавность, %', 0, 95],
            ['bands', 'Полосы', 12, 96],
            ['fps', 'Кадров в секунду', 10, 60],
          ] as const
        ).map(([k, label, min, max]) => (
          <label className="setting" key={k}>
            {label}
            <input
              type="range"
              min={min}
              max={max}
              style={{ backgroundSize: ((prefs[k] - min) / (max - min)) * 100 + '% 100%' }}
              value={prefs[k]}
              onChange={(e) => pref({ [k]: +e.target.value })}
            />
            <span>{prefs[k]}</span>
          </label>
        ))}
      </div>
      <Equalizer {...{ s, pref }} />
      <div className="panel stack">
        <h3>Управление Spotify</h3>
        <p>
          MPRIS · {p.status === 'online' ? 'подключено' : 'нет соединения'}. Smart Shuffle
          управляется в Spotify. Положение поверх окон зависит от KWin.
        </p>
        <div className="row wrap">
          {(p.Raise || p.managedSpotify) && <button className="secondary" onClick={() => cmd('Raise')}>
            Открыть Spotify
          </button>}
          <button className="secondary" onClick={() => cmd('exit')}>
            Закрыть FoxMusic
          </button>
          <button className="secondary" disabled={!p.Quit} onClick={() => cmd('both')}>
            Завершить оба клиента
          </button>
        </div>
        {!p.Quit && <p>Spotify не объявляет возможность завершения через MPRIS.</p>}
      </div>
    </>
  )
}
