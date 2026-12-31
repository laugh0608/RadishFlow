import type { ComponentView, GraphView, Snapshot, StreamResult } from './protocol'

// Match reading() for the whole table without scanning both lists per row.
export function streamRows(graph: GraphView, snapshot: Snapshot) {
  const results = new Map<string, StreamResult>()
  if (snapshot.graph && snapshot.result && snapshot.graph.documentId === graph.documentId) {
    const current = new Set(snapshot.graph.streams.map(s => s.id))
    for (const result of snapshot.result.readings.streams) {
      if (current.has(result.id) && !results.has(result.id)) results.set(result.id, result)
    }
  }
  return graph.streams.map(({ id, tag, name }) => ({ id, tag, name, result: results.get(id) }))
    .sort((a, b) => a.tag.localeCompare(b.tag))
}

export function valueText(value: number | null | undefined, digits = 6) {
  if (value == null || !Number.isFinite(value)) return '—'
  if (value !== 0 && Math.abs(value) < 10 ** -digits) return value.toExponential(3)
  return value.toFixed(digits)
}

export function molarPercent(value?: number) {
  return value == null ? undefined : value * 100
}

export function composition(components: ComponentView[], result?: StreamResult) {
  const fractions = components.map(c => result?.overallMoleFractions[c.id])
  const total = fractions.length && fractions.every(x => x != null)
    ? fractions.reduce((sum, x) => sum + x, 0) : undefined
  return [...fractions, total].map(molarPercent)
}

export const propertyKeys = ['temperatureK', 'pressurePa', 'totalMolarFlowMolS', 'overallMolarEnthalpyJPerMol'] as const
export const propertiesLabels = ['温度 (K)', '压力 (Pa)', '流量 (mol/s)', '摩尔焓 (J/mol)']

export function properties(s?: StreamResult) {
  return propertyKeys.map(key => s?.[key])
}
