import type { GraphView, PackageSummary } from './protocol'

export type Selection = { candidateId: string, ids: string[] }

// The bundled sample uses a different manifest order than its feed. Keep
// labels, selections and mole fractions attached to stable IDs.
export function reviewComponents(graph: GraphView, info: PackageSummary | null,
  candidateId: string | null, draft?: Selection) {
  const feed = graph.streams.find(s => s.feed)
  const offered = new Set(info?.componentIds)
  const required = new Set(graph.components.map(c => c.id))
  const checked = new Set(candidateId && draft?.candidateId === candidateId ? draft.ids : required)
  const rows = graph.components.map(c => ({
    ...c, available: offered.has(c.id), selected: checked.has(c.id),
    fraction: feed?.feed?.overallMoleFractions[c.id],
  }))
  const ids = rows.filter(r => r.available && r.selected).map(r => r.id)
  const matching = !!info && required.size === 4 && rows.length === required.size &&
    offered.size === required.size && offered.size === info.componentIds.length &&
    rows.every(r => r.available)
  const missing = rows.filter(r => !r.selected).map(r => r.name)
  const warning = info && !matching ? '包内组分与工程不匹配，请重新核对物性包。'
    : missing.length ? (feed?.tag ?? '进料') + ' 仍引用 ' + missing.join('、') + '，请补选。' : ''
  return { rows, ids, warning, matching, feed }
}
