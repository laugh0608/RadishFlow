import assert from 'node:assert/strict'
import test from 'node:test'
import { receive } from '../src/protocol.ts'
import { waitingForModel } from './model-fixture.mjs'
import { allowsTopology } from '../src/topologyProtocol.ts'

const source = { unitId: 'same', port: 'outlet' }
const sink = { unitId: 'heater', port: 'inlet' }
const freeSource = { unitId: 'other', port: 'outlet' }
const freeSink = { unitId: 'valve', port: 'inlet' }
const connect = { kind: 'connect', source: freeSource, sink: freeSink }
const bind = { kind: 'bind', streamId: 'same', source, sink: freeSink }
const unlink = { kind: 'disconnect', streamId: 'same', end: 'both' }

function snapshot() {
  const port = (name, streamId = null) => ({ name, direction: name, kind: 'material', streamId })
  const units = [
    { id: 'same', kind: 'feed', ports: [port('outlet', 'same')] },
    { id: 'other', kind: 'feed', ports: [port('outlet')] },
    { id: 'heater', kind: 'heater', ports: [port('inlet', 'same'), port('outlet', 'tail')] },
    { id: 'valve', kind: 'valve', ports: [port('inlet'), port('outlet')] },
  ]
  return {
    graph: { units, streams: ['same', 'tail', 'loose'].map(id => ({ id })), components: [],
      documentId: 'document', revision: 2, propertyPackageId: null },
    library: { active: { authoring: true, caseId: 'model' }, entries: [], recovery: null },
    drafts: [], issue: null, result: null, package: {}, close: null,
    controls: {
      ...waitingForModel(),
      canEdit: true, phase: 'idle', pendingDrafts: 0, canSelectPackage: false,
      layout: { positions: units.map(({ id }, i) => ({ unitId: id, x: i, y: -i })), editId: 'move',
        placeId: 'place', viewport: null, dirty: false, warning: null },
      topology: { editId: 'edit', redoId: 'redo', preview: null }, saveId: 'save', historyId: 'undo',
    },
  }
}
function review(edit, streamId) {
  const s = snapshot()
  const preview = { edit, streamId, previewId: 'review', summary: '确认', impact: ['核对端口'] }
  Object.assign(s.controls, { topology: { editId: null, redoId: null, preview }, saveId: null, historyId: null })
  Object.assign(s.controls.layout, { editId: null, placeId: null })
  return s
}
const receiveSnapshot = value => receive(null, {
  viewId: '1', sessionId: '2', protocolVersion: 1, sequence: 1, data: { kind: 'snapshot', value },
})

test('review binds the intended port and ID, including unit and stream with equal ID text', () => {
  for (const [edit, id] of [
    [connect, 'new'], [{ ...connect, sink: null }, 'new'],
    [bind, 'same'], [{ ...bind, streamId: 'loose', source: freeSource }, 'loose'],
    [{ ...bind, streamId: 'tail', source: { unitId: 'heater', port: 'outlet' } }, 'tail'],
    [{ ...bind, streamId: 'tail', source: freeSource, sink: null }, 'tail'],
    ...['source', 'sink', 'both'].map(end => [{ ...unlink, end }, 'same']),
    [{ kind: 'delete_stream', streamId: 'same' }, 'same'],
    [{ kind: 'delete_unit', unitId: 'same' }, null],
  ]) {
    const s = review(edit, id)
    assert.equal(receiveSnapshot(s).snapshot.controls.topology.preview.edit, edit)
    assert.ok(allowsTopology(snapshot(), { command: 'preview_topology', payload: { edit, editId: 'edit' } }, false))
  }
})

