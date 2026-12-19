export type Data = Record<string, any>
declare global {
  interface Window {
    receive: (e: Data) => void
    __TAURI__?: any
    webkit?: any
  }
}
export function cmd(cmd: string, data: Data = {}) {
  const message = JSON.stringify({ cmd, ...data })
  if (window.__TAURI__) void window.__TAURI__.core.invoke('dispatch', { message })
  else window.webkit?.messageHandlers?.fox?.postMessage(message)
}
export const format = (s: number) =>
  Math.floor(s / 60) + ':' + String(Math.floor(s % 60)).padStart(2, '0')
export const names = ['Главная', 'Моя музыка', 'История', 'Статистика', 'Настройки']
export const modes = ['Спектр', 'Волна', 'Круг', 'Минимализм', 'Выключен']
export const initial = {
  displayFont: true,
  particles: true,
  mode: 0,
  bands: 48,
  sensitivity: 100,
  smooth: 65,
  fps: 30,
  eco: false,
  miniTransparency: 20,
  miniPinned: true,
  discord: false,
  discordId: '',
  discordText: '',
  discordCover: true,
  discordAlbum: true,
  discordProgress: true,
  discordHidePaused: true,
  discordLink: true,
  tray: true,
  auto: false,
  spotifyBackground: true,
  presets: {},
}
