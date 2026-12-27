// Camera centre in sample drawing coordinates. 100% fits the full drawing.
// Pointer offsets and drag distances arrive in CSS pixels, including SVG gutters.
export type Camera = { x: number, y: number, zoom: number }
export type Bounds = { left: number, top: number, width: number, height: number }
const width = 1000
const height = 560
export const fit: Camera = { x: width / 2, y: height / 2, zoom: 1 }
export const minZoom = 0.5
export const maxZoom = 3

export function viewBox({ x, y, zoom }: Camera) {
  const w = width / zoom
  const h = height / zoom
  return [x - w / 2, y - h / 2, w, h].join(' ')
}

function scale(box: Bounds) {
  return Math.min(box.width / width, box.height / height)
}

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n))
}

// Keep the camera within reach of the drawing, even with pointer capture
// outside the window. Allow a margin for inspecting edge labels.
function bounded(x: number, y: number, zoom: number): Camera {
  const margin = 0.25 / zoom
  return {
    x: clamp(x, -width * margin, width * (1 + margin)),
    y: clamp(y, -height * margin, height * (1 + margin)),
    zoom,
  }
}

export function panBy(view: Camera, box: Bounds, dx: number, dy: number) {
  const k = scale(box) * view.zoom
  if (!k || (!dx && !dy)) return view
  return bounded(view.x - dx / k, view.y - dy / k, view.zoom)
}

export function zoomAt(view: Camera, box: Bounds, requested: number, clientX?: number, clientY?: number) {
  const zoom = clamp(requested, minZoom, maxZoom)
  const k = scale(box)
  if (!k || zoom === view.zoom) return view
  const dx = clientX == null ? 0 : clientX - box.left - box.width / 2
  const dy = clientY == null ? 0 : clientY - box.top - box.height / 2
  const offset = (1 / view.zoom - 1 / zoom) / k
  return bounded(view.x + dx * offset, view.y + dy * offset, zoom)
}

export function wheel(view: Camera, box: Bounds,
  e: Pick<WheelEvent, 'deltaMode' | 'deltaX' | 'deltaY' | 'shiftKey' | 'clientX' | 'clientY'>) {
  const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? box.height : 1
  if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
    return panBy(view, box, -(e.deltaX || e.deltaY) * unit, 0)
  }
  return zoomAt(view, box, view.zoom * Math.exp(-e.deltaY * unit / 500), e.clientX, e.clientY)
}

// Reveal only the relevant label, not the bounding box of the whole pipe.
export function reveal(view: Camera, box: Bounds, label: Bounds) {
  function shift(start: number, length: number, space: number) {
    if (length + 16 > space) return (space - length) / 2 - start
    return clamp(start, 8, space - length - 8) - start
  }
  return panBy(view, box,
    shift(label.left - box.left, label.width, box.width),
    shift(label.top - box.top, label.height, box.height))
}