test('contradictory, stale, malformed and spoofed reviews fail before rendering', () => {
  for (const [edit, id] of [
    [connect, 'same'], [connect, null], [{ ...connect, sink: undefined }, 'new'],
    [{ ...connect, source }, 'new'], [{ ...connect, sink }, 'new'],
    [{ ...connect, source: { ...freeSource, id: 'hidden' } }, 'new'],
    [{ ...connect, source: { unitId: 'valve', port: 'outlet' } }, 'new'],
    [bind, 'foreign'], [{ ...bind, source: freeSource }, 'same'],
    [{ ...bind, sink }, 'same'], [{ ...bind, sink: null }, 'same'],
    [{ ...bind, streamId: 'tail', source: freeSource }, 'tail'],
    [{ ...unlink, end: 'unknown' }, 'same'], [{ ...unlink, streamId: 'loose' }, 'loose'],
    [{ ...unlink, streamId: 'tail', end: 'sink' }, 'tail'],
    [{ kind: 'delete_unit', unitId: 'tail' }, null],
    [{ kind: 'delete_stream', streamId: 'heater' }, 'heater'],
    [{ kind: 'delete_unit', unitId: 'same' }, 'same'],
    [{ kind: 'delete_stream', streamId: 'same', unitId: 'same' }, 'same'],
  ]) assert.throws(() => receiveSnapshot(review(edit, id)), /拓扑/)
})

test('inconsistent bindings, review authority and malformed atomic deltas cannot advance the frame', () => {
  const first = receiveSnapshot(snapshot())
  for (const corrupt of [
    s => { s.controls.topology = null },
    s => { s.controls.topology.preview.previewId = '' },
    s => { s.controls.topology.preview.summary = null },
    s => { s.controls.topology.preview.impact = [4] },
    s => { s.controls.topology.preview.impact = [] },
    s => { s.controls.topology.redoId = 'retained' },
    s => { s.controls.topology.editId = 'retained' },
    s => { s.controls.pendingDrafts = 1 },
    s => { s.controls.historyId = 'undo' },
    s => { s.controls.saveId = 'save' },
    s => { s.controls.layout.editId = 'move' },
    s => { s.close = {} },
    s => { s.graph.streams.push({ id: 'same' }) },
    s => { s.graph.units[1].ports[0].streamId = 'same' },
    s => { s.graph.units[0].ports[0].streamId = 'unknown' },
    s => { s.graph.units[0].ports.push({ ...s.graph.units[0].ports[0], streamId: null }) },
    s => { s.graph.units[0].ports[0].kind = 'energy' },
    s => { s.graph.units[0].ports[0].direction = 'unrecognized' },
  ]) {
    const s = review(connect, 'new')
    corrupt(s)
    const value = ['graph', 'controls', 'close'].map(kind => ({ kind, value: s[kind] }))
    const reply = { viewId: '1', sessionId: '2', protocolVersion: 1, sequence: 2, data: { kind: 'changes', value } }
    assert.throws(() => receive(first, reply), /拓扑/)
    assert.deepEqual(first.snapshot, snapshot())
  }
})

test('template, draft and close scopes never grant topology controls', () => {
  const model = snapshot()
  for (const duplicate of ['undo', 'redo', 'place', 'move', 'save']) {
    const invalid = structuredClone(model)
    invalid.controls.topology.editId = duplicate
    assert.throws(() => receiveSnapshot(invalid), /拓扑/)
  }
  const actions = [
    { command: 'preview_topology', payload: { editId: 'edit', edit: connect } },
    { command: 'redo', payload: { redoId: 'redo' } },
  ]
  for (const corrupt of [
    s => { s.library.active.authoring = false; s.controls.layout = null },
    s => { s.controls.pendingDrafts = 1; s.controls.layout.placeId = null },
    s => { s.close = {}; s.controls.layout.placeId = null; s.controls.layout.editId = null },
  ]) {
    const s = structuredClone(model)
    corrupt(s)
    assert.throws(() => receiveSnapshot(s), /拓扑/)
    for (const request of actions) assert.equal(allowsTopology(s, request, false), false)
  }
  for (const request of actions) assert.ok(allowsTopology(model, request, false))
})
