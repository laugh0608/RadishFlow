import assert from 'node:assert/strict'
import { test } from 'node:test'
import { allowsModelHistory, modelProtection, modelRows, modelVersionBlock, protectModel, workingComparison } from '../src/modelHistory.ts'
import { receive } from '../src/protocol.ts'
import { versionTree } from '../src/versionHistory.ts'
import { waitingForModel } from './model-fixture.mjs'

const empty = {
  methodId: 'radishflow.acyclic-pr76', methodVersion: 1, unitCount: 0, streamCount: 0,
  componentIds: [], reviewStreams: [], packageId: null, packageVersion: null, payloadFingerprint: null,
}
const oneUnit = { ...empty, unitCount: 1 }
function version(number, inputs, parent = null) {
  return {
    snapshotId: 'snap-' + number, number, parentSnapshotId: parent === null ? null : 'snap-' + parent,
    dependencyMatches: true,
    name: '工况 ' + number, note: '', createdAtMs: 1000 + number, softwareVersion: '0.1.0', writtenWithVersion: '0.1.0',
    sha256: String(number).repeat(64), layout: number ? 'available' : 'missing', inputs: structuredClone(inputs),
  }
}

// Same unit count and components can still mean very different inputs.
// A paused and incomplete project is allowed to own a version tree.
function model(schemaVersion = 7) {
  const frozen = schemaVersion === 7
  const versions = [version(0, empty)]
  if (frozen) versions.push(version(1, oneUnit, 0), version(2, oneUnit, 1))
  const baseVersion = versions.length - 1
  return {
    graph: {
      documentId: 'doc', revision: 1, streams: [], components: [], propertyPackageId: null,
      units: [{ id: 'heater-7', kind: 'heater', heatDutyW: 35000, ports: [] }],
    },
    controls: {
      ...waitingForModel(), phase: 'idle', canEdit: true, canSelectPackage: true, pendingDrafts: 0, dirty: false,
      basis: { schemaVersion, components: [], reviews: [], upgradeId: null },
      layout: { editId: 'move', placeId: 'place', positions: [{ unitId: 'heater-7', x: 0, y: 0 }],
        dirty: false, viewport: null, warning: null },
      topology: { editId: 'wire', redoId: null, preview: null }, historyId: null, saveId: 'save',
    },
    library: {
      loaded: true, entries: [], recovery: null, history: null,
      active: { authoring: true, caseId: 'case', baseVersion, versionCount: versions.length,
        differsFromV0: true, differsFromBase: !frozen },
      modelHistory: {
        versions, baseSnapshotId: versions[baseVersion].snapshotId, versionId: 'grant', comparison: null,
        current: structuredClone(oneUnit), saved: structuredClone(oneUnit), currentEqualsSaved: true,
        currentMatch: frozen ? baseVersion : null, savedMatch: frozen ? baseVersion : null,
      },
    },
    package: { candidate: null, candidateId: null, bound: null }, issue: null, drafts: [], result: null, close: null,
  }
}

const reply = (value, sequence = 1, kind = 'snapshot') => ({
  sessionId: 'session', viewId: 'view', sequence, protocolVersion: 1, data: { kind, value },
})
const capture = s => receive(null, reply(s)).snapshot
const compare = (leftId = 'snap-0', rightId = 'current') => ({ command: 'compare_model_versions', payload: { leftId, rightId } })
const freeze = (confirmUpgrade = false, extra = {}) => ({ command: 'freeze_model_version',
  payload: { versionId: 'grant', name: '工况', note: '第一行\n第二行', confirmUpgrade, ...extra } })
const branch = (choice, confirmUpgrade = false, extra = {}) => ({ command: 'continue_model_version',
  payload: { versionId: 'grant', snapshotId: 'snap-0', choice, confirmUpgrade, ...extra } })
const allows = (s, action) => allowsModelHistory(s, action, false)
const preview = h => modelProtection(h).map(row => [row.number, row.existing])
const heatRow = {
  group: '计算计划', label: 'heater-7 热负荷', before: '40000 W', after: '35000 W', unitId: 'heater-7', streamId: null,
}

