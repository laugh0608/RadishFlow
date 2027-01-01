import assert from 'node:assert/strict'
import test from 'node:test'
import { history, inputs } from './feed-fixture.mjs'
import { receive } from '../src/protocol.ts'
import { waitingForModel } from './model-fixture.mjs'

function snapshot() {
  return {
    graph: null,
    drafts: [],
    package: { candidateId: null, candidate: null, bound: null },
    controls: {
      mode: 'review', phase: 'idle', runId: null, canPause: false, canResume: false,
      canSelectPackage: false, canOpen: true, canEdit: false, historyId: null,
      canOpenSaved: true, reviewingSaved: false, copyName: null,
      saveId: null, savedSha256: null, dirty: false, pendingDrafts: 0,
    },
    result: null,
    issue: null,
    close: null,
  }
}

function reply(sequence, data, fields = {}) {
  return {
    protocolVersion: 1, viewId: '2', sessionId: '1', requestId: String(sequence),
    sequence, outcome: 'accepted', diagnostic: null, data, ...fields,
  }
}

const full = (value = snapshot()) => ({ kind: 'snapshot', value })
const changes = (...value) => ({ kind: 'changes', value })
const attach = () => receive(null, reply(1, full()))

test('opening uses a new session and the same request number on the same view', () => {
  const first = attach()
  const opening = { ...first.snapshot.controls, phase: 'opening', canOpen: false, canOpenSaved: false }
  const pending = receive(first, reply(2, changes({ kind: 'controls', value: opening })))
  assert.equal(pending.snapshot.controls.phase, 'opening')
  assert.equal(first.snapshot.controls.phase, 'idle')
  const opened = snapshot()
  opened.graph = {
    documentId: 'doc-pr76-acyclic', revision: 1, propertyPackageId: null,
    components: [], units: [], streams: [],
  }
  const next = receive(pending, reply(3, full(opened), { sessionId: '3', requestId: '2' }))
  assert.deepEqual(next, { sessionId: '3', viewId: '2', sequence: 3, snapshot: opened })
  const quiet = receive(next, reply(4, changes(), { sessionId: '3', requestId: null }))
  assert.equal(quiet.sequence, 4)
  assert.deepEqual(quiet.snapshot, opened)
})

test('case type comes from the host for each row and active session, including delta updates', () => {
  const active = { authoring: true, caseId: 'a', baseVersion: 0, generation: 1 }
  const library = { entries: [], active, history: null, recovery: null }
  const opened = { ...snapshot(), library, graph: { documentId: 'a', units: [], streams: [], components: [] } }
  Object.assign(opened.controls, waitingForModel())
  opened.controls.topology = { editId: null, redoId: null, preview: null }
  opened.controls.layout = { editId: null, placeId: null, positions: [], viewport: null, dirty: false, warning: null }
  const frame = receive(null, reply(1, full(opened)))
  assert.equal(frame.snapshot.library.active.authoring, true)
  for (const authoring of [undefined, 'false', null, 1]) {
    const invalid = { ...active, authoring }
    for (const value of [{ ...library, active: invalid }, { ...library, entries: [invalid] }]) {
      assert.throws(() => receive(frame, reply(2, changes({ kind: 'library', value }))), /案例类型/)
    }
  }
  for (const change of [
    { kind: 'library', value: { ...library, history: history('v0', ['v0']) } },
    { kind: 'controls', value: { ...opened.controls, canSelectPackage: true } },
    { kind: 'controls', value: { ...opened.controls, canResume: true } },
    { kind: 'controls', value: { ...opened.controls, canPause: true } },
    { kind: 'controls', value: { ...opened.controls, runId: 'old' } },
    { kind: 'package', value: { candidateId: 'old' } },
    { kind: 'package', value: { bound: {} } },
    { kind: 'package', value: { candidate: {} } },
    { kind: 'result', value: { resultId: 'stale' } },
  ]) assert.throws(() => receive(frame, reply(2, changes(change))), /能力不匹配/)
})

