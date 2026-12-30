import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { diagramObjects, findObjects, sampleDrawing } from '../src/diagramObjects.ts'
import { cardOpen, navigate, reconcile } from '../src/streamNavigation.ts'
import { commandChoices } from '../src/workbenchLayout.ts'

const file = new URL('../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json', import.meta.url)
const tags = {
  'u-feed': 'F-101', 'u-heater': 'E-101', 'u-valve': 'VLV-101', 'u-flash': 'V-101',
  's-feed': 'S-01', 's-heated': 'S-02', 's-throttled': 'S-03', 's-vap': 'S-04', 's-liq': 'S-05',
}

function sample() {
  const { document } = JSON.parse(readFileSync(file, 'utf8'))
  const { units, streams } = document.flowsheet
  const graph = {
    documentId: 'sample', revision: document.revision,
    units: Object.values(units).reverse().map(u => ({
      ...u, tag: tags[u.id], ports: u.ports.reverse().map(p => ({ ...p, streamId: p.stream_id })),
    })),
    streams: Object.values(streams).reverse().map(s => ({ ...s, tag: tags[s.id] })),
  }
  return { viewId: '1', sessionId: '2', snapshot: { graph, result: null } }
}

function find(nav, frame, object) {
  return navigate(nav, frame, { type: 'find', scope: nav.scope, object })
}

test('a first pick never reserves card space, an already visible card follows the picked object', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  frame.snapshot.result = { resultId: 'r', readings: { streams: graph.streams } }
  const start = reconcile(undefined, frame)
  const opened = navigate(start, frame, { type: 'device', device: 'heaterDuty' })
  for (const object of diagramObjects(graph)) {
    const pick = { type: 'pick', object }
    const selected = navigate(start, frame, pick)
    assert.equal(cardOpen(selected), false)
    assert.equal(selected.focus.at, 'pick')
    assert.equal(cardOpen(navigate(selected, frame, pick)), false)
    const switched = navigate(opened, frame, pick)
    assert.equal(cardOpen(switched), true)
    assert.equal(switched.target.kind, object.kind === 'unit' ? 'device' : 'stream')
    assert.equal(switched.focus.at, 'pick')
    assert.equal(cardOpen(navigate(opened, frame, { ...pick, hidden: true })), false)
  }
})

test('only the same stream keeps its table origin across selection, Enter and Escape', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  const { vapor, liquid } = sampleDrawing(graph)
  frame.snapshot.result = { resultId: 'r', readings: { streams: graph.streams } }
  const position = { top: 16, left: 12, pageTop: 0 }
  const table = navigate(reconcile(undefined, frame), frame, { type: 'table', mode: 'bottom' })
  const located = navigate(table, frame, { type: 'locate', id: vapor.id, position })
  const pick = { type: 'pick', object: { kind: 'stream', id: vapor.id } }
  const selected = navigate(located, frame, pick)
  const opened = navigate(selected, frame, { type: 'details', id: vapor.id })
  const back = navigate(opened, frame, { type: 'diagram', id: vapor.id })
  for (const state of [located, selected, opened, back]) {
    assert.equal(cardOpen(state), state === opened)
    const restored = navigate(state, frame, { type: 'return' })
    assert.equal(restored.focus.restore.top, position.top)
  }
  const other = navigate(opened, frame, { type: 'pick', object: { kind: 'stream', id: liquid.id } })
  assert.equal(other.target.origin, undefined)
  assert.equal(other.target.id, liquid.id)
  assert.equal(navigate(table, frame, pick).mode, 'bottom')
  frame.snapshot.result = null
  const empty = reconcile(undefined, frame)
  assert.equal(navigate(empty, frame, pick), empty)
})

