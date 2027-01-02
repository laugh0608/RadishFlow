import type { KeyboardEvent, MouseEvent } from 'react'
import { plainActivation } from './workbenchKeys'

export function Materials() {
  return (
    <defs>
      <linearGradient id="pfd-metal">
        <stop stopColor="#bcd0d7" />
        <stop offset=".18" stopColor="#e8f0f2" />
        <stop offset=".35" stopColor="#fafcfc" />
        <stop offset=".7" stopColor="#e1ecef" />
        <stop offset="1" stopColor="#b4cbd3" />
      </linearGradient>
      <linearGradient id="pfd-valve" x2="0" y2="1">
        <stop stopColor="#fff" />
        <stop offset="1" stopColor="#ccdce1" />
      </linearGradient>
      <linearGradient id="pfd-liquid">
        <stop stopColor="#55b8ad" />
        <stop offset=".3" stopColor="#a6e4d8" />
        <stop offset=".7" stopColor="#70cfbe" />
        <stop offset="1" stopColor="#37a999" />
      </linearGradient>
      <linearGradient id="pfd-heat" x2=".3" y2="1">
        <stop stopColor="#fff7e6" />
        <stop offset="1" stopColor="#ffdaaf" />
      </linearGradient>
      <linearGradient id="pfd-feed" x2=".15" y2="1">
        <stop stopColor="#f0fffa" />
        <stop offset="1" stopColor="#b9e6da" />
      </linearGradient>
      <filter id="pfd-depth" x="-20%" y="-20%" width="140%" height="155%">
        <feDropShadow dx="0" dy="3" stdDeviation="3" floodColor="#264752" floodOpacity=".12" />
      </filter>
    </defs>
  )
}

export function gestures(pick: () => void, open: () => void) {
  const direct = (e: MouseEvent) => (e.target as Element).closest('[data-quick], [data-pfd-product]')
  return {
    onClick(e: MouseEvent) {
      if (e.detail > 1) return
      if (direct(e)) open()
      else pick()
    },
    onDoubleClick(e: MouseEvent) {
      // Don't open a different object if the pointer crossed a boundary.
      if (!direct(e) && e.currentTarget.getAttribute('aria-pressed') === 'true') open()
    },
    onKeyDown(e: KeyboardEvent) {
      if (e.key === 'Enter') {
        e.preventDefault()
        if (plainActivation(e.nativeEvent)) open()
      }
    },
    onKeyUp(e: KeyboardEvent) {
      // Space can pan from an SVG object. Native buttons already synthesize a click.
      if (e.key === ' ' && e.currentTarget instanceof SVGElement &&
        !e.defaultPrevented && plainActivation(e.nativeEvent)) pick()
    },
  }
}

function Equipment({ flash }: { flash: boolean }) {
  return (
    <g stroke="#436171" strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
      {!flash ? <>
        <path d="M-3 -14v-29h6v29" />
        <rect x="-22" y="-48" width="44" height="9" rx="2" fill="#71909d" />
        <path d="M-43 -24L42 24V-24L-43 24Z" fill="url(#pfd-valve)" />
        <path d="M-47 -25h6v50h-6zM41 -25h6v50h-6z" />
        <circle r="10" fill="#f7fbfc" />
        <path d="M-4 -3h8" stroke="#adc3cc" />
      </> : <>
        <path d="M-31 67h9v43h-9zM22 67h9v43h-9zM-38 110h23m30 0h23" />
        <path d="M-7 -93v-14H7v14M-7 95v14H7V95" />
        <rect x="-45" y="-96" width="90" height="193" rx="38" />
        <path d="M-44 -62H44M-44 62H44" stroke="#829ca7" strokeWidth="1.5" />
        <path d="M-44 -45H44M-44 -40H44" strokeDasharray="3 3" strokeWidth="1.7" stroke="#748f99" />
        <path d="M-44 22Q-25 27 -4 22T44 22V59Q43 95 6 96H-6Q-43 95-44 59Z"
          stroke="none" fill="url(#pfd-liquid)" />
        <path d="M-44 22Q-25 27 -4 22T44 22" fill="none" stroke="#158f82" strokeWidth="2" />
        <path d="M-59 -6H-44V6H-59Z" fill="url(#pfd-valve)" />
        <path d="M-44 0h27v8" strokeWidth="3.5" fill="none" />
        <path d="M-31 -54v108" stroke="white" opacity=".55" strokeWidth="5" />
        <g stroke="#258e86" strokeWidth="1.1" fill="#d7fff6">
          <circle cx="-10" cy="42" r="2.8" />
          <circle cx="13" cy="33" r="2.3" />
          <circle cx="5" cy="57" r="3.5" />
          <circle cx="21" cy="49" r="2" />
        </g>
        <path d="M-42 66h84" stroke="#287d7b" opacity=".5" strokeWidth="1.2" />
      </>}
    </g>
  )
}

export function UnitSymbol({ kind }: { kind: string }) {
  if (kind === 'feed') return (
    <g stroke="#10796c" filter="url(#pfd-depth)">
      <path d="M-36 -26H6L40 0 6 26H-36L-20 0Z" fill="url(#pfd-feed)" strokeWidth="2.4" />
      <path d="M-8 0H16M7 -9l9 9-9 9" fill="none" strokeWidth="3.4" />
    </g>
  )
  if (kind === 'heater') return (
    <g stroke="#476673" strokeWidth="2.2" fill="url(#pfd-metal)" filter="url(#pfd-depth)">
      <path d="M-53 -7H53V7H-53Z" />
      <circle r="46" fill="url(#pfd-heat)" stroke="#bd581d" strokeWidth="2.4" />
      <circle r="39" fill="#fffdf7" stroke="#f0b577" strokeWidth="1.5" />
      <path d="M-39 0H-27L-17 -18 -5 18 8 -18 21 14 27 0H39"
        fill="none" stroke="#de6925" strokeWidth="4" />
    </g>
  )
  if (kind === 'flash_drum' || kind === 'valve') return <Equipment flash={kind === 'flash_drum'} />
  return <rect x="-44" y="-36" width="88" height="72" rx="8" fill="url(#pfd-metal)" stroke="#436171" />
}
