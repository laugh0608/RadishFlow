// Sample drawing coordinates from the approved 03 layout. At 100% one
// drawing unit equals one CSS pixel. The camera centres in the unobscured area.
export type Camera = { x: number, y: number, zoom: number }
export type Bounds = { left: number, top: number, width: number, height: number }
export type Obstacle = Bounds & { side: 'left' | 'right' | 'top' | 'bottom' | 'floating' }
const drawing = { left: -28, top: -273, width: 1352, height: 534 }
const centreX = (box: Bounds) => box.left + box.width / 2
const centreY = (box: Bounds) => box.top + box.height / 2
export const fit: Camera = { x: centreX(drawing), y: centreY(drawing), zoom: 1 }
export const minZoom = 0.5
export const maxZoom = 3

function clamp(n: number, min: number, max: number) {
  return Math.min(max, Math.max(min, n))
}

export function visibleArea(surface: Bounds, obstacles: Obstacle[]) {
  let left = surface.left
  let right = left + surface.width
  let top = surface.top + 87
  let bottom = surface.top + surface.height - 86
  let card: Bounds | undefined
  for (const box of obstacles) {
    if (box.width <= 0 || box.height <= 0) continue
    switch (box.side) {
      case 'left': left = Math.max(left, box.left + box.width + 19); break
      case 'right': right = Math.min(right, box.left - 12); break
      case 'top': top = Math.max(top, box.top + box.height + 5); break
      case 'bottom': bottom = Math.min(bottom, box.top - 5); break
      case 'floating': card = box; break
    }
  }
  // Fit beside a dragged inspector only after accounting for the open tray.
  if (card) {
    const before = card.left - 12
    const after = card.left + card.width + 19
    if (before - left >= right - after) right = Math.min(right, before)
    else left = Math.max(left, after)
  }
  return { left, top, width: Math.max(1, right - left), height: Math.max(1, bottom - top) }
}

export function fitTo(box: Bounds, content?: Bounds): Camera {
  const width = box.width - 36
  const height = box.height - 24
  if (!content) return { ...fit, zoom: clamp(Math.min(width / drawing.width, height / drawing.height), .065, 1.55) }
  // Labels and terminal stubs may extend beyond the valid camera centre.
  const point = worldPoint(centreX(content), centreY(content))
  const w = content.width + 2 * Math.abs(centreX(content) - point.x)
  const h = content.height + 2 * Math.abs(centreY(content) - point.y)
  return { ...point, zoom: clamp(Math.min(width / w, height / h), .0001, 1) }
}

// Avoid the complete target first. At high zoom a pipe can span the viewport.
export function quickPosition(area: Bounds, target: Bounds, mark: Bounds, width: number, height: number,
  zoom = 1, neighbours: readonly Bounds[] = []) {
  const right = area.left + area.width
  const bottom = area.top + area.height
  if (target.left >= right || target.top >= bottom || target.left + target.width <= area.left ||
    target.top + target.height <= area.top || width + 16 > area.width || height > area.height) return
  const x = clamp(centreX(mark) - width / 2, area.left + 8, right - width - 8)
  const pad = 5
  const clear = (p: { x: number, y: number }) => neighbours.every(b =>
    p.x + width + pad <= b.left || p.x >= b.left + b.width + pad ||
    p.y + height + pad <= b.top || p.y >= b.top + b.height + pad)
  // A pipe's wide hit stroke extends beyond its SVG bounding box. If only
  // the label fits, use its upper edge or sides, never the pipe below it.
  const gap = 9 * Math.max(1, zoom)
  for (const box of [target, mark]) {
    const rows = []
    if (box.top - 9 - height >= area.top) rows.push(Math.min(bottom - height, box.top - 9 - height))
    const below = box.top + box.height + gap
    if (box === target && below + height <= bottom) rows.push(Math.max(area.top, below))
    const choices = rows.map(y => ({ x, y }))
    const y = clamp(box === target ? centreY(mark) - height / 2 : mark.top, area.top, bottom - height)
    if (box.left - 9 - width >= area.left) choices.push({ x: Math.min(right - width, box.left - 9 - width), y })
    if (box.left + box.width + 9 + width <= right) choices.push({ x: Math.max(area.left, box.left + box.width + 9), y })
    if (!choices.length) continue
    const free = choices.find(clear)
    if (free) return free

    // A wide return bar may only clip a neighbour at one end. Slide along
    // the row while keeping the bar aligned with the selected reading.
    const offsets = neighbours.flatMap(b => [b.left - pad - width, b.left + b.width + pad])
      .filter(left => left >= area.left + 8 && left + width <= right - 8 &&
        left <= centreX(mark) && left + width >= centreX(mark))
      .sort((a, b) => Math.abs(a - x) - Math.abs(b - x))
    for (const y of rows) {
      const left = offsets.find(x => clear({ x, y }))
      if (left !== undefined) return { x: left, y }
    }
    // Keep Return reachable and the selected hit clear even on a crowded drawing.
    return choices[0]
  }
}

