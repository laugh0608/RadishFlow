import { useLayoutEffect, useRef, useState, type PointerEvent, type ReactNode } from 'react'
import { deviceTabs, nearObject, nextTab, streamTabs } from './cardModel'
import { Icon } from './Icon'
import type { Navigation } from './streamNavigation'
import './card.css'

type Props = {
  objectId: string
  label: string
  kind: 'heater' | 'feed' | 'device' | 'stream'
  focus: Navigation['focus']
  title: string
  close: () => void
  children: (tab: number, activate: (index: number) => void) => ReactNode
}

type Drag = { id: number, dx: number, dy: number, height: number }

function useCardPosition() {
  const ref = useRef<HTMLElement>(null)
  const drag = useRef<Drag | null>(null)

  useLayoutEffect(() => {
    const card = ref.current!
    const reveal = new ResizeObserver(() => { if (card.offsetHeight) centre() })
    function centre() {
      drag.current = null
      delete card.dataset.anchored
      card.style.removeProperty('--card-left')
      if (!card.offsetHeight) return reveal.observe(card)
      reveal.disconnect()
      // On a narrow, fitted drawing place the card next to the selected
      // object. Don't reserve a second column that would shrink the PFD.
      const svg = card.closest('.studio')?.querySelector<SVGSVGElement>('.process-diagram')
      const selected = svg?.querySelector('[aria-pressed=true]')
      const zoom = svg?.getScreenCTM()?.a ?? 1
      card.dataset.obstacle = 'right'
      if (svg && selected && innerWidth < 1120 && zoom < 1) {
        const rect = (selected.querySelector('.pfd-mark') ?? selected).getBoundingClientRect()
        const marks = Array.from(svg.querySelectorAll('.pfd-mark'), m => m.getBoundingClientRect())
        const x = nearObject(rect.left + rect.width / 2, zoom, card.offsetWidth, innerWidth, marks)
        card.style.setProperty('--card-left', x + 'px')
        card.dataset.obstacle = 'overlay'
      }
      card.style.setProperty('--card-top', card.getBoundingClientRect().top + 'px')
      card.dataset.anchored = 'true'
    }
    centre()
    window.addEventListener('resize', centre)
    return () => { reveal.disconnect(); window.removeEventListener('resize', centre) }
  }, [])

  function start(e: PointerEvent) {
    if (!e.isPrimary || e.button !== 0 || (e.target as Element).closest('button')) return
    const card = ref.current!
    const rect = card.getBoundingClientRect()
    e.currentTarget.setPointerCapture(e.pointerId)
    drag.current = { id: e.pointerId, dx: e.clientX - rect.left, dy: e.clientY - rect.top, height: rect.height }
  }
  function move(e: PointerEvent) {
    const d = drag.current
    if (d?.id !== e.pointerId) return
    const card = ref.current!
    const x = Math.max(18, Math.min(innerWidth - 18 - card.offsetWidth, e.clientX - d.dx))
    const top = document.querySelector('.tools')!.getBoundingClientRect().bottom + 10
    const bottom = document.querySelector('.composer')!.getBoundingClientRect().top - 10
    const y = Math.max(top, Math.min(bottom - d.height, e.clientY - d.dy))
    card.style.setProperty('--card-left', x + 'px')
    card.style.setProperty('--card-top', y + 'px')
    card.dataset.obstacle = 'floating'
  }
  function stop(e: PointerEvent) {
    if (drag.current?.id === e.pointerId) drag.current = null
  }
  return { ref, handle: { onPointerDown: start, onPointerMove: move, onPointerUp: stop,
    onPointerCancel: stop, onLostPointerCapture: stop } }
}

export function ObjectCard({ kind, objectId, title, label, focus, close, children }: Props) {
  const { ref, handle } = useCardPosition()
  const stream = kind === 'stream'
  const tabs = stream ? streamTabs : deviceTabs
  const [tab, setTab] = useState(0)
  const [previous, setPrevious] = useState({ objectId, focus })
  const height = useRef<number | null>(null)
  if (previous.focus !== focus || previous.objectId !== objectId) {
    setPrevious({ objectId, focus })
    if (previous.objectId !== objectId || focus?.at !== 'pick') setTab(0)
  }

  function activate(index: number) {
    const card = ref.current!
    if (index !== tab) {
      height.current = card.getBoundingClientRect().height
      card.getAnimations().forEach(a => a.cancel())
      setTab(index)
    }
    card.querySelectorAll<HTMLButtonElement>('[role=tab]')[index].focus({ preventScroll: true })
  }
  useLayoutEffect(() => {
    const before = height.current
    height.current = null
    if (before == null || matchMedia('(prefers-reduced-motion: reduce)').matches) return
    const card = ref.current!
    const after = card.getBoundingClientRect().height
    if (before !== after) card.animate([{ height: before + 'px' }, { height: after + 'px' }],
      { duration: 150, easing: 'ease-out' })
  }, [tab])

  const icon = stream ? 'flow' : kind === 'heater' ? 'heat' : kind === 'feed' ? 'lab' : 'box'
  return <aside className={'panel card ' + (stream ? 'stream-panel' : 'inspector')}
    ref={ref} aria-label={title} data-obstacle="right">
    <header {...handle}>
      <h2 id={stream ? 'stream-card' : undefined} tabIndex={-1}>
        <span className={'unit-icon ' + kind}><Icon name={icon} /></span>
        {title}<small>{label}</small>
      </h2>
      <button className="bare dismiss" onClick={close} aria-label="关闭属性卡"><Icon name="x" /></button>
    </header>
    <div className="card-tabs" role="tablist" aria-label="对象属性">
      {tabs.map((text, i) => <button key={i} role="tab" id={'card-tab-' + i} aria-controls="card-page"
        tabIndex={i === tab ? 0 : -1} aria-selected={i === tab} onClick={() => activate(i)}
        onKeyDown={e => {
          if (e.nativeEvent.isComposing || e.keyCode === 229 || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return
          const index = nextTab(i, e.key, tabs.length)
          if (index == null) return
          e.preventDefault()
          activate(index)
        }}>{text}</button>)}
    </div>
    <div key={objectId + tab} className="card-page" role="tabpanel" id="card-page" aria-labelledby={'card-tab-' + tab}>
      {children(tab, activate)}
    </div>
  </aside>
}
