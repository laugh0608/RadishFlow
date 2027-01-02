import type { BasisView } from './basisProtocol.ts'
import type { GraphView, PackageSummary } from './protocol'

export type Selection = { candidateId: string, ids: string[] }

// For an existing declaration even the empty selection is meaningful.
// A new preview never inherits a previous candidate's uncommitted choices.
export function reviewBasis(graph: GraphView, basis: BasisView, candidateId: string | null, draft?: Selection) {
  const current = new Map(graph.components.map(c => [c.id, c.name]))
  const initial = candidateId && !graph.propertyPackageId
    ? basis.components.map(c => c.id) : [...current.keys()]
  const checked = new Set(candidateId && candidateId === draft?.candidateId ? draft.ids : initial)
  const rows = basis.components.map(row => ({
    ...row, name: current.get(row.id) ?? row.name, selected: checked.has(row.id),
  }))
  const ids = rows.filter(row => row.selected).map(row => row.id)
  const added = ids.filter(id => !current.has(id))
  const removed = rows.filter(row => !row.selected && current.has(row.id))
  const affected = [...new Set(removed.flatMap(row => row.streamIds))]
  const missing = removed.filter(row => row.streamIds.length)
  return { rows, ids, added, removed, affected, missing }
}

export function modelFeeds(graph: GraphView, basis: BasisView) {
  const streams = new Map(graph.streams.map(s => [s.id, s]))
  const reviews = new Set(basis.reviews.map(row => row.streamId))
  return graph.units.filter(u => u.kind === 'feed').map(unit => {
    const id = unit.ports.find(p => p.kind === 'material' && p.direction === 'outlet')?.streamId
    const stream = id ? streams.get(id) : undefined
    const fractions = stream?.feed?.overallMoleFractions
    const missing = fractions ? graph.components.filter(c => !Object.hasOwn(fractions, c.id)) : []
    const incomplete = missing.length ? '缺 ' + missing.length + ' 项' : ''
    const needsReview = id && reviews.has(id)
    const state = !stream ? '未接出口' : !fractions ? '待配置' :
      needsReview ? '待复核' + (incomplete ? ' · ' + incomplete : '') : incomplete || '已配置'
    return { unit, stream, state }
  })
}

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
