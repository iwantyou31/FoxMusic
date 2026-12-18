import React, { useEffect, useState } from 'react'
import { cmd, Data, format } from './bridge'
import { FoxLogo, I } from './icons'

const statuses: Record<string, string> = {
  off: 'Показ выключен',
  connecting: 'Подключаемся к Discord…',
  waiting: 'Ждём настольный Discord. Повторим подключение автоматически.',
  handshake: 'Discord не подтвердил подключение. Проверьте Application ID.',
  idle: 'Discord подключён · карточка скрыта',
  sent: 'Discord принял карточку',
  rejected: 'Discord отклонил карточку. Проверьте ID и параметры статуса.',
}
const options = {
  discordCover: 'Обложка трека',
  discordAlbum: 'Название альбома',
  discordProgress: 'Время воспроизведения',
  discordHidePaused: 'Скрывать на паузе',
  discordLink: 'Кнопка «Открыть в Spotify»',
}

function Timeline({ player }: { player: Data }) {
  const [now, setNow] = useState(performance.now())
  useEffect(() => {
    const timer = setInterval(() => setNow(performance.now()), 1000)
    return () => clearInterval(timer)
  }, [])
  const length = player.Metadata['mpris:length'] / 1e6
  const elapsed = Math.max(0, now - player.stamp) / 1000
  const position = Math.min(length, player.Position / 1e6 + elapsed * (player.Rate || 1))
  return (
    <div className="row rpc-time">
      {format(position)}
      <span><i style={{ width: (100 * position) / length + '%' }} /></span>
      {format(length)}
    </div>
  )
}

function Preview({ s, text }: { s: Data; text: string }) {
  const { player, prefs } = s
  const m = player.Metadata || {}
  const playing = player.PlaybackStatus === 'Playing'
  const paused = player.PlaybackStatus === 'Paused'
  const visible = player.status === 'online' && m['xesam:title'] &&
    (playing || (paused && !prefs.discordHidePaused))
  const cover = prefs.discordCover && s.art?.url === m['mpris:artUrl'] && s.art?.data
  const state = [m['xesam:artist']?.join(', '), prefs.discordAlbum && m['xesam:album'], text.trim()]
    .filter(Boolean).join(' · ')
  const hasLink = /^(?:spotify:(track|episode):|https:\/\/open\.spotify\.com\/(?:intl-[^/]+\/)?(?:track|episode)\/)[a-zA-Z0-9]{22}(?:[?#/]|$)/.test(m['xesam:url']) ||
    /^\/com\/spotify\/(track|episode)\/[a-zA-Z0-9]{22}$/.test(m['mpris:trackid'])
  return (
    <div className="rpc-card">
      <small>Предпросмотр</small>
      <div className="row">
        <div className="rpc-art">
          {visible && cover ? (
            <><img src={cover} alt="" /><span><FoxLogo size={19} /></span></>
          ) : <FoxLogo size={45} />}
        </div>
        <div className="rpc-lines">
          {visible ? (
            <>
              <small>Слушает FoxMusic</small>
              <b>{paused && 'Пауза · '}{m['xesam:title']}</b>
              <span title={state}>{state}</span>
            </>
          ) : (
            <>
              <b>FoxMusic</b>
              <p>{paused ? 'На паузе карточка скрыта' : 'Включите трек в Spotify'}</p>
            </>
          )}
        </div>
      </div>
      {visible && playing && prefs.discordProgress && player.Position != null &&
        m['mpris:length'] > player.Position && <Timeline player={player} />}
      {visible && prefs.discordLink && hasLink &&
        <span className="rpc-link">Открыть в Spotify <I name="out" size={14} /></span>}
    </div>
  )
}

export function Discord({ s, pref }: { s: Data; pref: (changes: Data) => void }) {
  const { prefs } = s
  const [text, setText] = useState<string>(prefs.discordText)
  const [id, setId] = useState<string>(prefs.discordId)
  useEffect(() => setId(prefs.discordId), [prefs.discordId])
  useEffect(() => setText(prefs.discordText), [prefs.discordText])
  const valid = /^[1-9]\d{16,19}$/.test(id) && BigInt(id) <= 18446744073709551615n
  const enabled = !!prefs.discord
  const status = enabled && s.discordStatus !== 'off' ? s.discordStatus || 'connecting' :
    enabled ? 'connecting' : 'off'
  return (
    <div id="discord-settings" className="panel stack">
      <h3 className="between">
        Discord Rich Presence
        <button className="scope-toggle" aria-pressed={enabled} aria-label="Показывать музыку в Discord"
          disabled={!enabled && !valid}
          onClick={() => pref({ discord: !enabled, discordId: id, discordText: text.trim() })}>
          <i aria-hidden="true" />
        </button>
      </h3>
      <div>
        <strong className={status === 'sent' || status === 'idle' ? 'active' : ''} role="status">
          {statuses[status]}
        </strong>
        <p>При включении Discord получает данные текущего трека. Кто увидит карточку, зависит от настроек активности в Discord.</p>
      </div>
      <div className="row wrap">
        <input aria-label="Application ID Discord" className="grow" inputMode="numeric"
          placeholder="Application ID Discord" autoComplete="off" disabled={enabled}
          value={id} onChange={(e) => {
            const value = e.target.value.trim()
            if (/^\d{0,20}$/.test(value)) setId(value)
          }}
          onBlur={() => {
            if ((valid || !id) && prefs.discordId !== id) pref({ discordId: id })
          }} />
        <button className="secondary" onClick={() => cmd('discord-portal')}>
          Портал Discord <I name="out" size={16} />
        </button>
      </div>
      {!enabled && <p>
        {id && !valid && 'Проверьте ID. '}
        Создайте приложение FoxMusic на портале и вставьте цифры из General Information → Application ID.
        Затем включите показ. Токен и секретный ключ не нужны.
      </p>}
      <div className="rpc-grid">
        <div className="rpc-fields">
          {Object.entries(options).map(([key, label]) => (
            <label className="between" key={key}>
              {label}
              <input aria-label={label} type="checkbox" checked={!!prefs[key]}
                onChange={(e) => pref({ [key]: e.target.checked })} />
            </label>
          ))}
          <input aria-label="Подпись в Discord" placeholder="Своя подпись после исполнителя"
            maxLength={60} value={text} onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => { if (e.key === 'Enter') e.currentTarget.blur() }}
            onBlur={() => {
              if (text.trim() !== prefs.discordText) pref({ discordText: text.trim() })
            }} />
        </div>
        <Preview s={s} text={text} />
      </div>
      <p>Вид карточки зависит от клиента Discord. Кнопку перехода в Spotify видят только другие пользователи.</p>
    </div>
  )
}