test('the v7 tree and manifest profile must change together in a complete delta', () => {
  const v6 = receive(null, reply(model(6)))
  const next = model()
  const delta = (...parts) => reply(parts.map(kind => ({ kind, value: next[kind] })), 2, 'changes')
  for (const part of ['library', 'controls']) {
    assert.throws(() => receive(v6, delta(part)), /能力不匹配/)
  }
  assert.deepEqual(receive(v6, delta('library', 'controls')).snapshot, next)
  assert.deepEqual(receive(v6, delta('controls', 'library')).snapshot, next)
  assert.equal(v6.snapshot.controls.basis.schemaVersion, 6)
  assert.equal(v6.snapshot.library.modelHistory.versions.length, 1)
})

test('stale history, mismatched summaries, mixed capabilities and leaked grants are rejected', () => {
  for (const change of [
    (_, s) => { s.library.modelHistory = null },
    (_, s) => { s.library.active.authoring = false; s.controls.basis = null },
    (_, s) => { s.library.active.versionCount = 2 },
    (_, s) => { s.library.active.differsFromBase = true },
    (_, s) => { s.library.active.differsFromV0 = false },
    h => { h.baseSnapshotId = 'snap-0' },
    h => { h.versions[0].inputs.unitCount = 1 },
    h => { h.versions[1].parentSnapshotId = 'snap-2' },
    h => { h.versions[1].snapshotId = 'saved' },
    h => { h.versions[1].snapshotId = 'snap-0' },
    h => { h.versions[2].number = 3 },
    h => { h.versions[2].layout = 'edited' },
    h => { h.versions[2].canExportV1 = true },
    h => { h.versions[2].sha256 = 'wrong' },
    h => { h.versions[2].inputs.methodVersion = 2 },
    h => { h.versions[2].inputs.packageVersion = 'orphan' },
    h => { h.versions[2].inputs.componentIds = ['unknown'] },
    h => { h.versions[2].inputs.reviewStreams = ['unknown'] },
    h => { h.currentMatch = h.savedMatch = 0 },
    h => { h.currentMatch = 4 },
    h => { h.currentEqualsSaved = false },
    h => { h.saved.streamCount++ },
    h => { h.current.unitCount++ },
    h => { h.current.path = '/project.json' },
    h => { h.versionId = 'save' },
    h => { h.versionId = 'wire' },
    h => { h.versionId = 'move' },
    h => { h.versionId = 'snap-2' },
    (_, s) => { s.controls.pendingDrafts = 1 },
    (_, s) => { s.controls.phase = 'saving' },
    (_, s) => { s.close = { closeId: 'close' } },
  ]) {
    const s = model()
    change(s.library.modelHistory, s)
    assert.throws(() => capture(s), /能力不匹配/, String(change))
  }
})

test('independent requirements and review status survive identical project bytes and absent layout files', () => {
  const s = model()
  const h = s.library.modelHistory
  const required = {
    ...oneUnit, streamCount: 1, componentIds: ['comp-a'], packageId: 'synthetic-quaternary-v17',
    packageVersion: '2025.1.1', payloadFingerprint: 'sha256:' + 'b'.repeat(64),
  }
  const old = version(3, required, 1)
  const review = version(4, { ...required, reviewStreams: ['orphan'] }, 3)
  old.layout = 'missing'
  review.layout = 'damaged'
  review.sha256 = old.sha256
  h.versions.push(old, review)
  s.library.active.versionCount = 5
  h.comparison = { leftId: 'snap-3', rightId: 'snap-4', rows: [
    { group: '来源复核', label: 'orphan 配方来源', before: '无待复核项', after: '待复核', streamId: 'orphan', unitId: null },
  ] }
  assert.equal(capture(s), s)
  assert.deepEqual(versionTree(h.versions).map(r => [r.version.number, r.parent]), [
    [0, undefined], [1, 0], [2, 1], [3, 1], [4, 3],
  ])
  for (const inputs of [
    { ...required, componentIds: ['comp-a', 'comp-a'] },
    { ...required, packageVersion: null },
    { ...required, payloadFingerprint: 'sha256:wrong' },
    { ...required, reviewStreams: ['s1', 's2'] },
  ]) {
    old.inputs = inputs
    assert.throws(() => capture(s), /能力不匹配/)
  }
})

