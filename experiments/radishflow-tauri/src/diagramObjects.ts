import type { GraphView, UnitView } from './protocol'
import { connectionsByStream } from './materialPorts.ts'

export type ObjectRef = { kind: 'unit' | 'stream', id: string, attachment?: string }
export type DiagramObject = ObjectRef & { tag: string, name: string, label: string, type: string }

export function unitLabel(kind: string) {
  switch (kind) {
    case 'feed': return '进料'
    case 'heater': return '加热器'
    case 'valve': return '节流阀'
    case 'flash_drum': return '闪蒸罐'
    default: return kind
  }
}

// Only the example has fixed artwork and a downstream product watch. The
// latter can still report one missing product independently from the other.
export function sampleConnections(graph: GraphView) {
  if (graph.documentId !== 'doc-pr76-acyclic' || graph.units.length !== 4) return
  const unit = (id: string, kind: string) => graph.units.find(u => u.id === id && u.kind === kind)
  const feed = unit('u-feed', 'feed')
  const heater = unit('u-heater', 'heater')
  const valve = unit('u-valve', 'valve')
  const flash = unit('u-flash', 'flash_drum')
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

export function sampleDrawing(graph: GraphView) {
  const d = sampleConnections(graph)
  if (!d || graph.streams.length !== 5 || d.feed.ports.length !== 1 || d.heater.ports.length !== 2 ||
      d.valve.ports.length !== 2 || d.flash.ports.length !== 3 || d.inlet?.id !== 's-feed' ||
      d.heated?.id !== 's-heated' || d.throttled?.id !== 's-throttled' ||
      d.vapor?.id !== 's-vap' || d.liquid?.id !== 's-liq') return
  return { ...d, inlet: d.inlet, heated: d.heated, throttled: d.throttled, vapor: d.vapor, liquid: d.liquid }
}

export function diagramObjects(graph: GraphView | null): DiagramObject[] {
  if (!graph) return []
  const d = sampleDrawing(graph)
  const units = d ? [d.feed, d.heater, d.valve, d.flash] : graph.units
  const streams = d ? [d.inlet, d.heated, d.throttled, d.vapor, d.liquid] : graph.streams
  const objects: DiagramObject[] = units.map(({ id, tag, name, kind }) =>
    ({ kind: 'unit', id, tag, name, label: unitLabel(kind), type: kind }))
  const ports = connectionsByStream(graph)
  const labels = ['原料进料', '加热出口', '节流出口', '气相产品', '液相产品']
  streams.forEach(({ id, tag, name }, i) => {
    // Reconnecting a pipe invalidates an earlier search hit even if its ID
    // survives. Names, display tags and iteration order never affect this.
    const ends = ports.get(id)!.map(({ unit, port }) => JSON.stringify([unit.id, port.direction, port.name]))
    const attachment = JSON.stringify(ends.sort())
    const label = d ? labels[i] : ends.length ? '物料流股' : '未连接流股'
    objects.push({ kind: 'stream', id, tag, name, label, type: '物流', attachment })
  })
  return objects
}

export function sameObject(a: ObjectRef | undefined, b: ObjectRef) {
  return a?.kind === b.kind && a.id === b.id &&
    (a.attachment === undefined || b.attachment === undefined || a.attachment === b.attachment)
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
