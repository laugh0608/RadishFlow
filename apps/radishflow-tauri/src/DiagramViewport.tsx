import { useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKey, type PointerEvent, type ReactNode } from 'react'
import { fit, maxZoom, minZoom, panBy, reveal, viewBox, wheel, zoomAt } from './diagramView'
import type { FeedView } from './protocol'

type Props = { children: ReactNode, expanded: boolean, active: string | null, feed?: FeedView | null }
type Drag = { id: number, x: number, y: number, moved: boolean }

function mark(element: Element) {
  return element.querySelector('.pfd-mark') ?? element
}

// Keep the camera mounted when the expanded table replaces the drawing.
// The parent keys this component's lifetime to the document, session and view.
export function DiagramViewport({ children, expanded, active, feed }: Props) {
  const [view, setView] = useState(fit)
  const svg = useRef<SVGSVGElement>(null)
  const drag = useRef<Drag | null>(null)
  const space = useRef(false)
  const blockClick = useRef(false)

  useLayoutEffect(() => {
    const el = svg.current
    if (!el) return
    const scroll = (e: WheelEvent) => {
      e.preventDefault()
      if (drag.current) return
      const box = el.getBoundingClientRect()
      setView(v => wheel(v, box, e))
    }
    const grab = (e: KeyboardEvent) => {
      if (e.key !== ' ' || e.isComposing || e.keyCode === 229 || e.repeat ||
          e.metaKey || e.ctrlKey || e.altKey || e.shiftKey) return
      if (e.target !== document.body && !(e.target instanceof Node && el.contains(e.target))) return
      e.preventDefault()
      blockClick.current = false
      space.current = true
      el.classList.add('grabbing-ready')
    }
    const release = () => {
      space.current = false
      el.classList.remove('grabbing-ready')
    }
    function up(e: KeyboardEvent) {
      if (e.key === ' ') release()
    }
    const stop = () => {
      release()
      const id = drag.current?.id
      drag.current = null
      el.classList.remove('dragging')
      if (id != null && el.hasPointerCapture(id)) el.releasePointerCapture(id)
    }
    el.addEventListener('wheel', scroll, { passive: false })
    window.addEventListener('keydown', grab)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', stop)
    return () => {
      stop()
      el.removeEventListener('wheel', scroll)
      window.removeEventListener('keydown', grab)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', stop)
    }
  }, [expanded])

  useLayoutEffect(() => {
    const el = svg.current
    if (!el || !active) return
    const target = el.querySelector('[aria-pressed=true]')
    if (!target) return
    const show = () => {
      if (!target.isConnected) return
      const box = el.getBoundingClientRect()
      const label = mark(target).getBoundingClientRect()
      setView(v => reveal(v, box, label))
    }
    const observer = new ResizeObserver(show)
    observer.observe(el)
    return () => observer.disconnect()
  }, [expanded, active])

  if (expanded) return null

  function start(e: PointerEvent<SVGSVGElement>) {
    if (drag.current || !e.isPrimary || (e.button !== 0 && e.button !== 1)) return
    blockClick.current = false
    const el = e.currentTarget
    if (e.button === 0 && !space.current && (e.target as Element).closest('[role=button]')) return
    e.preventDefault()
    el.focus({ preventScroll: true })
    el.setPointerCapture(e.pointerId)
    drag.current = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false }
  }

  function move(e: PointerEvent<SVGSVGElement>) {
    const d = drag.current
    if (!d || d.id !== e.pointerId) return
    const dx = e.clientX - d.x
    const dy = e.clientY - d.y
    if (!d.moved && Math.hypot(dx, dy) < 3) return
    d.moved = blockClick.current = true
    d.x = e.clientX
    d.y = e.clientY
    const box = e.currentTarget.getBoundingClientRect()
    e.currentTarget.classList.add('dragging')
    setView(v => panBy(v, box, dx, dy))
  }

  function end(e: PointerEvent<SVGSVGElement>) {
    if (drag.current?.id !== e.pointerId) return
    drag.current = null
    e.currentTarget.classList.remove('dragging')
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId)
  }

  function zoom(step: number) {
    const box = svg.current!.getBoundingClientRect()
    setView(v => zoomAt(v, box, step ? Math.round(v.zoom * 100 + step) / 100 : 1))
  }

  function key(e: ReactKey<SVGSVGElement>) {
    if (e.nativeEvent.isComposing || e.keyCode === 229 || e.ctrlKey || e.altKey || e.metaKey) return
    const distance = e.shiftKey ? 120 : 40
    const box = e.currentTarget.getBoundingClientRect()
    switch (e.key) {
      case 'ArrowLeft': setView(v => panBy(v, box, distance, 0)); break
      case 'ArrowRight': setView(v => panBy(v, box, -distance, 0)); break
      case 'ArrowUp': setView(v => panBy(v, box, 0, distance)); break
      case 'ArrowDown': setView(v => panBy(v, box, 0, -distance)); break
      case '+': case '=': zoom(25); break
      case '-': zoom(-25); break
      case '0': case 'Home': setView(fit); break
      default: return
    }
    e.preventDefault()
  }

  return <>
    <div className="canvas">
      <svg ref={svg} className="process-diagram" width="100%" height="100%" viewBox={viewBox(view)}
        role="group" aria-labelledby="pfd-title" aria-describedby="pfd-description" tabIndex={0}
        fontSize="16" strokeLinecap="round" strokeLinejoin="round"
        onPointerDown={start} onPointerMove={move} onPointerUp={end}
        onPointerCancel={end} onLostPointerCapture={end}
        onClickCapture={e => { if (blockClick.current && e.detail) e.stopPropagation() }}
        onDoubleClickCapture={e => { if (blockClick.current) e.stopPropagation() }}
        onKeyDown={key}
        onKeyUpCapture={e => {
          // Let keyup reach the window so it always releases grab mode.
          if (e.key === ' ' && (!space.current || blockClick.current)) e.preventDefault()
        }}
        onFocus={e => {
          if (e.target === e.currentTarget || !e.target.matches(':focus-visible')) return
          const box = e.currentTarget.getBoundingClientRect()
          const label = mark(e.target).getBoundingClientRect()
          setView(v => reveal(v, box, label))
        }}>
        {children}
      </svg>
    </div>
    <div className="conditions">
      <b>进料条件</b>
      {feed && <span>{feed.temperatureK} K　 /　 {feed.pressurePa / 1000} kPa　 /　 {feed.totalMolarFlowMolS} mol/s</span>}
      <div className="grow" /><i className="gas" />气相 <i className="liquid" />液相
      <div className="pfd-zoom" role="group" aria-label="流程图视口">
        <button title="缩小 (−)" aria-label="缩小" disabled={view.zoom <= minZoom} onClick={() => zoom(-25)}>−</button>
        <button title="缩放至 100%" onClick={() => zoom(0)}>{Math.round(view.zoom * 100)}%</button>
        <button title="放大 (+)" aria-label="放大" disabled={view.zoom >= maxZoom} onClick={() => zoom(25)}>+</button>
        <button title="居中适配全图 (0)" aria-label="适配全图" onClick={() => setView(fit)}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.5">
            <path d="M1.5 6V2h4M10.5 2h4v4M14.5 10v4h-4M5.5 14h-4v-4" />
            <rect x="5" y="5.5" width="6" height="5" rx="1" />
          </svg>
        </button>
      </div>
    </div>
  </>
}