test('on-demand comparison is read-only with drafts, uses real IDs and rejects malformed rows', () => {
  const s = model()
  const h = s.library.modelHistory
  const c = s.controls
  c.pendingDrafts = 1
  c.canSelectPackage = false
  c.layout.placeId = c.topology.editId = h.versionId = null
  h.comparison = { leftId: 'snap-1', rightId: 'current', rows: [{ ...heatRow }] }
  assert.equal(capture(s), s)
  assert.match(modelVersionBlock(s), /草稿/)
  for (const action of [compare(), compare('snap-1', 'saved'), compare('snap-1', 'snap-2')]) {
    assert.ok(allows(s, action))
  }
  for (const action of [
    freeze(), branch('continue'), compare('snap-0', 'snap-0'), compare('case'), compare('snap-2', 'old'),
    { command: 'compare_model_versions', payload: { ...compare().payload, path: '/tmp' } },
  ]) assert.equal(allows(s, action), false)
  for (const variation of [
    { leftId: 'other' }, { rightId: 'snap-1' }, { rows: null }, { rows: [{ ...heatRow, streamId: 'duplicate' }] },
    { rows: [{ ...heatRow, before: 40 }] }, { rows: [{ ...heatRow, before: null, after: null }] },
    { rows: [{ ...heatRow, layout: 'missing' }] },
  ]) {
    const copy = structuredClone(s)
    Object.assign(copy.library.modelHistory.comparison, variation)
    assert.throws(() => capture(copy), /能力不匹配/)
  }
})

test('working comparison keeps saved on the left and ignores late responses for a previously selected version', () => {
  const s = model()
  const h = s.library.modelHistory
  const selected = compare('snap-1', 'current').payload
  s.controls.dirty = true
  h.currentEqualsSaved = false
  h.currentMatch = null
  h.comparison = { ...selected, rows: [{ ...heatRow, after: '43000 W' }] }
  assert.equal(capture(s), s)
  assert.deepEqual(workingComparison, { leftId: 'saved', rightId: 'current' })
  assert.ok(allows(s, { command: 'compare_model_versions', payload: workingComparison }))
  assert.equal(modelRows(h, workingComparison), undefined)
  const row = { ...heatRow, before: '35000 W', after: '43000 W' }
  h.comparison = { ...workingComparison, rows: [row] }
  assert.equal(capture(s), s)
  assert.deepEqual(modelRows(h, workingComparison), [row])
  assert.equal(modelRows(h, selected), undefined)
  assert.equal(modelRows(h, compare('current', 'saved').payload), undefined)
  assert.equal(allows(s, branch('keep', false, { snapshotId: 'saved' })), false)
  assert.equal(allows(s, branch('keep', false, { snapshotId: 'current' })), false)
  h.comparison.rows = []
  assert.deepEqual(modelRows(h, workingComparison), [])
})

test('an unavailable dependency permits comparison but never a branch switch', () => {
  const s = model()
  const v = s.library.modelHistory.versions[1]
  v.dependencyMatches = false
  Object.assign(v.inputs, { packageId: 'synthetic-quaternary-v17', packageVersion: 'previous',
    payloadFingerprint: 'sha256:' + 'b'.repeat(64) })
  assert.equal(capture(s), s)
  assert.ok(allows(s, compare(v.snapshotId)))
  assert.equal(allows(s, branch('continue', false, { snapshotId: v.snapshotId })), false)
  assert.ok(allows(s, branch('continue')))
})

test('first freeze and protective save require consent, discarding to V0 and layout alone do not upgrade', () => {
  for (const schema of [5, 6]) {
    const s = model(schema)
    s.controls.saveId = null
    assert.equal(capture(s), s)
    assert.ok(allows(s, freeze(true)))
    assert.ok(allows(s, branch('keep', true)))
    assert.ok(allows(s, branch('discard')))
    for (const action of [freeze(), branch('keep'), branch('continue'), branch('discard', true)]) {
      assert.equal(allows(s, action), false)
    }
    const h = s.library.modelHistory
    s.graph.units = s.controls.layout.positions = []
    h.current = h.saved = structuredClone(empty)
    h.currentMatch = h.savedMatch = 0
    s.library.active.differsFromBase = s.library.active.differsFromV0 = false
    s.controls.layout.dirty = true
    assert.equal(capture(s), s)
    assert.equal(protectModel(s), true)
    assert.deepEqual(preview(h), [[0, true]])
    assert.equal(allows(s, freeze(true)), false)
    assert.equal(allows(s, branch('continue')), false)
    assert.equal(allows(s, branch('keep', true)), false)
    assert.ok(allows(s, branch('keep')))
  }
})

