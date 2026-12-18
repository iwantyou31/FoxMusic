import React from 'react'
export function Landscape() {
  return (
    <svg className="art" viewBox="0 0 480 480" role="img" aria-label="Лиса на закате">
      <defs>
        <linearGradient id="sky" x2="0" y2="1">
          <stop stopColor="#261e36" />
          <stop offset=".27" stopColor="#9b4152" />
          <stop offset=".57" stopColor="#ff8956" />
          <stop offset=".72" stopColor="#ffbf70" />
          <stop offset="1" stopColor="#482733" />
        </linearGradient>
        <linearGradient id="sun" x2="0" y2="1">
          <stop stopColor="#fff5be" />
          <stop offset="1" stopColor="#ffb053" />
        </linearGradient>
        <radialGradient id="halo">
          <stop stopColor="#ff9931" stopOpacity=".85" />
          <stop offset="1" stopColor="#ff8430" stopOpacity="0" />
        </radialGradient>
        <path
          id="pine"
          d="M0 0 -7 25 -3 24 -13 45 -7 42 -18 66 -11 62 -22 88 -2 83 -2 100 2 100 2 83 21 89 10 62 17 66 6 42 13 45 3 24 7 25Z"
        />
      </defs>
      <path fill="url(#sky)" d="M0 0H480V480H0Z" />
      {Array.from({ length: 65 }, (_, i) => (
        <circle
          key={i}
          cx={(i * 173) % 478}
          cy={10 + ((i * i * 31) % 171)}
          r={i % 9 === 0 ? 1.4 : 0.75}
          fill="#ffe1c1"
          opacity=".62"
        />
      ))}
      <circle cx="265" cy="222" r="220" fill="url(#halo)" />
      <circle cx="265" cy="222" r="94" fill="url(#sun)" />
      <path
        fill="#ffc689"
        opacity=".42"
        d="M0 153 126 170 46 167 177 185 0 175ZM480 113 296 137 480 122ZM480 200 310 218 430 214 245 230 480 222Z"
      />
      <path
        fill="#d55c46"
        d="M0 207 92 244 140 218 224 279 274 265 298 271 415 199 480 218V365H0Z"
      />
      <path
        fill="#9c3940"
        d="M0 186 45 213 63 210 137 266 163 257 262 308 394 239 420 252 480 209V360H0Z"
      />
      <path fill="#5b293b" d="M0 252 240 328 275 326 404 289 480 241V430H0Z" />
      <path fill="#ef855d" d="M65 327 386 326 291 333 334 336 213 353 324 371 150 359Z" />
      <path
        fill="#ffca77"
        d="M188 329H323L218 333 288 337 228 338 262 341 167 346 234 339 209 336 244 332Z"
      />
      {[0, 1, 2].map((j) => (
        <g key={j} fill={['#56263a', '#311e30', '#191520'][j]}>
          {Array.from({ length: 29 }, (_, i) => {
            let x = i * 18,
              h = (Math.abs(x - 244) / 220) ** 2 * (40 + j * 50) + 10 + ((i * 7) % 26)
            return (
              <use
                key={i}
                href="#pine"
                transform={`translate(${x} ${355 + j * 53 - h - Math.abs(x - 240) * 0.17}) scale(${h / 100})`}
              />
            )
          })}
          <path d={`M0 ${288 + j * 45} Q230 ${390 + j * 62} 480 ${294 + j * 45} V480H0Z`} />
        </g>
      ))}
      <path
        fill="#14111b"
        d="M0 378 144 370 200 350 249 353 284 349 320 359 302 370 272 376 263 400 225 409 226 439 197 480H0Z"
      />
      <path
        fill="#211626"
        d="M247 351Q226 362 199 351L178 361Q194 336 223 336Q218 319 236 300L241 284 234 272 233 248 249 260 263 260 277 248 276 271 290 277 275 284 260 289 252 308 262 350Z"
      />
      <path
        fill="#ee6137"
        d="M230 338Q226 313 242 304L245 284 236 268 234 251 249 264 265 262 275 251 274 270 285 277 270 283 258 286 248 305 255 341 237 335Z"
      />
      <path
        fill="#ffcc84"
        d="M257 280 282 278 269 284 257 290 249 312 247 293ZM180 359Q193 341 205 341L202 346 210 346 199 351Z"
      />
      <path fill="#231520" d="M251 268 266 271 269 275 263 275Z" />
    </svg>
  )
}
