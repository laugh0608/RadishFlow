import type { GraphView, UnitView, Snapshot } from './protocol'

type Connection = { unit: UnitView, port: UnitView['ports'][number] }

function connectionsByStream(graph: GraphView) {
  const connections = new Map(graph.streams.map(s => [s.id, [] as Connection[]]))
  for (const unit of graph.units) {
    for (const port of unit.ports) {
      if (port.kind === 'material' && port.streamId != null) connections.get(port.streamId)?.push({ unit, port })
    }
  }
  return connections
}

export function materialPorts(graph: GraphView, streamId: string): Connection[] {
  return connectionsByStream(graph).get(streamId) ?? []
}

// Follow the reviewed material outlet, never the visible tag or grid order.
export function feedSource(snapshot: Snapshot, streamId: string) {
  const { graph, drafts } = snapshot
  const feed = drafts.find(d => d.feed?.streamId === streamId)?.feed
  if (!graph || !feed) return
  return materialPorts(graph, streamId).find(({ unit, port }) =>
    unit.id === feed.unitId && unit.kind === 'feed' && port.direction === 'outlet')?.unit
}

function route(ports: Connection[]) {
  if (!ports.length) return '未连接'
  const tags = (direction: 'outlet' | 'inlet') => ports.filter(c => c.port.direction === direction)
    .map(c => c.unit.tag).join('、')
  // A material outlet with no consuming unit leaves the flowsheet.
  return (tags('outlet') || '未连接') + ' → ' + (tags('inlet') || '流程外')
}

export function materialRoute(graph: GraphView, streamId: string) {
  return route(materialPorts(graph, streamId))
}

export function materialRoutes(graph: GraphView) {
  const routes = new Map<string, string>()
  for (const [id, ports] of connectionsByStream(graph)) routes.set(id, route(ports))
  return routes
}
