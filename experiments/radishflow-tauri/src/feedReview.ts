import type { ComponentView, FeedCell, FeedDraftView, FeedTarget } from './protocol'

export type FeedField = { id: string, label: string, target: FeedTarget, cell: FeedCell }

export function feedFields(feed: FeedDraftView, components: ComponentView[]) {
  const states: FeedField[] = [
    { id: 'spec-value', label: '进料温度', target: { kind: 'temperature' }, cell: feed.temperature },
    { id: 'feed-pressure', label: '进料绝压', target: { kind: 'pressure' }, cell: feed.pressure },
    { id: 'feed-flow', label: '总摩尔流量', target: { kind: 'flow' }, cell: feed.flow },
  ]
  const names = new Map(components.map(c => [c.id, c.name]))
  const fractions = feed.fractions.map(cell => {
    const { componentId } = cell
    return {
      id: 'feed-fraction-' + componentId,
      label: names.get(componentId) || componentId,
      target: { kind: 'fraction' as const, componentId },
      cell,
    }
  })
  const all = [...states, ...fractions]
  return { states, fractions, changed: all.filter(f => f.cell.dirty).length }
}

// The host always sends the sum in mol/mol and owns the tolerance decision.
export function feedTotal({ total, normalized, fractions }: FeedDraftView) {
  const unit = fractions[0]?.unit
  if (total == null || !Number.isFinite(total) || !unit) return '合计待核对'
  const scale = unit === 'mol%' ? 100 : 1
  const value = total * scale
  const rounded = Number(value.toPrecision(12))
  const displayed = !normalized && rounded === scale ? value : rounded
  const summary = '合计 ' + displayed + ' ' + unit
  if (normalized || total === 1) return summary
  const delta = Number((Math.abs(1 - total) * scale).toPrecision(10))
  return summary + (total < 1 ? ' · 还差 ' : ' · 超出 ') + delta + ' ' + unit
}
