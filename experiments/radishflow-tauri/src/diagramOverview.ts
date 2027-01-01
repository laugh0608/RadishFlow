import { diagramObjects, type DiagramObject } from './diagramObjects.ts'
import { connectionsByStream } from './materialPorts.ts'
import type { GraphView, PortView, Snapshot, StreamResult } from './protocol'

type OverviewRow = {
  object: DiagramObject
  links: string[]
  reading?: StreamResult
}

const portKinds = { material: '物料', energy: '能量', information: '信息' }

// The overview and the object finder share the same identities. Port references
// survive incomplete graphs and must never pick another stream with the same tag.
export function overviewRows(graph: GraphView, result: Snapshot['result']): OverviewRow[] {
  const ports = new Map(graph.units.map(u => [u.id, u.ports]))
  const streams = new Map(graph.streams.map(s => [s.id, s]))
  const readings = new Map(result?.readings.streams.map(r => [r.id, r]))
  const routes = connectionsByStream(graph)

  function describePort({ direction, kind, name, streamId }: PortView) {
    const port = portKinds[kind] + (direction === 'inlet' ? '入口' : '出口') + ' ' + name
    if (streamId == null) return port + ' · 未连接'
    if (kind !== 'material') return port + ' · ' + streamId
    const stream = streams.get(streamId)
    return port + ' · ' + (stream ? stream.tag + ' (' + stream.id + ')' : '缺少流股 ' + streamId)
  }

  return diagramObjects(graph).map(object => {
    if (object.kind === 'stream') {
      const ends = routes.get(object.id) ?? []
      const links = ends.map(({ unit, port }) => {
        const side = port.direction === 'outlet' ? '上游' : '下游'
        return side + ' · ' + unit.tag + ' (' + unit.id + ') · ' + port.name
      })
      if (!ends.length) links.push('未连接')
      else if (!ends.some(c => c.port.direction === 'inlet')) links.push('去向 · 流程外')
      else if (!ends.some(c => c.port.direction === 'outlet')) links.push('上游 · 未连接')
      return { object, links, reading: readings.get(object.id) }
    }
    const links = ports.get(object.id)?.map(describePort)
    return { object, links: links?.length ? links : ['暂无端口'] }
  })
}
