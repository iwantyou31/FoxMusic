import React from 'react'
export function FoxLogo({ size = 37 }: { size?: number }) {
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 64 64">
      <path fill="#ff873f" d="M3 6 25 19Q32 17 39 19L61 6 55 38 32 58 9 38Z" />
      <path fill="#ffc185" d="M9 38 24 38 32 48 40 38 55 38 32 58Z" />
      <path
        fill="#19171a"
        d="M12 26 26 32 27 36 19 34Z M52 26 38 32 37 36 45 34Z M27 44H37L32 51Z"
      />
    </svg>
  )
}
const paths: Record<string, string> = {
  home: 'M3 10 12 3 21 10V21H15V14H9V21H3Z',
  music:
    'M9 17V5L21 3V15M9 8 21 6M9 17a3.5 3 0 1 1-7 0 3.5 3 0 0 1 7 0M21 15a3.5 3 0 1 1-7 0 3.5 3 0 0 1 7 0',
  history: 'M3 4V10H9M3 10A9 9 0 1 1 4 17M12 7V12L16 14',
  stats: 'M4 20V12M10 20V4M16 20V8M22 20V15',
  settings:
    'M9 3H15L16 6 19 6 22 11 20 13 21 16 17 20 14 19 12 22 7 20 7 17 3 16 2 11 5 9 5 6 8 6ZM16 12a4 4 0 1 1-8 0 4 4 0 0 1 8 0',
  mini: 'M3 5H21V19H3ZM12 11H21V19H12Z',
  full: 'M3 9V3H9M15 3H21V9M21 15V21H15M9 21H3V15',
  back: 'M19 12H5M12 5 5 12 12 19',
  heart: 'M12 21 4 13C-3 5 7 0 12 7 17 0 27 5 20 13Z',
  play: 'M6 3 21 12 6 21Z',
  pause: 'M6 4H10V20H6ZM15 4H19V20H15Z',
  stop: 'M6 5H18Q19 5 19 6V18Q19 19 18 19H6Q5 19 5 18V6Q5 5 6 5Z',
  opacity: 'M12 2C10 6 5 10 5 15a7 7 0 0 0 14 0C19 10 14 6 12 2ZM9 15a3 3 0 0 0 3 3',
  chevron: 'M6 9L12 15L18 9',
  check: 'M4 13L9 18L20 6',
  prev: 'M5 5H7V19H5ZM19 5 8 12 19 19Z',
  next: 'M19 5H17V19H19ZM5 5 16 12 5 19Z',
  stars: 'M10 3Q10.5 12 19 13Q10.5 14 10 23Q9.5 14 1 13Q9.5 12 10 3ZM19 1V8M15.5 4.5H22.5',
  shuffle:
    'M3 6H5Q8 6 11 12T18 18H21M17 14 21 18 17 22M3 18H5Q7 18 9 15M14 8Q16 6 18 6H21M17 2 21 6 17 10',
  repeat: 'M3 11V9Q3 6 6 6H20L16 2M21 13V15Q21 18 18 18H4L8 22',
  volume: 'M3 9V15H7L12 20V4L7 9ZM16 9Q19 12 16 15M19 6Q25 12 19 18',
  eq: 'M5 3V13M5 17V21M3 13H7V17H3ZM12 3V7M12 11V21M10 7H14V11H10ZM19 3V11M19 15V21M17 11H21V15H17Z',
  wave: 'M2 10V14M6 6V18M10 3V21M14 9V15M18 5V19M22 10V14',
  search: 'M17 17 22 22M19 11a8 8 0 1 1-16 0 8 8 0 0 1 16 0',
  plus: 'M4 12H20M12 4V20',
  close: 'M5 5 19 19M19 5 5 19',
  pin: 'M8 3H16L15 10 19 15H5L9 10ZM12 15V22',
  disc: 'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0M15 12a3 3 0 1 1-6 0 3 3 0 1 1 6 0',
  tray: 'M4 12H20',
  out: 'M6 18 19 5M8 5H19V16',
}
export function I({
  name,
  size = 21,
  fill = false,
}: {
  name: string
  size?: number
  fill?: boolean
}) {
  return (
    <svg
      aria-hidden="true"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill={fill || ['play', 'pause', 'next', 'prev', 'stop'].includes(name) ? 'currentColor' : 'none'}
      stroke="currentColor"
      strokeWidth={['play', 'pause', 'next', 'prev'].includes(name) ? 1 : 1.75}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={paths[name]} />
    </svg>
  )
}