test('a rejection still replaces complete sections and clears explicit nulls', () => {
  const original = snapshot()
  original.graph = {
    documentId: 'doc-pr76-acyclic', revision: 2, propertyPackageId: null,
    components: [], units: [{ id: 'heater-41', kind: 'heater', ports: [] }], streams: [],
  }
  original.result = { resultId: '26', readings: { streams: [], steps: [] } }
  original.close = { closeId: '31', waiting: true, canSave: false }
  const prior = receive(null, reply(1, full(original)))
  const issue = {
    code: 'test.failure', message: '进料温度越界',
    unitIds: ['u-feed'], streamIds: ['s-feed'], componentIds: ['comp-d'],
  }
  const draft = {
    unitId: 'heater-41', field: 'heaterDuty', draftId: '41', submissionId: null, text: '1e-', unit: 'kW',
    dirty: true, canEdit: true, canDutyEnter: false, diagnostic: issue,
  }
  const failed = receive(prior, reply(2, changes(
    { kind: 'result', value: null },
    { kind: 'drafts', value: [draft] },
    { kind: 'issue', value: issue },
    { kind: 'close', value: null },
  ), { requestId: null, outcome: 'rejected', diagnostic: issue }))
  assert.deepEqual(failed.snapshot, {
    ...original, result: null, drafts: [draft], issue, close: null,
  })
  assert.equal(prior.snapshot.result.resultId, '26')
  assert.equal(prior.snapshot.close.closeId, '31')
  assert.equal(failed.snapshot.graph, prior.snapshot.graph)
  const cleared = receive(failed, reply(3, changes(
    { kind: 'graph', value: null },
    { kind: 'issue', value: null },
    { kind: 'drafts', value: [] },
    { kind: 'package', value: snapshot().package },
  ), { outcome: 'cancelled' }))
  assert.deepEqual(cleared.snapshot, snapshot())
})

test('duplicate, older and detached view notifications cannot overwrite the frame', () => {
  const prior = receive(attach(), reply(2, changes()))
  for (const old of [
    reply(1, full()), reply(2, changes()), reply(2, full(), { sessionId: '7' }),
    reply(9, full(), { viewId: '8' }), reply(3, changes(), { viewId: '8' }),
  ]) {
    assert.equal(receive(prior, old), prior)
  }
  const reloaded = receive(null, reply(1, full(), { viewId: '8' }))
  assert.equal(reloaded.sequence, 1)
  assert.equal(receive(reloaded, reply(3, full())), reloaded)
})

test('recovery notices are host text and only a newer library section can replace them', () => {
  const library = { loaded: true, entries: [], active: null, softwareVersion: 'dev', recovery: '已隔离 1 项。' }
  const home = receive(null, reply(1, full({ ...snapshot(), library })))
  assert.equal(home.snapshot.library.recovery, library.recovery)
  const update = recovery => changes({ kind: 'library', value: { ...library, recovery } })
  for (const invalid of [undefined, false, 1, { message: '错误类型' }]) {
    assert.throws(() => receive(home, reply(2, update(invalid))), /恢复提示/)
  }
  const unchanged = receive(home, reply(2, changes({ kind: 'issue', value: null })))
  assert.equal(unchanged.snapshot.library.recovery, library.recovery)
  const refreshed = receive(unchanged, reply(3, update(null)))
  assert.equal(refreshed.snapshot.library.recovery, null)
  assert.equal(receive(refreshed, reply(2, update(library.recovery))), refreshed)
})

test('only a snapshot can establish a baseline or cross a gap', () => {
  const first = attach()
  assert.throws(() => receive(null, reply(1, changes())))
  assert.throws(() => receive(first, reply(3, changes())))
  assert.throws(() => receive(first, reply(2, changes(), { sessionId: '3' })))
  const recovered = receive(first, reply(5, full(), { sessionId: '3' }))
  assert.equal(recovered.sequence, 5)
  assert.equal(receive(recovered, reply(6, changes(), { sessionId: '3' })).sequence, 6)
})

test('invalid scope, protocol and missing sections never advance a valid frame', () => {
  const first = attach()
  for (const bad of [
    reply(0, null, { outcome: 'rejected' }),
    reply(2, null), reply(2, changes(), { protocolVersion: 2 }),
    reply(2, changes(), { sessionId: '' }), reply(2.5, full()),
    reply(2, full({ ...snapshot(), result: undefined })),
    reply(2, changes({ kind: 'controls', value: null })),
    reply(2, changes({ kind: 'issue' })),
    reply(2, changes({ kind: 'graph', value: null }, { kind: 'unknown', value: null })),
  ]) {
    assert.throws(() => receive(first, bad))
  }
  assert.deepEqual(first, attach())
})

