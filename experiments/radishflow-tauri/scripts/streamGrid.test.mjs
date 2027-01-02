import assert from 'node:assert/strict'
import test from 'node:test'
import { moveCell, streamColumns } from '../src/streamGrid.ts'
import { revealCell } from '../src/streamGridFocus.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'

const components = Array.from({ length: 32 }, (_, i) => ({ id: 'x:' + i }))
const ids = Array.from({ length: 320 }, (_, i) => 's' + i)
const columns = streamColumns('composition', components)
const start = { id: ids[0], column: 'tag' }
const end = { id: ids.at(-1), column: 'total' }
const move = (from, key, extra = {}, page = 8) => moveCell({ key, ...extra }, from, ids, columns, page)

test('long sheet arrows, Home/End and page movement respect both edges and the visible column order', () => {
  for (const key of ['ArrowLeft', 'ArrowUp', 'PageUp', 'Home']) assert.deepEqual(move(start, key), start)
  for (const key of ['ArrowRight', 'ArrowDown', 'PageDown', 'End']) assert.deepEqual(move(end, key), end)
  const last = move(end, 'ArrowLeft')
  assert.deepEqual(last, { id: 's319', column: 'component:x:31' })
  assert.deepEqual(move(last, 'Home'), { id: 's319', column: 'tag' })
  assert.deepEqual(move(last, 'End'), end)
  assert.deepEqual(move(last, 'PageUp'), { ...last, id: 's311' })
  assert.deepEqual(move(last, 'PageUp', {}, 0), move(last, 'ArrowUp'))
  assert.deepEqual(move(start, 'ArrowDown', { repeat: true }), { ...start, id: 's1' })
  assert.deepEqual(move(start, 'PageDown', {}, 500), { ...start, id: 's319' })
  const values = streamColumns('values', components)
  assert.equal(moveCell({ key: 'ArrowRight' }, { ...start, column: 'route' }, ids, values, 1).column, 'temperatureK')
  assert.equal(moveCell({ key: 'End' }, start, ids, values, 1).column, 'overallMolarEnthalpyJPerMol')
})

test('browser selection, Tab, IME and missing targets are left alone', () => {
  for (const key of ['Tab', 'Enter', 'Escape', 'c', 'r']) assert.equal(move(start, key), undefined)
  for (const key of ['metaKey', 'shiftKey', 'altKey', 'ctrlKey', 'isComposing', 'defaultPrevented']) {
    assert.equal(move(start, 'ArrowRight', { [key]: true }), undefined)
  }
  assert.equal(move(start, 'End', { keyCode: 229 }), undefined)
  assert.equal(move({ ...start, id: 'deleted' }, 'ArrowDown'), undefined)
  assert.equal(move({ ...start, column: 'component:deleted' }, 'ArrowRight'), undefined)
})

test('sticky headers, partially visible returns and viewport changes use measured geometry', () => {
  const rect = bounds => ({ getBoundingClientRect: () => bounds })
  const grid = {
    ...rect({ top: 20, left: 10 }), clientHeight: 200, clientWidth: 600,
    scrollTop: 500, scrollLeft: 340, querySelector: () => rect({ height: 40 }),
  }
  const bounds = { top: 205, bottom: 245, left: 586, right: 710, width: 124 }
  const row = { ...rect(bounds), cells: [rect({ width: 115 })] }
  const cell = { ...rect(bounds), closest: () => row, dataset: { column: 'total' } }
  const scroll = () => [grid.scrollLeft, grid.scrollTop]
  revealCell(grid, cell, true)
  assert.deepEqual(scroll(), [340, 500])
  revealCell(grid, cell)
  assert.deepEqual(scroll(), [440, 525])
  Object.assign(bounds, { top: 20, bottom: 60, left: 0, right: 124 })
  revealCell(grid, cell, true)
  assert.deepEqual(scroll(), [315, 485])
  cell.dataset.column = 'tag'
  Object.assign(bounds, { top: 204, bottom: 244 })
  revealCell(grid, cell, true)
  assert.deepEqual(scroll(), [315, 485])
  Object.assign(bounds, { top: 300, bottom: 340 })
  revealCell(grid, cell, true)
  assert.deepEqual(scroll(), [315, 605])
})

test('a detail visit retains column identity across reordered streams and components, never across removals', () => {
  const streams = ids.map(id => ({ id, tag: 'duplicate' }))
  const graph = { documentId: 'doc', streams, components }
  const result = { resultId: 'r', readings: { streams } }
  const frame = { sessionId: 'a', viewId: 'b', snapshot: { graph, result } }
  const id = 's278'
  const position = { left: 410, top: 8200, pageTop: 5, column: 'component:x:18' }
  let nav = reconcile(undefined, frame)
  const go = action => { nav = navigate(nav, frame, action) }
  go({ type: 'table', mode: 'expanded' })
  go({ type: 'tab', tab: 'composition' })
  go({ type: 'cell', id, column: position.column })
  assert.equal(nav.target.column, position.column)
  go({ type: 'locate', id, position })
  go({ type: 'details', id })
  const away = nav
  graph.components = components.toReversed()
  graph.streams = streams.toReversed()
  go({ type: 'return' })
  assert.deepEqual(nav.focus.restore, { ...position, mode: 'expanded', tab: 'composition' })
  assert.equal(nav.target.id, id)
  assert.equal(nav.target.column, position.column)
  const back = nav
  go({ type: 'tab', tab: 'values' })
  assert.equal(nav.target.column, undefined)
  for (const old of [back, away]) {
    assert.equal(reconcile(old, { ...frame, sessionId: 'new' }).target, undefined)
    assert.equal(reconcile(old, { ...frame, snapshot: { graph } }).target, undefined)
  }
  graph.components = components.filter(c => c.id !== 'x:18')
  for (const old of [back, away]) {
    const next = reconcile(old, frame)
    assert.equal(next.target.id, id)
    assert.equal(next.target.column, undefined)
    assert.equal(next.target.origin, undefined)
    assert.equal(next.focus, undefined)
    assert.match(next.notice, /原列/)
    assert.equal(navigate(next, frame, { type: 'return' }), next)
  }
})