export function minimumZoom(box: Bounds, content?: Bounds) {
  // A narrow open panel or a tall table can require less than 50% to see all objects.
  return Math.min(minZoom, fitTo(box, content).zoom)
}

// Keep the SVG itself full bleed. Pointer deltas, zoom anchors, and clipping
// must all use the same safe rectangle, even when only one side is covered.
export function viewBox({ x, y, zoom }: Camera, surface: Bounds = drawing, box = surface) {
  return [
    x - (centreX(box) - surface.left) / zoom, y - (centreY(box) - surface.top) / zoom,
    surface.width / zoom, surface.height / zoom,
  ].join(' ')
}

// A model can grow on any side of its current extent. Restrict only the
// host's world-coordinate limits, never the fixed example's page edges.
export const worldLimit = 1_000_000
export function worldPoint(x: number, y: number) {
  return { x: clamp(x, -worldLimit, worldLimit), y: clamp(y, -worldLimit, worldLimit) }
}

function bounded(x: number, y: number, zoom: number, content?: Bounds): Camera {
  if (content) return { ...worldPoint(x, y), zoom }
  const margin = 0.25 / zoom
  return {
    x: clamp(x, drawing.left - drawing.width * margin, drawing.left + drawing.width * (1 + margin)),
    y: clamp(y, drawing.top - drawing.height * margin, drawing.top + drawing.height * (1 + margin)),
    zoom,
  }
}

export function panBy(view: Camera, box: Bounds, dx: number, dy: number, content?: Bounds) {
  if (!box.width || !box.height || (!dx && !dy)) return view
  return bounded(view.x - dx / view.zoom, view.y - dy / view.zoom, view.zoom, content)
}

export function zoomAt(view: Camera, box: Bounds, requested: number, clientX?: number, clientY?: number,
  content?: Bounds) {
  const zoom = clamp(requested, minimumZoom(box, content), maxZoom)
  if (!box.width || !box.height || zoom === view.zoom) return view
  const dx = clientX == null ? 0 : clientX - centreX(box)
  const dy = clientY == null ? 0 : clientY - centreY(box)
  const offset = 1 / view.zoom - 1 / zoom
  return bounded(view.x + dx * offset, view.y + dy * offset, zoom, content)
}

export function wheel(view: Camera, box: Bounds,
  e: Pick<WheelEvent, 'deltaMode' | 'deltaX' | 'deltaY' | 'shiftKey' | 'clientX' | 'clientY'>, content?: Bounds) {
  const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? box.height : 1
  if (e.shiftKey || Math.abs(e.deltaX) > Math.abs(e.deltaY)) {
    return panBy(view, box, -(e.deltaX || e.deltaY) * unit, 0, content)
  }
  return zoomAt(view, box, view.zoom * Math.exp(-e.deltaY * unit / 500), e.clientX, e.clientY, content)
}

export function reveal(view: Camera, box: Bounds, label: Bounds, content?: Bounds) {
  function shift(start: number, length: number, space: number) {
    if (length + 16 > space) return (space - length) / 2 - start
    return clamp(start, 8, space - length - 8) - start
  }
  return panBy(view, box,
    shift(label.left - box.left, label.width, box.width),
    shift(label.top - box.top, label.height, box.height), content)
}