test('tree and drawing share the actual four units and five connected streams in flow order', () => {
  const { graph } = sample().snapshot
  assert.deepEqual(diagramObjects(null), [])
  assert.deepEqual(findObjects(graph, '').items.map(o => o.id), Object.keys(tags))
  for (const [id, tag] of Object.entries(tags)) {
    const object = findObjects(graph, ' ／ ' + tag.toLowerCase() + ' ').exact
    assert.equal(object.id, id)
    assert.equal(object.kind, id.startsWith('u-') ? 'unit' : 'stream')
  }
  assert.equal(findObjects(graph, '加热器').exact.id, 'u-heater')
  assert.equal(findObjects(graph, '气相产品').exact.id, 's-vap')
  assert.equal(findObjects(graph, '/JT VALVE').exact.id, 'u-valve')
  assert.equal(findObjects(graph, 'flash_drum').exact.id, 'u-flash')
  assert.deepEqual(findObjects(graph, '产品').items.map(o => o.tag), ['S-04', 'S-05'])
  for (const text of ['E-101 40 kW', '添加加热器', '撤销', '保存', '计算', 'S-99']) {
    assert.deepEqual(findObjects(graph, text).items, [])
  }
})

test('local commands survive partial name collisions and only exact objects locate directly', () => {
  const { graph } = sample().snapshot
  for (const [query, action] of [['r', 'table'], ['B', 'tree'], [' /PR76', 'package'], ['?', 'help']]) {
    assert.equal(commandChoices(graph, query).match.action, action)
  }
  assert.equal(commandChoices(graph, ' ／S-04 ').match.id, 's-vap')
  assert.equal(commandChoices(graph, 'V-101').match.id, 'u-flash')
  assert.equal(commandChoices(graph, '产品').filter, '产品')
  assert.equal(commandChoices(graph, ' /Feed ').filter, 'Feed')
  assert.equal(commandChoices(graph, 'E-101 40 kW').match, undefined)
  assert.equal(commandChoices(graph, 'E-101 40 kW').filter, undefined)
  for (const item of [...graph.units, ...graph.streams]) item.name = 'match partial'
  const { feed, liquid } = sampleDrawing(graph)
  feed.name = liquid.name = 'match'
  const hits = commandChoices(graph, 'match')
  assert.equal(hits.items.length, 6)
  assert.equal(hits.filter, 'match')
  assert.equal(hits.match, undefined)
})

test('duplicate names and tags do not pick by order, and the chosen identity survives renaming', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  assert.equal(findObjects(graph, 'feed').exact, undefined)
  const { vapor, liquid } = sampleDrawing(graph)
  liquid.tag = vapor.tag
  const hits = findObjects(graph, vapor.tag)
  assert.equal(hits.exact, undefined)
  assert.deepEqual(hits.items.map(o => o.id), [vapor.id, liquid.id])
  const start = reconcile(undefined, frame)
  const selected = find(start, frame, hits.items[1])
  liquid.tag = 'L-001'
  graph.streams.reverse()
  assert.equal(reconcile(selected, frame), selected)
  assert.equal(selected.target.object.id, liquid.id)
  assert.equal(findObjects(graph, 'L-001').exact.id, liquid.id)
  assert.equal(find(start, frame, { kind: 'unit', id: liquid.id }), start)
})

test('an orphaned or replaced pipe cannot be located via its old hit even at the same revision', () => {
  for (const change of [
    drawing => { drawing.valve.ports.find(p => p.name === 'inlet').streamId = null },
    drawing => { drawing.heater.ports.find(p => p.name === 'outlet').kind = 'energy' },
    drawing => { drawing.heater.ports.find(p => p.name === 'outlet').direction = 'inlet' },
    drawing => { drawing.heated.id = 'replacement' },
    drawing => { drawing.heater.id = 'another-unit' },
  ]) {
    const frame = sample()
    const { graph } = frame.snapshot
    const start = reconcile(undefined, frame)
    const item = findObjects(graph, 'S-02').exact
    const located = find(start, frame, item)
    change(sampleDrawing(graph))
    assert.deepEqual(findObjects(graph, 'S-02').items, [])
    assert.equal(find(start, frame, item), start)
    const next = reconcile(located, frame)
    assert.equal(next.target, undefined)
    assert.ok(next.notice)
  }
})

