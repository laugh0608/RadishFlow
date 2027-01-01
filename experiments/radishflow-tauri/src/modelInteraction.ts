import {
  useLayoutEffect, useRef, useState,
  type KeyboardEvent, type MouseEvent, type PointerEvent,
} from 'react'
import { beginCanvasDrag, retainsPreview, send } from './connection'
import type { Projection } from './DiagramViewport'
import type { DiagramProps } from './ProcessDiagram'
import type { CanvasLayout, CanvasPoint, ModelKind } from './protocol'
import { dragPoint, finishDrag, nudge, pointerWorld, type Drag, type Position } from './modelGeometry'

type UnitDrag = Drag & { element: SVGElement, readonly finish: () => void }
type Preview = { point: CanvasPoint, kind: ModelKind }
type Options = DiagramProps & { layout: CanvasLayout }

function canvas(target: EventTarget) {
  return (target as Element).closest<SVGSVGElement>('svg.process-diagram')
}

function device(target: EventTarget) {
  return (target as Element).closest<SVGElement>('[data-pfd-unit]')
}

export function useModelInteraction({ layout, pending, addRequest, panMode, expanded, wire }: Options) {
  const { editId, placeId, positions } = layout
  const root = useRef<HTMLDivElement>(null)
  const projection = useRef<Projection | null>(null)
  const drag = useRef<UnitDrag | null>(null)
  const [moving, setMoving] = useState<Position>()
  const [library, setLibrary] = useState<CanvasPoint>()
  const [preview, setPreview] = useState<Preview>()
  const previous = useRef(addRequest)
  const placementGrant = useRef(placeId)
  const suppress = useRef(false)

  function release() {
    const current = drag.current
    drag.current = null
    current?.finish()
    if (current?.element.hasPointerCapture(current.id)) current.element.releasePointerCapture(current.id)
    setMoving(undefined)
  }

  function cancel() {
    if (drag.current) suppress.current = true
    release()
    setPreview(undefined)
    setLibrary(undefined)
  }

  function open(point: CanvasPoint | undefined = projection.current?.camera) {
    if (!point || !placeId || pending || panMode || expanded || drag.current || wire?.choice) return
    placementGrant.current = placeId
    setPreview(undefined)
    setLibrary({ x: point.x, y: point.y })
  }

  function choose(kind: ModelKind) {
    if (!library || !placeId) return
    setLibrary(undefined)
    setPreview({ kind, point: library })
  }

  function place({ x, y }: CanvasPoint) {
    if (!preview || !placeId || pending) return
    const payload = { placeId, kind: preview.kind, x, y }
    if (send({ command: 'place_unit', payload })) cancel()
  }

  useLayoutEffect(() => {
    if (expanded || panMode || !editId || wire?.choice) cancel()
    else {
      if (drag.current && drag.current.editId !== editId) cancel()
      if (!placeId || (placeId !== placementGrant.current && !retainsPreview(placementGrant.current))) {
        setLibrary(undefined)
        setPreview(undefined)
      }
      placementGrant.current = placeId
    }
    if (previous.current !== addRequest && addRequest) open()
    previous.current = addRequest
  }, [expanded, panMode, editId, placeId, addRequest, !!wire?.choice])

  useLayoutEffect(() => {
    if (!preview) return
    // Wait until Modal has restored its opener before tracking loss of focus.
    root.current?.querySelector<SVGSVGElement>('svg.process-diagram')?.focus({ preventScroll: true })
    function outside(e: FocusEvent) {
      if (e.target instanceof Element && !canvas(e.target)) cancel()
    }
    window.addEventListener('focusin', outside, true)
    return () => window.removeEventListener('focusin', outside, true)
  }, [preview?.kind])

  useLayoutEffect(() => {
    function outside(e: Event) {
      if (e.target instanceof Element && !canvas(e.target) && !e.target.closest('.model-library')) cancel()
    }
    window.addEventListener('blur', cancel)
    window.addEventListener('pointerdown', outside, true)
    return () => {
      window.removeEventListener('blur', cancel)
      window.removeEventListener('pointerdown', outside, true)
      release()
    }
  }, [])

  function at(e: MouseEvent) {
    if (projection.current) return pointerWorld(projection.current, e.clientX, e.clientY)
  }

  function down(e: PointerEvent) {
    const drawing = canvas(e.target)
    const view = projection.current
    if (!drawing || !view || drag.current || !e.isPrimary) return
    suppress.current = false
    if (preview) { e.stopPropagation(); e.preventDefault(); return }
    if (e.button !== 0 || e.ctrlKey || panMode || drawing.classList.contains('grabbing-ready')) return
    if (wire?.choice || (e.target as Element).closest('[data-port]')) return
    const element = device(e.target)
    if (!element || pending || !editId) return
    const start = positions.find(p => p.unitId === element.dataset.pfdUnit)
    if (!start) return
    if (e.isTrusted) element.setPointerCapture(e.pointerId)
    element.focus({ preventScroll: true })
    drag.current = {
      id: e.pointerId, element, start, editId, finish: beginCanvasDrag(),
      x: e.clientX, y: e.clientY, zoom: view.camera.zoom,
    }
  }

  function move(e: PointerEvent) {
    const d = drag.current
    if (d && d.id === e.pointerId) {
      const point = dragPoint(d, e)
      if (point) suppress.current = true
      setMoving(point)
    } else if (preview && canvas(e.target)) {
      const point = at(e)
      if (point) setPreview({ ...preview, point })
    }
  }

  function end(e: PointerEvent) {
    const d = drag.current
    if (!d) return
    const result = finishDrag(d, e, pending ? null : editId)
    if (result.type === 'ignore') return
    if (result.type === 'cancel') return cancel()
    release()
    if (result.type === 'move') {
      suppress.current = true
      send({ command: 'move_unit', payload: result.payload })
    }
  }

  function key(e: KeyboardEvent) {
    if (!canvas(e.target) || e.nativeEvent.isComposing || e.keyCode === 229 || e.altKey || e.metaKey || e.ctrlKey) return
    if (e.key === 'Escape' && (preview || drag.current)) cancel()
    else if (drag.current) {
      // Keep the projection fixed while dragging.
      e.preventDefault()
      e.stopPropagation()
      return
    } else if (wire?.choice || (e.target as Element).closest('[data-port]')) return
    else if (!preview && wire?.enabled && (e.key === 'Delete' || e.key === 'Backspace')) {
      const unit = device(e.target)?.dataset.pfdUnit
      const stream = (e.target as Element).closest<SVGElement>('[data-pfd-stream]')?.dataset.pfdStream
      if (!unit && !stream) return
      if (!e.repeat) wire.remove(unit ? 'unit' : 'stream', unit ?? stream!)
    } else if (e.shiftKey && e.key === 'F10') open()
    else if (preview) {
      const point = nudge(preview.point, e.key, e.shiftKey)
      if (point) setPreview({ ...preview, point })
      if (e.key === 'Enter' && !e.repeat) place(preview.point)
      if (e.key === 'Tab') { cancel(); return }
    } else {
      const unitId = device(e.target)?.dataset.pfdUnit
      const start = positions.find(p => p.unitId === unitId)
      const to = start && nudge(start, e.key, e.shiftKey)
      if (!start || !to || !unitId || panMode) return
      if (!pending && editId && (start.x !== to.x || start.y !== to.y)) {
        send({ command: 'move_unit', payload: { editId, unitId, ...to } })
      }
    }
    e.stopPropagation()
    e.preventDefault()
  }

  function click(e: MouseEvent) {
    if (!canvas(e.target)) return
    if (preview) {
      const point = at(e)
      if (point) place(point)
    } else if (!suppress.current || !e.detail) return
    e.preventDefault()
    e.stopPropagation()
  }

  function pickHere(e: MouseEvent) {
    if (!canvas(e.target) || (e.target as Element).closest('.pfd-target') || panMode || suppress.current) return
    e.preventDefault()
    if (!preview && !wire?.choice) open(at(e))
  }

  return {
    root, projection, moving, library, preview, choose, cancel,
    locked: () => !!preview || !!drag.current,
    handlers: {
      onPointerDownCapture: down, onPointerMoveCapture: move, onPointerUpCapture: end,
      onPointerCancelCapture: end, onLostPointerCaptureCapture: end,
      onKeyDownCapture: key, onClickCapture: click, onDoubleClick: pickHere, onContextMenu: pickHere,
    },
  }
}
