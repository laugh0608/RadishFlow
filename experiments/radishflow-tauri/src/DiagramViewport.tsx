import { useLayoutEffect, useRef, useState, type KeyboardEvent as ReactKey, type PointerEvent, type ReactNode } from 'react'
import { fitTo, maxZoom, minimumZoom, panBy, quickPosition, reveal, viewBox, visibleArea, wheel, zoomAt } from './diagramView'
import type { Bounds, Camera, Obstacle } from './diagramView'
import type { Navigation } from './streamNavigation'
import { positionOverlay } from './cardModel'
import { Icon } from './Icon'

export type Projection = { area: Bounds, camera: Camera }
type Model = {
  bounds: Bounds
  saved: Camera | null
  projection: { current: Projection | null }
  change: (camera: Camera | null) => boolean
  locked: () => boolean
  beginDrag: () => () => void
}

type Props = {
  model?: Model
  children: (zoom: number) => ReactNode
  expanded: boolean
  active: string | null
  focusRequest?: Navigation['focus']
  quick?: ReactNode
  clear: () => void
  panMode?: boolean
  onFocusMode?: () => void
}
type Drag = {
  before: Camera | null, id: number, x: number, y: number, moved: boolean, blank: boolean
  finish?: () => void
}

export function useDrawingArea(canvas: { current: SVGSVGElement | HTMLDivElement | null }, expanded: boolean,
  focusRequest: Navigation['focus']) {
  const [layout, setLayout] = useState(() => {
    const surface = { left: 0, top: 0, width: innerWidth, height: innerHeight }
    return { surface, area: visibleArea(surface, []) }
  })
  useLayoutEffect(() => {
    const el = canvas.current
    const root = el?.closest('.studio')
    if (!el || !root) return
    let panels: HTMLElement[] = []
    function same(a: Bounds, b: Bounds) {
      return a.left === b.left && a.top === b.top && a.width === b.width && a.height === b.height
    }
    const measure = () => {
      const surface = el.getBoundingClientRect()
      if (!surface.width || !surface.height) return
      const obstacles = panels.filter(p => p.dataset.obstacle !== 'overlay').map(panel => {
        const { left, top, width, height } = panel.getBoundingClientRect()
        return { side: panel.dataset.obstacle as Obstacle['side'], left, top, width, height }
      })
      const area = visibleArea(surface, obstacles)
      setLayout(old => same(surface, old.surface) && same(area, old.area) ? old : { surface, area })
    }
    const resize = new ResizeObserver(measure)
    // ResizeObserver doesn't fire while a fixed-size card is dragged.
    const position = new MutationObserver(measure)
    const watchPanels = () => {
      position.disconnect()
      const next = Array.from(root.querySelectorAll<HTMLElement>('[data-obstacle]'))
      for (const panel of panels) if (!next.includes(panel)) resize.unobserve(panel)
      for (const panel of next) if (!panels.includes(panel)) resize.observe(panel)
      for (const panel of next) if (panel.classList.contains('card')) {
        position.observe(panel, { attributes: true, attributeFilter: ['style', 'data-obstacle'] })
      }
      panels = next
      measure()
    }
    const mounts = new MutationObserver(watchPanels)
    // The floating panels are direct siblings of main. Keep text updates in
    // the chart, editor or table out of the layout observation path.
    mounts.observe(root, { childList: true, attributes: true, attributeFilter: ['class'] })
    resize.observe(el)
    watchPanels()
    return () => { resize.disconnect(); position.disconnect(); mounts.disconnect() }
  // Table navigation can focus a stream before the asynchronous panel
  // observer has committed the new fit. Remeasure in the same layout pass.
  }, [expanded, canvas, focusRequest])
  return layout
}

