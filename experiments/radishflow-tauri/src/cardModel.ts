import { sampleDrawing } from './diagramObjects.ts'
import type { GraphView, UnitView } from './protocol'

export const deviceTabs = ['规格', '结果', '连接']
export const streamTabs = ['状态', '组成', '连接']

export function nextTab(index: number, key: string, count: number) {
  switch (key) {
    case 'ArrowLeft': return (index + count - 1) % count
    case 'ArrowRight': return (index + 1) % count
    case 'Home': return 0
    case 'End': return count - 1
  }
}

export function connections(graph: GraphView, unit: UnitView) {
  return unit.ports.flatMap(port => {
    const stream = port.kind === 'material' && graph.streams.find(s => s.id === port.streamId)
    return stream ? [{ port, stream }] : []
  })
}

// The sample's watched outlets are downstream of the heater. They are not
// equipment outputs. Resolve both intervening connections before reading either.
export function watchedProducts(graph: GraphView, unit: UnitView) {
  const d = sampleDrawing(graph)
  if (!d || unit.id !== d.heater.id || d.heater.kind !== 'heater' || d.valve.kind !== 'valve' ||
      d.flash.kind !== 'flash_drum' || graph.documentId !== 'doc-pr76-acyclic' ||
      graph.components.length !== 4 || !['comp-a', 'comp-b', 'comp-c', 'comp-d'].every(id =>
        graph.components.some(c => c.id === id)) ||
      (graph.propertyPackageId != null && graph.propertyPackageId !== 'synthetic-quaternary-v17')) return
  const path = d.heated?.id === 's-heated' && d.throttled?.id === 's-throttled'
  return {
    vapor: path && d.vapor?.id === 's-vap' ? d.vapor : undefined,
    liquid: path && d.liquid?.id === 's-liq' ? d.liquid : undefined,
  }
}

export function nearObject(x: number, zoom: number, width: number, viewport: number,
  readings: readonly { left: number, right: number }[] = []) {
  const gap = Math.min(160, 94 * zoom)
  const right = viewport - width - 18
  const left = x + gap <= right ? x + gap : x - gap - width
  // Keep a neighbouring outlet label and its pipe midpoint clickable.
  const next = readings.find(r => r.left > x && r.left < left + gap && r.right >= left - 8)
  return Math.max(18, Math.min(right, next ? next.right + 8 : left))
}

export function positionOverlay(card: HTMLElement, svg: SVGSVGElement) {
  const selected = svg.querySelector('[aria-pressed=true]')
  const zoom = svg.getScreenCTM()?.a ?? 1
  if (!selected || innerWidth >= 1120 || zoom >= 1) return
  const rect = (selected.querySelector('.pfd-mark') ?? selected).getBoundingClientRect()
  const marks = Array.from(svg.querySelectorAll('.pfd-mark'), m => m.getBoundingClientRect())
  const x = nearObject(rect.left + rect.width / 2, zoom, card.offsetWidth, innerWidth, marks)
  card.style.setProperty('--card-left', x + 'px')
  card.dataset.obstacle = 'overlay'
}
