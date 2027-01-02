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

// PR76 keeps a fallback composition on an absent outlet for bookkeeping.
export function emptyOutlet(result?: StreamResult) {
  return result?.totalMolarFlowMolS === 0 && result.phases?.length === 0
}

export const emptyComposition = '零流量，组成无定义'

export function composition(components: ComponentView[], result?: StreamResult) {
  const values = emptyOutlet(result) ? undefined : result?.overallMoleFractions
  const fractions = components.map(c => values?.[c.id])
  const total = fractions.length && fractions.every(x => x != null)
    ? fractions.reduce((sum, x) => sum + x, 0) : undefined
  return [...fractions, total].map(molarPercent)
}

export const propertyKeys = ['temperatureK', 'pressurePa', 'totalMolarFlowMolS', 'overallMolarEnthalpyJPerMol'] as const
export const propertyNames = ['温度', '压力', '流量', '摩尔焓']
export const propertyUnits = ['K', 'Pa', 'mol/s', 'J/mol']
export const propertiesLabels = propertyNames.map((label, i) => label + ' (' + propertyUnits[i] + ')')

export function properties(s?: StreamResult) {
  return propertyKeys.map(key => s?.[key])
}