// Keep the camera mounted when the expanded table replaces the drawing.
// Manual pan/zoom persists through snapshots and panel changes until Fit.
export function DiagramViewport({ model, children, expanded, active, focusRequest, panMode, onFocusMode, quick, clear }: Props) {
  const svg = useRef<SVGSVGElement>(null)
  const actions = useRef<HTMLDivElement>(null)
  const { surface, area } = useDrawingArea(svg, expanded, focusRequest)
  // A new device must stay under the release point. Refit the growing scene
  // only on explicit Fit or on reopening without a saved camera.
  const [fitted, setFitted] = useState(model?.bounds)
  const [manual, setManual] = useState<Camera | null>(model?.saved ?? null)
  const view = manual ?? fitTo(area, fitted)
  const live = useRef(view)
  const current = useRef(model)
  useLayoutEffect(() => {
    live.current = view
    current.current = model
    if (model) model.projection.current = { area, camera: view }
  })
  const drag = useRef<Drag | null>(null)
  const space = useRef(false)
  const blockClick = useRef(false)
  const manualMove = useRef(false)

  // User gestures report the final centre and zoom. Temporary reveals for
  // keyboard focus and search below deliberately bypass persistence.
  function change(next: Camera) {
    if (next === live.current || (current.current && !current.current.change(next))) return
    manualMove.current = true
    live.current = next
    setManual(next)
  }

  function fit() {
    if (model && !model.change(null)) return
    manualMove.current = true
    setFitted(model?.bounds)
    setManual(null)
  }

  // The window resize event still sees the previous viewBox. Measure again
  // after the resized drawing commits, without following pans or tab changes.
  useLayoutEffect(() => {
    const drawing = svg.current
    const card = drawing?.closest('.studio')?.querySelector<HTMLElement>('.card[data-obstacle=overlay]')
    if (drawing && card && card.offsetWidth) positionOverlay(card, drawing)
  }, [surface.width, surface.height])

  useLayoutEffect(() => {
    const el = svg.current
    if (!el) return
    const scroll = (e: WheelEvent) => {
      e.preventDefault()
      if (drag.current || current.current?.locked()) return
      change(wheel(live.current, area, e, current.current?.bounds))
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
      if (drag.current && current.current) {
        setManual(drag.current.before)
        blockClick.current = true
        drag.current.finish?.()
      }
      drag.current = null
      el.classList.remove('dragging')
      if (id != null && el.hasPointerCapture(id)) el.releasePointerCapture(id)
    }
    function escape(e: KeyboardEvent) {
      if (e.key !== 'Escape' || e.isComposing || !drag.current || !current.current) return
      e.preventDefault()
      e.stopPropagation()
      stop()
    }
    window.addEventListener('keydown', escape, true)
    el.addEventListener('wheel', scroll, { passive: false })
    window.addEventListener('keydown', grab)
    window.addEventListener('keyup', up)
    window.addEventListener('blur', stop)
    return () => {
      stop()
      window.removeEventListener('keydown', escape, true)
      el.removeEventListener('wheel', scroll)
      window.removeEventListener('keydown', grab)
      window.removeEventListener('keyup', up)
      window.removeEventListener('blur', stop)
    }
  }, [expanded, area])

  function show(target: Element) {
    // When a table closes the first focus event still sees the old available
    // height. Never turn that transient fit into a persistent manual camera.
    if (!manual && !model) return
    // Locate a stream by the reading, never the whole pipe. A device's
    // bounds include its tag, particularly the text to the right of V-101.
    const mark = target.matches('[data-pfd-stream]') ? target.querySelector('.pfd-mark') : target
    if (!mark) return
    const next = reveal(view, area, mark.getBoundingClientRect(), model?.bounds)
    if (next !== view) setManual(next)
  }

  // Resizing a panel must not snap a manually moved view back to the selection.
  // An explicit navigation request, even for the same target, may reveal it again.
  useLayoutEffect(() => { manualMove.current = focusRequest?.at === 'pick' }, [active, focusRequest])
  useLayoutEffect(() => {
    if (manualMove.current) return
    const target = svg.current?.querySelector('[aria-pressed=true]')
    if (active && target) show(target)
  }, [expanded, active, focusRequest, area])

  // Overlay only. Reserving space for a selection would move the second hit.
  useLayoutEffect(() => {
    const bar = actions.current
    const drawing = svg.current
    if (!bar || !drawing) return
    const target = drawing.querySelector('[aria-pressed=true]')
    if (!target) {
      bar.style.visibility = 'hidden'
      return
    }
    const rect = target.getBoundingClientRect()
    const mark = target.querySelector('.pfd-mark')?.getBoundingClientRect() ?? rect
    const neighbours = Array.from(drawing.querySelectorAll('.pfd-target[aria-pressed=false]'),
      other => other.getBoundingClientRect())
    const p = quickPosition(area, rect, mark, bar.offsetWidth, bar.offsetHeight, view.zoom, neighbours)
    bar.style.visibility = p ? 'visible' : 'hidden'
    if (p) {
      bar.style.left = p.x - surface.left + 'px'
      bar.style.top = p.y - surface.top + 'px'
    }
  })

  if (expanded) return null

  function start(e: PointerEvent<SVGSVGElement>) {
    if (drag.current || !e.isPrimary || (e.button !== 0 && e.button !== 1)) return
    blockClick.current = false
    const el = e.currentTarget
    if (e.button === 0 && !panMode && !space.current && (e.target as Element).closest('[role=button]')) return
    e.preventDefault()
    el.focus({ preventScroll: true })
    if (e.isTrusted) el.setPointerCapture(e.pointerId)
    drag.current = { finish: model?.beginDrag(), before: manual, id: e.pointerId, x: e.clientX, y: e.clientY, moved: false,
      blank: e.button === 0 && !space.current && !panMode }
  }

  function pan(dx: number, dy: number) {
    const next = panBy(live.current, area, dx, dy, model?.bounds)
    if (!drag.current) return change(next)
    manualMove.current = true
    live.current = next
    setManual(next)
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
    e.currentTarget.classList.add('dragging')
    pan(dx, dy)
  }

  function end(e: PointerEvent<SVGSVGElement>) {
    const d = drag.current
    if (d?.id !== e.pointerId) return
    if (model && e.type === 'pointerup') move(e)
    drag.current = null
    d.finish?.()
    if (model && d.moved && (e.type !== 'pointerup' || !model.change(live.current))) setManual(d.before)
    e.currentTarget.classList.remove('dragging')
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId)
    if (d.blank && !d.moved && e.type === 'pointerup' && Math.hypot(e.clientX - d.x, e.clientY - d.y) < 3) clear()
  }

  function zoom(step: number) {
    const requested = step ? Math.round(live.current.zoom * 100 + step) / 100 : 1
    change(zoomAt(live.current, area, requested, undefined, undefined, model?.bounds))
  }

  function key(e: ReactKey<SVGSVGElement>) {
    if (e.nativeEvent.isComposing || e.keyCode === 229 || e.ctrlKey || e.altKey || e.metaKey) return
    const distance = e.shiftKey ? 120 : 40
    switch (e.key) {
      case 'ArrowLeft': pan(distance, 0); break
      case 'ArrowRight': pan(-distance, 0); break
      case 'ArrowUp': pan(0, distance); break
      case 'ArrowDown': pan(0, -distance); break
      case '+': case '=': zoom(25); break
      case '-': zoom(-25); break
      case '0': case 'Home': fit(); break
      default: return
    }
    e.preventDefault()
  }

  let dot = 21 * view.zoom
  while (dot < 12) dot *= 2
  while (dot > 33) dot /= 2
  const x = area.left + area.width / 2 - surface.left - view.x * view.zoom
  const y = area.top + area.height / 2 - surface.top - view.y * view.zoom
  return <>
    <div className="canvas" style={{ backgroundSize: `${dot}px ${dot}px`, backgroundPosition: `${x}px ${y}px` }}>
      <svg ref={svg} className="process-diagram" width="100%" height="100%" viewBox={viewBox(view, surface, area)}
        role="group" aria-labelledby="pfd-title" aria-describedby="pfd-description" tabIndex={0}
        data-camera-x={view.x} data-camera-y={view.y} data-zoom={view.zoom}
        data-pan={panMode} data-compact={view.zoom < .98} strokeLinecap="round" strokeLinejoin="round"
        onPointerDown={start} onPointerMove={move} onPointerUp={end}
        onPointerCancel={end} onLostPointerCapture={end}
        onClickCapture={e => { if (panMode || (blockClick.current && e.detail)) e.stopPropagation() }}
        onDoubleClickCapture={e => { if (panMode || blockClick.current) e.stopPropagation() }}
        onKeyDown={key}
        onKeyUpCapture={e => {
          if (e.key === ' ' && (!space.current || blockClick.current)) e.preventDefault()
        }}
        onFocus={e => {
          if (e.target !== e.currentTarget && e.target.matches(':focus-visible') &&
            !(focusRequest?.at === 'pick' && e.target.matches('[aria-pressed=true]'))) show(e.target)
        }}>
        {children(view.zoom)}
      </svg>
      {quick && !panMode && <div className="quick float" ref={actions} role="group" aria-label="对象快捷操作">
        {quick}
      </div>}
    </div>
    <div className="pfd-zoom" role="group" aria-label="流程图视口">
      <button title="缩小 (−)" aria-label="缩小" disabled={view.zoom <= minimumZoom(area, model?.bounds)} onClick={() => zoom(-25)}>
        <Icon name="minus" />
      </button>
      <button title="缩放至 100%" onClick={() => zoom(0)}>{+(view.zoom * 100).toFixed(view.zoom < .01 ? 2 : 0)}%</button>
      <button title="放大 (+)" aria-label="放大" disabled={view.zoom >= maxZoom} onClick={() => zoom(25)}>
        <Icon name="plus" />
      </button>
      <span aria-hidden="true" />
      <button title="居中适配全图 (0)" aria-label="适配全图" onClick={fit}>
        <Icon name="fit" />
      </button>
      {onFocusMode && <button title="专注模式 (F)" aria-label="专注模式" onClick={onFocusMode}>
        <Icon name="focus" />
      </button>}
    </div>
  </>
}