test('finding has no result, editor or table authority and can repeat after a manual pan', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  const start = reconcile(undefined, frame)
  for (const item of diagramObjects(graph)) {
    const open = navigate(start, frame, { type: 'table', mode: 'expanded' })
    const located = find(open, frame, item)
    assert.equal(located.mode, undefined)
    assert.equal(located.target.kind, 'found')
    assert.equal(located.focus.at, 'diagram')
    assert.equal(located.target.object.id, item.id)
    assert.notEqual(find(located, frame, item).focus, located.focus)
    assert.equal(navigate(located, frame, { type: 'return' }), located)
    assert.equal(navigate(located, frame, { type: 'details', id: item.id }), located)
  }
})

test('opening the table after search selects only a stream with a current reading', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  const item = findObjects(graph, 'S-04').exact
  const unit = findObjects(graph, 'F-101').exact
  const open = (nav, mode = 'bottom') => navigate(nav, frame, { type: 'table', mode })
  const unbound = find(reconcile(undefined, frame), frame, item)
  assert.equal(open(unbound).target.kind, 'found')
  frame.snapshot.result = { resultId: 'a', readings: { streams: [item] } }
  const start = reconcile(unbound, frame)
  assert.equal(open(find(start, frame, unit)).target.kind, 'found')
  assert.equal(open(find(start, frame, findObjects(graph, 'S-05').exact)).target.kind, 'found')
  for (const mode of ['bottom', 'expanded']) {
    const table = open(start, mode)
    assert.deepEqual(table.target, { kind: 'stream', id: item.id, details: false })
    assert.equal(table.focus.at, 'table')
    assert.equal(navigate(table, frame, { type: 'return' }), table)
    const next = { ...frame.snapshot.result, resultId: 'b' }
    assert.equal(reconcile(table, { ...frame, snapshot: { ...frame.snapshot, result: next } }).target, undefined)
  }
})

test('a search replaces the old return and retains only location across result changes', () => {
  const frame = sample()
  const { graph } = frame.snapshot
  const item = findObjects(graph, 'S-04').exact
  frame.snapshot.result = { resultId: 'a', readings: { streams: [item] } }
  const start = reconcile(undefined, frame)
  const table = navigate(start, frame, { type: 'table', mode: 'bottom' })
  const fromTable = navigate(table, frame, { type: 'locate', id: item.id, position: { left: 3, top: 5, pageTop: 7 } })
  assert.ok(fromTable.target.origin)
  const found = find(fromTable, frame, item)
  const details = navigate(found, frame, { type: 'details', id: item.id })
  assert.equal(details.target.origin, undefined)
  assert.equal(details.focus.at, 'card')
  frame.snapshot.result = null
  assert.equal(reconcile(details, frame).target, undefined)
  const empty = reconcile(found, frame)
  assert.equal(empty.target.object.id, item.id)
  assert.equal(navigate(empty, frame, { type: 'details', id: item.id }), empty)
  frame.snapshot.result = { resultId: 'b', readings: { streams: [item] } }
  const ready = reconcile(empty, frame)
  assert.equal(ready.target.kind, 'found')
  assert.equal(navigate(ready, frame, { type: 'return' }), ready)
})

test('a hit cannot cross a reconnect, an import, or a document switch with reused IDs', () => {
  for (const change of [
    f => { f.viewId = '3' }, f => { f.sessionId = '3' }, f => { f.snapshot.graph.documentId = 'other' },
  ]) {
    const frame = sample()
    const start = reconcile(undefined, frame)
    const object = findObjects(frame.snapshot.graph, 'E-101').exact
    const located = find(start, frame, object)
    change(frame)
    const next = reconcile(located, frame)
    assert.equal(next.target, undefined)
    assert.equal(navigate(next, frame, { type: 'find', scope: start.scope, object }), next)
  }
})
