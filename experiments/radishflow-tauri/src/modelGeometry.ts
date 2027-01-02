import type { CanvasLayout, CanvasPoint, GraphView, PortView, TopologyEdit, TopologyPort, UnitView } from './protocol'
import { diagramObjects } from './diagramObjects.ts'
import { worldPoint } from './diagramView.ts'
import type { Projection } from './DiagramViewport'

export type Position = CanvasLayout['positions'][number]
export type SymbolPort = { port: PortView, anchor: CanvasPoint, stem: string }

export function pointerWorld({ area, camera }: Projection, x: number, y: number) {
  return worldPoint(
    camera.x + (x - area.left - area.width / 2) / camera.zoom,
    camera.y + (y - area.top - area.height / 2) / camera.zoom,
  )
}

export type Drag = {
  id: number, start: Position, x: number, y: number, zoom: number, editId: string
}
type Pointer = Pick<PointerEvent, 'pointerId' | 'clientX' | 'clientY' | 'type'>

export function dragPoint({ start: before, zoom, x, y }: Drag, pointer: Pointer) {
  const dx = pointer.clientX - x
  const dy = pointer.clientY - y
  if (Math.hypot(dx, dy) < 3) return
  const point = worldPoint(before.x + dx / zoom, before.y + dy / zoom)
  if (before.x !== point.x || before.y !== point.y) return { unitId: before.unitId, ...point }
}

// Only an accepted release of the initiating pointer can issue a move.
// A click still selects. Losing capture or changing edit grant cancels it.
export function finishDrag(drag: Drag, pointer: Pointer, editId: string | null) {
  if (drag.id !== pointer.pointerId) return { type: 'ignore' } as const
  if (pointer.type !== 'pointerup' || editId !== drag.editId) return { type: 'cancel' } as const
  const point = dragPoint(drag, pointer)
  return point ? { type: 'move', payload: { editId, ...point } } as const : { type: 'click' } as const
}

export function nudge(point: CanvasPoint, key: string, large: boolean) {
  const step = large ? 10 : 1
  switch (key) {
    case 'ArrowUp': return worldPoint(point.x, point.y - step)
    case 'ArrowDown': return worldPoint(point.x, point.y + step)
    case 'ArrowLeft': return worldPoint(point.x - step, point.y)
    case 'ArrowRight': return worldPoint(point.x + step, point.y)
  }
}

// These anchors depend only on the real port name and direction. An open
// port is still an anchor, never a request to create a material stream.
export function symbolPorts(unit: UnitView): SymbolPort[] {
  return unit.ports.filter(p => p.kind === 'material').map(port => {
    if (unit.kind === 'flash_drum' && port.direction === 'outlet') {
      const y = port.name === 'vapor' ? -78 : 78
      return { port, anchor: { x: 49, y }, stem: 'M0 ' + (y < 0 ? -64 : 65) + 'V' + y + 'H49' }
    }
    const sign = port.direction === 'inlet' ? -1 : 1
    const edge = unit.kind === 'flash_drum' ? 36 : unit.kind === 'feed' ? 40 : unit.kind === 'heater' ? 53 : 47
    const x = sign * (edge + 12)
    return { port, anchor: { x, y: 0 }, stem: 'M' + (edge * sign) + ' 0H' + x }
  })
}

type Ends = { inlet?: CanvasPoint, outlet?: CanvasPoint, ambiguous?: boolean }

// A route is purely illustrative. Never infer connectivity from ordering,
// nearby equipment, tags or coordinates, even when devices overlap.
function route({ inlet, outlet, ambiguous }: Ends) {
  if (ambiguous || (!inlet && !outlet)) return
  const from = outlet ?? { x: inlet!.x - 120, y: inlet!.y }
  const to = inlet ?? { x: from.x + 120, y: from.y }
  const middle = (from.x + to.x) / 2
  const start = 'M' + from.x + ' ' + from.y
  if (to.x - from.x >= 80) {
    return {
      from, to, label: { x: middle, y: Math.min(from.y, to.y) - 20 },
      path: start + 'H' + middle + 'V' + to.y + 'H' + to.x,
    }
  }
  const y = Math.min(from.y, to.y) - 116
  return {
    from, to, label: { x: middle, y: y - 20 },
    path: start + 'h28V' + y + 'H' + (to.x - 28) + 'V' + to.y + 'h28',
  }
}

export function modelScene(graph: GraphView, positions: Position[], moving?: Position) {
  const locations = new Map(positions.map(p => [p.unitId, p]))
  if (moving) locations.set(moving.unitId, moving)
  const ends = new Map(graph.streams.map(s => [s.id, {} as Ends]))
  let left = Infinity
  let right = -Infinity
  let top = Infinity
  let bottom = -Infinity
  function include({ x, y }: CanvasPoint, w: number, h: number) {
    left = Math.min(left, x - w)
    right = Math.max(right, x + w)
    top = Math.min(top, y - h)
    bottom = Math.max(bottom, y + h)
  }

  const nodes = graph.units.map(unit => {
    // The protocol validates a complete one-to-one unit/position mapping.
    const position = locations.get(unit.id)!
    const ports = symbolPorts(unit)
    include(position, 94, unit.kind === 'flash_drum' ? 100 : 94)
    for (const { port, anchor } of ports) {
      const pair = port.streamId != null && ends.get(port.streamId)
      if (!pair) continue
      if (pair[port.direction]) pair.ambiguous = true
      pair[port.direction] = { x: position.x + anchor.x, y: position.y + anchor.y }
    }
    return { unit, position, ports }
  })
  const routes = new Map<string, ReturnType<typeof route>>()
  for (const [id, pair] of ends) {
    const line = route(pair)
    if (line) {
      include(line.from, 32, 6)
      include(line.to, 32, 6)
      include(line.label, 56, 18)
    }
    routes.set(id, line)
  }
  let loose = 0
  const x = nodes.length ? left + 80 : 0
  const y = nodes.length ? bottom + 48 : 0
  const streams = diagramObjects(graph).filter(o => o.kind === 'stream').map(object => {
    const line = routes.get(object.id)
    if (line) {
      const pair = ends.get(object.id)!
      const status = !pair.outlet ? '缺少来源' : !pair.inlet ? '外送' : ''
      return { object, line, label: line.label, status }
    }
    // Keep unattached streams discoverable and selectable without drawing
    // a fabricated pipe to an arbitrary unit.
    const label = { x: x + (loose % 4) * 170, y: y + Math.floor(loose / 4) * 68 }
    loose++
    include(label, 80, 26)
    return { object, line, label, status: object.label }
  })
  const bounds = nodes.length || streams.length
    ? { left, top, width: right - left, height: bottom - top }
    : { left: -1, top: -1, width: 2, height: 2 }
  return { bounds, nodes, streams }
}

export function connectionPreview(nodes: ReturnType<typeof modelScene>['nodes'], edit?: TopologyEdit) {
  if (!edit || (edit.kind !== 'connect' && edit.kind !== 'bind')) return
  function locate(target: TopologyPort, direction: PortView['direction']) {
    const node = nodes.find(n => n.unit.id === target.unitId)
    const match = node?.ports.find(p => p.port.direction === direction && p.port.name === target.port)
    if (!node || !match) return
    return { x: node.position.x + match.anchor.x, y: node.position.y + match.anchor.y }
  }
  const outlet = locate(edit.source, 'outlet')
  const inlet = edit.sink ? locate(edit.sink, 'inlet') : undefined
  if (!outlet || (edit.sink && !inlet)) return
  return route({ outlet, inlet })
}