test('incomplete feed projections and missing export eligibility are rejected before rendering history', () => {
  const base = history('v0', ['v0'])
  const library = { loaded: true, active: null, recovery: null, entries: [] }
  const withHistory = history => full({ ...snapshot(), library: { ...library, history } })
  const attached = receive(null, reply(1, withHistory(base)))
  for (const invalid of [
    { ...base, current: { ...inputs, overallMoleFractions: null } },
    { ...base, saved: { ...inputs, pressureSpecified: undefined } },
    { ...base, versions: [{ ...base.versions[0], canExportV1: 'true' }] },
    { ...base, versions: [{ ...base.versions[0], inputs: { ...inputs, totalMolarFlowMolS: NaN } }] },
  ]) {
    assert.throws(() => receive(attached, reply(2, withHistory(invalid))), /进料或版本数据不完整/)
    const delivery = { kind: 'preview', caseId: 'c', exportId: 'e', history: invalid }
    const update = changes({ kind: 'library', value: { ...library, delivery } })
    assert.throws(() => receive(attached, reply(2, update)), /交付预览格式异常/)
  }
  assert.deepEqual(attached.snapshot.library.history, base)
})

test('an authoring layout belongs to the complete graph after an atomic delta', () => {
  const project = snapshot()
  const unit = { id: 'u1', kind: 'heater', ports: [] }
  const spot = { unitId: unit.id, x: -1_000_000, y: 1_000_000 }
  const layout = {
    editId: 'e1', placeId: 'p1', positions: [spot], viewport: { x: 25, y: 55, zoom: 0.0001 },
    dirty: true, warning: '已恢复默认布局',
  }
  project.library = { active: { caseId: 'a', authoring: true }, entries: [], recovery: null }
  project.graph = { documentId: 'a', units: [unit], streams: [], components: [] }
  const topology = { editId: 't', redoId: null, preview: null }
  Object.assign(project.controls, waitingForModel(), { canEdit: true, layout, topology })
  const frame = receive(null, reply(1, full(project)))
  const update = (value, overrides = {}) => ({ kind: 'controls', value: { ...project.controls, layout: value, ...overrides } })
  const apply = (...deltas) => receive(frame, reply(2, changes(...deltas)))
  const graph = { kind: 'graph', value: { ...project.graph, units: [unit, { ...unit, id: 'u2' }] } }
  const both = { ...layout, positions: [spot, { ...spot, unitId: 'u2' }] }
  for (const deltas of [[graph, update(both)], [update(both), graph]]) {
    assert.equal(apply(...deltas).snapshot.controls.layout, both)
  }
  const paused = { ...layout, placeId: null }
  const pending = { pendingDrafts: 1, topology: { ...topology, editId: null } }
  assert.equal(apply(update(paused, pending)).snapshot.controls.layout, paused)
  for (const delta of [
    graph, update(null), update(undefined), update(both),
    update(layout, { pendingDrafts: 1 }), update(layout, { phase: 'saving' }), update(layout, { canEdit: false }),
    { kind: 'library', value: { ...project.library, active: { caseId: 'a', authoring: false } } },
    ...[
      { warning: [] }, { dirty: 'false' }, { editId: null }, { placeId: '' }, { editId: 'x', placeId: undefined },
      { positions: [] }, { positions: [spot, spot] }, { positions: [{ ...spot, unitId: 'old' }] },
      { positions: [{ ...spot, x: -1_000_001 }] }, { positions: [{ ...spot, y: NaN }] },
      { viewport: undefined }, { viewport: { x: 0, y: Infinity, zoom: 3 } },
      ...[NaN, 0, 0.00009, 3.001].map(zoom => ({ viewport: { x: 0, y: 0, zoom } })),
    ].map(patch => update({ ...layout, ...patch })),
  ]) assert.throws(() => apply(delta), /画布布局/)
  assert.equal(frame.snapshot.controls.layout, layout)
})
