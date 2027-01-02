import type { ComponentView, Snapshot, StreamResult } from './protocol'
import { connectionsByStream } from './materialPorts.ts'
import { emptyOutlet, propertyKeys, propertiesLabels } from './streamValues.ts'

export type Pair = { reference: string, other: string, key: string }
type Choice = {
  id: string
  label: string
  route: string
  attachment: string
  result: StreamResult
}

export function comparisonOptions({ graph, result }: Snapshot, scope: string, selected?: string | null) {
  const choices = new Map<string, Choice>()
  const blocked = (reason: string) => ({ choices, reason, initial: undefined, pair: () => undefined })
  if (!graph || !result) return blocked('请先取得当前结果')
  const readings = new Map(result.readings.streams.map(s => [s.id, s]))
  const links = connectionsByStream(graph)
  if (readings.size !== result.readings.streams.length || links.size !== graph.streams.length) {
    return blocked('流股标识重复')
  }

  const products = new Map<string, Map<string, string>>()
  for (const { id, tag, name } of graph.streams) {
    const row = readings.get(id)
    const ports = links.get(id)!
    const outlets = ports.filter(c => c.port.direction === 'outlet')
    const inlets = ports.filter(c => c.port.direction === 'inlet')
    if (!row || outlets.length !== 1 || inlets.length > 1) continue
    const source = outlets[0]
    const end = ({ unit, port }: typeof source) => unit.tag + ' / ' + port.name
    const route = end(source) + ' → ' + (inlets.length ? end(inlets[0]) : '流程外')
    const attachment = JSON.stringify([...outlets, ...inlets].map(({ unit, port }) => [unit.id, unit.kind, port.name]))
    choices.set(id, { id, label: [tag, name, id].join(' · '), route, attachment, result: row })
    const { unit, port } = source
    if (unit.kind === 'flash_drum' && (port.name === 'vapor' || port.name === 'liquid')) {
      const pair = products.get(unit.id) ?? new Map<string, string>()
      pair.set(port.name, id)
      products.set(unit.id, pair)
    }
  }

  if (choices.size < 2) return blocked('至少需要两股已连接的当前结果')
  // Store identity only. Even a surviving stream ID may now have a different source or sink.
  const identity = [scope, result.resultId, graph.revision, graph.propertyPackageId, graph.components.map(c => c.id).sort()]
  function pair(reference: string, other: string): Pair | undefined {
    const a = choices.get(reference)
    const b = choices.get(other)
    if (!a || !b || reference === other) return
    return { reference, other, key: JSON.stringify([identity, reference, a.attachment, other, b.attachment]) }
  }
  let initial: Pair | undefined
  for (const ports of products.values()) {
    const vapor = ports.get('vapor')
    const liquid = ports.get('liquid')
    if (!vapor || !liquid) continue
    const candidate = pair(vapor, liquid)
    if (selected === vapor || selected === liquid) {
      initial = candidate
      break
    }
    initial ??= candidate
  }
  if (!initial) {
    const [first, second] = [...choices.keys()].sort()
    const reference = selected && choices.has(selected) ? selected : first
    initial = pair(reference, reference === first ? second : first)
  }
  return { choices, reason: undefined, initial, pair }
}

type Value = number | null | undefined
type ComparisonRow = { key: string, label: string, values: Value[] }

export function comparisonRows(components: ComponentView[], a: StreamResult, b: StreamResult) {
  const rows: ComparisonRow[] = []
  function add(key: string, label: string, x: Value, y: Value, scale = 1) {
    // Subtract raw readings before converting fractions to percentage points or formatting.
    const delta = x == null || y == null ? undefined : (y - x) * scale
    rows.push({ key, label, values: [x == null ? undefined : x * scale, y == null ? undefined : y * scale, delta] })
  }
  propertyKeys.forEach((key, i) => add(key, propertiesLabels[i], a[key], b[key]))
  for (const { id } of components) {
    add('component:' + id, id + ' (mol%)', emptyOutlet(a) ? undefined : a.overallMoleFractions[id],
      emptyOutlet(b) ? undefined : b.overallMoleFractions[id], 100)
  }
  for (const phase of ['vapor', 'liquid'] as const) {
    const name = phase === 'vapor' ? '气相' : '液相'
    const x = a.phases.find(p => p.label === phase)
    const y = b.phases.find(p => p.label === phase)
    add(phase + ':fraction', name + '分率 (mol/mol)', x?.phaseFraction, y?.phaseFraction)
    add(phase + ':flow', name + '流量 (mol/s)', x && a.totalMolarFlowMolS * x.phaseFraction,
      y && b.totalMolarFlowMolS * y.phaseFraction)
    add(phase + ':enthalpy', name + '摩尔焓 (J/mol)', x?.molarEnthalpyJPerMol, y?.molarEnthalpyJPerMol)
    for (const { id } of components) {
      add(phase + ':' + id + ':composition', name + ' · ' + id + ' (mol%)',
        x?.moleFractions[id], y?.moleFractions[id], 100)
    }
  }
  return rows
}