test('protection numbers come only from exact host matches, never counts, layout, or the body hash', () => {
  const s = capture(model())
  const h = s.library.modelHistory
  assert.equal(protectModel(s), false)
  assert.ok(allows(s, branch('continue')))
  assert.equal(allows(s, branch('keep')), false)
  assert.equal(allows(s, freeze()), false)
  h.currentEqualsSaved = false
  s.controls.dirty = true
  h.currentMatch = null
  assert.equal(protectModel(s), true)
  assert.deepEqual(preview(h), [[2, true], [3, false]])
  assert.ok(allows(s, freeze()))
  assert.ok(allows(s, branch('keep')))
  h.savedMatch = null
  s.library.active.differsFromBase = true
  assert.deepEqual(preview(capture(s).library.modelHistory), [[3, false], [4, false]])
  h.currentMatch = 1
  assert.deepEqual(preview(h), [[3, false], [1, true]])
  h.currentMatch = null
  h.currentEqualsSaved = true
  s.controls.dirty = false
  assert.equal(protectModel(s), true)
  assert.deepEqual(preview(h), [[3, false]])
  for (const action of [
    freeze(true), freeze(false, { versionId: 'save' }), freeze(false, { name: '字'.repeat(61) }),
    freeze(false, { note: 'bad\u0000note' }), freeze(false, { draftId: 'draft' }),
    branch('continue'), branch('keep', false, { snapshotId: '1' }), branch('keep', false, { path: '/tmp' }),
  ]) assert.equal(allows(s, action), false)
  for (const lock of [
    r => { r.package.candidateId = 'other' },
    r => { r.controls.topology.preview = {} },
    r => { r.close = {} },
    r => { r.controls.basis.upgradeId = 'upgrade' },
    r => { r.controls.phase = 'saving' },
  ]) {
    const other = structuredClone(s)
    lock(other)
    for (const a of [compare(), freeze(), branch('keep')]) assert.equal(allows(other, a), false)
  }
  for (const a of [compare(), freeze(), branch('keep')]) assert.equal(allowsModelHistory(s, a, true), false)
})

test('bridge keeps template commands separate and never replays an earlier modeling grant', async t => {
  const calls = []
  globalThis.window = Object.assign(new EventTarget(), {
    setTimeout, clearTimeout, __RF_PAGE__: '1',
    __TAURI_INTERNALS__: {
      transformCallback: () => 1,
      invoke: async (name, payload) => calls.push({ name, ...payload }),
    },
  })
  t.after(() => { delete globalThis.window })
  const client = await import('../src/connection.ts?modelHistory')
  client.connect()
  const { replies } = calls[0]
  let sequence = 0
  const show = value => {
    replies.onmessage({ ...reply(value, ++sequence), requestId: String(calls.length), outcome: 'accepted' })
    assert.equal(client.current().frame?.snapshot, value)
    assert.equal(client.current().pending, false)
  }
  const initial = model(6)
  show(initial)
  for (const command of ['save_version', 'continue_version', 'preview_export', 'preview_fork']) {
    assert.equal(client.send({ command, payload: { saveId: 'save' } }), false)
  }
  assert.equal(client.send(compare()), true)
  assert.equal(client.send(freeze(true)), false)
  const reviewed = structuredClone(initial)
  reviewed.library.modelHistory.comparison = { ...compare().payload, rows: [{ ...heatRow, before: null }] }
  show(reviewed)
  assert.equal(client.send(freeze()), false)
  assert.equal(client.send(freeze(true)), true)
  const next = model()
  next.library.modelHistory.versionId = 'fresh'
  show(next)
  assert.equal(client.send(branch('continue')), false)
  assert.equal(client.send(branch('continue', false, { versionId: 'fresh' })), true)
  show(next)
  assert.deepEqual(calls.slice(1).map(c => c.request.action.command), [
    'compare_model_versions', 'freeze_model_version', 'continue_model_version',
  ])
})
