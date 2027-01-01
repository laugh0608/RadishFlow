import type { GraphView, UnitView, Snapshot } from './protocol'

type Connection = { unit: UnitView, port: UnitView['ports'][number] }

export function connectionsByStream(graph: GraphView) {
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

export function feedOutletOwner(ports: Connection[]) {
  const sources = ports.filter(c => c.port.direction === 'outlet')
  if (sources.length !== 1) return
  const { unit } = sources[0]
  if (unit.kind === 'feed' && unit.ports.filter(p => p.kind === 'material' && p.direction === 'outlet').length === 1) {
    return unit
  }
}

// Follow the reviewed material outlet, never the visible tag or grid order.
export function feedSource(snapshot: Snapshot, streamId: string) {
  const { graph, drafts } = snapshot
  const owners = drafts.filter(d => d.feed?.streamId === streamId)
  if (!graph || owners.length !== 1) return
  const draft = owners[0]
  const source = feedOutletOwner(materialPorts(graph, streamId))
  if (source && source.id === draft.unitId && source.id === draft.feed?.unitId) return source
}

// A pressure hint is safe only on a single unambiguous upstream chain.
export function pressureFeed(snapshot: Snapshot) {
  const { graph, issue } = snapshot
  if (!graph || issue?.code !== 'solver.step.parameter' || issue.unitIds.length !== 1) return
  let unit = graph.units.find(u => u.id === issue.unitIds[0])
  if (unit?.kind !== 'valve') return
  const links = connectionsByStream(graph)
  const visited = new Set<string>()
  while (!visited.has(unit.id)) {
    visited.add(unit.id)
    const inlets = unit.ports.filter(p => p.kind === 'material' && p.direction === 'inlet')
    const id = inlets.length === 1 && inlets[0].streamId
    if (!id) return
    const sources: Connection[] = (links.get(id) ?? []).filter(c => c.port.direction === 'outlet')
    if (sources.length !== 1) return
    unit = sources[0].unit
    if (unit.kind === 'feed') return feedSource(snapshot, id)
  }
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
