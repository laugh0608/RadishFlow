import type { GraphView, StreamView, UnitView } from './protocol'
import type { Device } from './streamNavigation'

export type ObjectRef = { kind: 'unit' | 'stream', id: string }
export type DiagramObject = ObjectRef & { tag: string, name: string, label: string, type: string }

export function deviceFor(id: string): Device | undefined {
  switch (id) {
    case 'u-feed': return 'feedTemperature'
    case 'u-heater': return 'heaterDuty'
    case 'u-valve': return 'u-valve'
    case 'u-flash': return 'u-flash'
  }
}

// Search only the objects drawn by this sample. A product is the outlet
// stream, and a process pipe must be connected at both ends.
export function sampleDrawing(graph: GraphView) {
  const unit = (id: string) => graph.units.find(u => u.id === id)
  const feed = unit('u-feed')
  const heater = unit('u-heater')
  const valve = unit('u-valve')
  const flash = unit('u-flash')
  if (!feed || !heater || !valve || !flash) return
  function outlet(source: UnitView, name: string, sink?: UnitView) {
    const id = source.ports.find(p => p.name === name && p.kind === 'material' && p.direction === 'outlet')?.streamId
    if (!id || (sink && !sink.ports.some(p => p.name === 'inlet' && p.kind === 'material' &&
        p.direction === 'inlet' && p.streamId === id))) return
    return graph.streams.find(s => s.id === id)
  }
  return {
    feed, heater, valve, flash,
    inlet: outlet(feed, 'outlet', heater), heated: outlet(heater, 'outlet', valve),
    throttled: outlet(valve, 'outlet', flash), vapor: outlet(flash, 'vapor'), liquid: outlet(flash, 'liquid'),
  }
}

export function diagramObjects(graph: GraphView | null): DiagramObject[] {
  const drawing = graph && sampleDrawing(graph)
  if (!drawing) return []
  const objects: DiagramObject[] = []
  function unit({ id, tag, name, kind }: UnitView, label: string) {
    objects.push({ kind: 'unit', id, tag, name, label, type: kind })
  }
  function stream(s: StreamView | undefined, label: string) {
    if (!s || objects.some(o => o.kind === 'stream' && o.id === s.id)) return
    objects.push({ kind: 'stream', id: s.id, tag: s.tag, name: s.name, label, type: '物流' })
  }
  unit(drawing.feed, '进料')
  unit(drawing.heater, '加热器')
  unit(drawing.valve, '节流阀')
  unit(drawing.flash, '闪蒸罐')
  stream(drawing.inlet, '原料进料')
  stream(drawing.heated, '加热出口')
  stream(drawing.throttled, '节流出口')
  stream(drawing.vapor, '气相产品')
  stream(drawing.liquid, '液相产品')
  return objects
}

export function sameObject(a: ObjectRef | undefined, b: ObjectRef) {
  return a?.kind === b.kind && a.id === b.id
}

export function searchText(query: string) {
  return query.trim().replace(/^[/／]/, '').trim()
}

export function findObjects(graph: GraphView | null, query: string) {
  const text = searchText(query).toLowerCase()
  const matches = diagramObjects(graph).map(item => {
    const fields = [item.tag, item.label, item.name, item.type, item.id].map(s => s.toLowerCase())
    return { item, exact: fields.includes(text), matches: fields.some(s => s.includes(text)) }
  }).filter(row => row.matches)
  const exact = matches.filter(row => row.exact)
  return { items: matches.map(row => row.item), exact: exact.length === 1 ? exact[0].item : undefined }
}
