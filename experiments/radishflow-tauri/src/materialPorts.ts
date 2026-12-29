import type { GraphView, UnitView } from './protocol'

type Connection = { unit: UnitView, port: UnitView['ports'][number] }

export function materialPorts(graph: GraphView, streamId: string): Connection[] {
  if (!graph.streams.some(s => s.id === streamId)) return []
  const connections: Connection[] = []
  for (const unit of graph.units) {
    for (const port of unit.ports) {
      if (port.kind === 'material' && port.streamId === streamId) connections.push({ unit, port })
    }
  }
  return connections
}

export function materialRoute(graph: GraphView, streamId: string) {
  const ports = materialPorts(graph, streamId)
  if (!ports.length) return '未连接'
  const tags = (direction: 'outlet' | 'inlet') => ports.filter(c => c.port.direction === direction)
    .map(c => c.unit.tag).join('、')
  // A material outlet with no consuming unit leaves the flowsheet.
  return (tags('outlet') || '未连接') + ' → ' + (tags('inlet') || '流程外')
}
