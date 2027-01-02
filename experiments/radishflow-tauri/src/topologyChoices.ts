// A temporary selection refers to named ports. Only a Rust preview can
// authorize a change, including creating an ID for a new material stream.
import { connectionsByStream } from './materialPorts.ts'
import type { GraphView, TopologyEdit, TopologyPort } from './protocol'

type End = 'source' | 'sink'
export type WireChoice = {
  streamId: string
  source: TopologyPort | null
  sink: TopologyPort | null
  external: boolean
}

export function portKey(p: TopologyPort | null) {
  return p ? JSON.stringify([p.unitId, p.port]) : ''
}

// Only abbreviate the visible label. A stream keeps its ID when reconnected,
// so neither the prefix nor the original port in this tag identifies a binding.
export function streamLabel(tag: string) {
  const generated = /^stream-((?:feed|heater|valve|flash)-[1-9]\d*)-(outlet|liquid|vapor)(?:-([1-9]\d*))?$/.exec(tag)
  if (!generated) return tag
  return generated[1] + '·' + generated[2][0] + (generated[3] ?? '')
}

export function endpointName(name: string) {
  switch (name) {
    case 'vapor': return '气相出口'
    case 'liquid': return '液相出口'
    case 'outlet': return '出口'
    case 'inlet': return '入口'
    default: return name
  }
}

export function canOpenBinding(choice?: WireChoice) {
  return !choice || (!choice.streamId && !choice.source && !choice.sink && !choice.external)
}

export function wireChoice(graph: GraphView, streamId = ''): WireChoice {
  const old = streamId ? connectionsByStream(graph).get(streamId) : undefined
  function endpoint(direction: 'inlet' | 'outlet') {
    const found = old?.find(c => c.port.direction === direction)
    return found ? { unitId: found.unit.id, port: found.port.name } : null
  }
  const source = endpoint('outlet')
  const sink = endpoint('inlet')
  return { streamId, source, sink, external: !!source && !sink }
}

// Compute the excluded units once for each side. The edge under review
// disappears before testing the candidate, even when changing its source.
function blocked(graph: GraphView, streamId: string, fixed: TopologyPort | null, end: End) {
  const seen = new Set<string>()
  if (!fixed) return seen
  const edges = new Map<string, string[]>()
  for (const [id, ports] of connectionsByStream(graph)) {
    if (id === streamId) continue
    const source = ports.find(c => c.port.direction === 'outlet')?.unit.id
    const sink = ports.find(c => c.port.direction === 'inlet')?.unit.id
    if (!source || !sink) continue
    const [from, to] = end === 'source' ? [source, sink] : [sink, source]
    if (!edges.has(from)) edges.set(from, [])
    edges.get(from)!.push(to)
  }
  const stack = [fixed.unitId]
  while (stack.length) {
    const id = stack.pop()!
    if (seen.has(id)) continue
    seen.add(id)
    for (const next of edges.get(id) ?? []) stack.push(next)
  }
  return seen
}

export function wireOptions(graph: GraphView, choice: WireChoice) {
  const { streamId, source, sink, external } = choice
  const current = wireChoice(graph, streamId)
  const sourceChanged = portKey(source) !== portKey(current.source)
  const sinkChanged = portKey(sink) !== portKey(current.sink)
  const change = sourceChanged || sinkChanged
  function optionsFor(end: End) {
    const fixed = end === 'source' ? sink : source
    const cycle = blocked(graph, streamId, fixed, end)
    const direction = end === 'source' ? 'outlet' : 'inlet'
    const requireSource = end === 'sink' && current.sink && !current.source
    const keep = (current.source || current.sink) && (end === 'source' ? sinkChanged : sourceChanged)
    return graph.units.flatMap(unit => unit.ports.filter(p => p.kind === 'material' && p.direction === direction)
      .map(p => {
        const port = { unitId: unit.id, port: p.name }
        const key = portKey(port)
        const selected = key === portKey(choice[end])
        const reason = p.streamId && p.streamId !== streamId ? '已占用'
          : requireSource && !selected ? '请先补接来源'
          : keep && key !== portKey(current[end]) ? '每次只能改接一端'
          : fixed?.unitId === unit.id ? '不能连接自身'
          : cycle.has(unit.id) ? '会形成回路' : ''
        const label = unit.tag + ' · ' + endpointName(p.name) + (unit.tag === unit.id ? '' : ' · ' + unit.id)
        return { port, key, selected, reason, label, end }
      }))
  }
  const sources = optionsFor('source')
  const sinks = optionsFor('sink')
  const byKey = new Map([...sources, ...sinks].map(p => [p.key, p]))
  let edit: TopologyEdit | undefined
  const known = !streamId || graph.streams.some(s => s.id === streamId)
  if (known && source && change && sources.some(p => p.selected && !p.reason) &&
      (sink ? sinks.some(p => p.selected && !p.reason) : external && !current.sink)) {
    edit = streamId ? { kind: 'bind', streamId, source, sink } : { kind: 'connect', source, sink }
  }
  return { sources, sinks, byKey, current, change, edit }
}

export type WireOptions = ReturnType<typeof wireOptions>
export type PortChoice = WireOptions['sources'][number]

export function choosePort(choice: WireChoice, option: PortChoice) {
  if (option.reason) return choice
  return { ...choice, [option.end]: option.port, external: option.end === 'source' && choice.external }
}
