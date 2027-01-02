import { test } from 'node:test'
import assert from 'node:assert/strict'
import { receive } from '../src/protocol.ts'
import { findObjects, sampleDrawing } from '../src/diagramObjects.ts'
import { feedSource, pressureFeed } from '../src/materialPorts.ts'
import { initialNavigation } from '../src/workbenchLayout.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'

function model() {
  const port = (direction, streamId) => ({ name: direction, kind: 'material', direction, streamId })
  const unit = (kind, id, ports) => ({ kind, id, ports, name: kind, tag: '重复' })
  const stream = id => ({ id, tag: '重复', name: 'stream' })
  const graph = {
    documentId: 'doc', components: [{ id: 'c' }],
    units: [
      unit('feed', 'left', [port('outlet', 'one')]),
      unit('feed', 'right', [port('outlet', 'two')]),
      unit('heater', 'middle', [port('outlet', 'hot'), port('inlet', 'two')]),
      unit('valve', 'end', [port('inlet', 'hot'), port('outlet', null)]),
    ],
    streams: ['hot', 'one', 'two'].map(stream),
  }
  const cell = unitName => ({ text: '1', applied: '1', unit: unitName, units: [unitName], dirty: false, error: null })
  const feed = (unitId, streamId) => ({
    unitId, field: 'feedTemperature', draftId: 'd-' + unitId, canEdit: true, submissionId: null,
    feed: { unitId, streamId, total: 1, normalized: true, canRevertPaste: false, flow: cell('mol/s'),
      pressure: cell('Pa'), temperature: cell('K'), fractions: [{ componentId: 'c', ...cell('mol/mol') }] },
  })
  return {
    sessionId: 'one', viewId: 'view', sequence: 1,
    snapshot: {
      graph, drafts: [feed('right', 'two'), feed('left', 'one')], controls: {}, package: {}, result: null, close: null,
      issue: { code: 'solver.step.parameter', unitIds: ['end'], streamIds: [] },
    },
  }
}

test('selection follows actual unit identity across duplicate tags, ordering, removal and reused IDs', () => {
  const frame = model()
  const { graph } = frame.snapshot
  const start = initialNavigation(frame, 1536, 960)
  assert.equal(start.target, undefined)
  assert.equal(sampleDrawing(graph), undefined)
  assert.equal(findObjects(graph, '进料').exact, undefined)
  const object = findObjects(graph, 'right').exact
  const current = navigate(start, frame, { type: 'device', device: object.id })
  assert.equal(current.focus.at, 'editor')
  assert.equal(current.target.device, 'right')
  assert.equal(navigate(current, frame, { type: 'device', device: 'feedTemperature' }), current)
  graph.units.reverse()
  frame.snapshot.drafts.reverse()
  assert.equal(reconcile(current, frame), current)
  const pick = navigate(current, frame, { type: 'pick', object: findObjects(graph, 'left').exact })
  assert.equal(pick.target.device, 'left')
  assert.equal(reconcile(current, { ...frame, sessionId: 'new' }).target, undefined)
  graph.units = graph.units.filter(u => u.id !== 'right')
  const cleared = reconcile(current, frame)
  assert.equal(cleared.target, undefined)
  assert.ok(cleared.notice)
  assert.equal(navigate(cleared, frame, { type: 'device', device: object.id }), cleared)
})

test('uncomputed streams can be selected, pressure guidance follows only one connected upstream feed', () => {
  const frame = model()
  const { snapshot } = frame
  const { units, streams } = snapshot.graph
  const two = findObjects(snapshot.graph, 'two').exact
  const nav = navigate(reconcile(undefined, frame), frame, { type: 'pick', object: two })
  assert.equal(nav.target.kind, 'found')
  assert.equal(navigate(nav, frame, { type: 'details', id: 'two' }), nav)
  assert.equal(feedSource(snapshot, two.id).id, 'right')
  assert.equal(pressureFeed(snapshot).id, 'right')
  units[0].ports[0].streamId = 'two'
  assert.equal(feedSource(snapshot, two.id), undefined)
  assert.equal(pressureFeed(snapshot), undefined)
  assert.equal(reconcile(nav, frame).target, undefined)
  units[0].ports[0].streamId = 'one'
  units[2].ports[1].streamId = 'hot'
  assert.equal(pressureFeed(snapshot), undefined)
  units[2].ports[1].streamId = 'two'
  streams.pop()
  assert.equal(pressureFeed(snapshot), undefined)
})

test('a snapshot or delta with a foreign owner, duplicate credential or detached outlet is rejected as a whole', () => {
  const { snapshot } = model()
  const base = { protocolVersion: 1, sequence: 1, viewId: 'view', sessionId: 'one' }
  const frame = receive(null, { ...base, data: { kind: 'snapshot', value: snapshot } })
  for (const corrupt of [
    ([d]) => { delete d.unitId },
    ([d]) => { d.unitId = 'missing' },
    ([d]) => { d.unitId = 'middle' },
    ([d]) => { d.feed.unitId = 'left' },
    ([d]) => { d.feed.streamId = 'one' },
    ([d, other]) => { d.draftId = other.draftId },
    ([d, other]) => { d.submissionId = other.draftId },
    (drafts) => drafts.push({ ...drafts[0], draftId: 'third' }),
    (_, g) => { g.units[1].ports[0].kind = 'energy' },
    (_, g) => { g.streams.pop() },
  ]) {
    const value = structuredClone(snapshot)
    corrupt(value.drafts, value.graph)
    assert.throws(() => receive(null, { ...base, data: { kind: 'snapshot', value } }), /重新获取快照/)
    const changes = ['drafts', 'graph'].map(kind => ({ kind, value: value[kind] }))
    assert.throws(() => receive(frame, { ...base, sequence: 2, data: { kind: 'changes', value: changes } }),
      /重新获取快照/)
    assert.equal(frame.sequence, 1)
    assert.equal(frame.snapshot.drafts[0].unitId, 'right')
  }
})
