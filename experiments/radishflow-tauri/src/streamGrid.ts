import type { ComponentView } from './protocol'
import type { TableTab } from './streamNavigation'
import { propertyKeys, propertiesLabels } from './streamValues.ts'

// Column identity must survive translation, reordering and duplicate labels.
export function streamColumns(tab: TableTab, components: ComponentView[]) {
  const common = [{ key: 'tag', label: '物流' }, { key: 'name', label: '名称' }]
  if (tab === 'composition') return [
    ...common,
    ...components.map(c => ({ key: 'component:' + c.id, label: c.id + ' (mol%)' })),
    { key: 'total', label: '合计 (mol%)' },
  ]
  return [...common, { key: 'route', label: '来源 → 去向' },
    ...propertyKeys.map((key, i) => ({ key, label: propertiesLabels[i] }))]
}

export type Cell = { id: string, column: string }

export function moveCell(event: KeyboardEvent, from: Cell, ids: string[], columns: { key: string }[], page: number) {
  if (event.defaultPrevented || event.isComposing || event.keyCode === 229 ||
      event.metaKey || event.ctrlKey || event.altKey || event.shiftKey) return
  let row = ids.indexOf(from.id)
  let col = columns.findIndex(c => c.key === from.column)
  if (row === -1 || col === -1) return
  switch (event.key) {
    case 'ArrowLeft': col--; break
    case 'ArrowRight': col++; break
    case 'ArrowUp': row--; break
    case 'ArrowDown': row++; break
    case 'Home': col = 0; break
    case 'End': col = columns.length - 1; break
    case 'PageUp': row -= Math.max(1, page); break
    case 'PageDown': row += Math.max(1, page); break
    default: return
  }
  return {
    id: ids[Math.max(0, Math.min(row, ids.length - 1))],
    column: columns[Math.max(0, Math.min(col, columns.length - 1))].key,
  }
}
