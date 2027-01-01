import assert from 'node:assert/strict'
import { test } from 'node:test'
import { allowsBasis } from '../src/basisProtocol.ts'
import { modelFeeds, reviewBasis } from '../src/componentSelection.ts'
import { primaryAction, phaseLabel, commandChoices } from '../src/workbenchLayout.ts'
import { workbenchStatus } from '../src/workbenchStatus.ts'
import { receive } from '../src/protocol.ts'
import { waitingForModel } from './model-fixture.mjs'

const ids = ['comp-a', 'comp-b', 'comp-c', 'comp-d']
const pkg = {
  packageId: 'synthetic-quaternary-v17', version: '2026.12.1', source: 'local-bundled',
  fingerprint: 'fingerprint', componentIds: [ids[2], ids[0], ids[3], ids[1]], hasEnthalpy: true,
}
const unit = (id, streamId) => ({ id, kind: 'feed', ports: [{ name: 'outlet', direction: 'outlet', kind: 'material', streamId }] })
function model() {
  const units = [unit('unit-a', 'original'), unit('unit-b', 'fresh'), unit('unit-c', null)]
  const components = ids.map((id, i) => ({ id, name: id, streamIds: i < 2 ? ['original', 'loose'] : [] }))
  return {
    graph: {
      documentId: 'doc', revision: 6, propertyPackageId: pkg.packageId,
      components: [{ id: ids[0], name: 'renamed' }, { id: ids[1], name: 'second' }],
      streams: [
        { id: 'original', feed: { overallMoleFractions: { 'comp-a': 1, 'comp-b': 0 } } },
        { id: 'fresh', feed: null }, { id: 'loose', feed: null },
      ], units,
    },
    controls: {
      ...waitingForModel(),
      phase: 'idle', canEdit: true, canSelectPackage: true, pendingDrafts: 0,
      basis: { schemaVersion: 6, components, reviews: [], upgradeId: null },
      layout: { editId: 'move', placeId: 'place', positions: units.map((u, i) => ({ unitId: u.id, x: 5 * i, y: 0 })),
        dirty: false, viewport: null, warning: null },
      topology: { editId: 'wire', redoId: null, preview: null }, historyId: 'undo', saveId: 'save',
    },
    library: { entries: [], recovery: null, active: { authoring: true, caseId: 'case' } },
    package: { bound: { ...pkg }, candidate: null, candidateId: null },
    issue: null, drafts: [], result: null, close: null,
  }
}

function freeze(s) {
  const c = s.controls
  c.historyId = c.saveId = c.layout.placeId = c.layout.editId = c.topology.editId = null
  return s
}

function selection() {
  const s = freeze(model())
  s.package.candidate = { ...pkg }
  s.package.candidateId = 'candidate'
  return s
}

const reply = (value, sequence = 1, kind = 'snapshot') => ({
  sessionId: 'session', viewId: 'page', sequence, protocolVersion: 1, data: { kind, value },
})
const capture = s => receive(null, reply(s)).snapshot
const confirm = componentIds => ({ command: 'confirm_components', payload: { candidateId: 'candidate', componentIds } })
const review = { unitId: 'unit-a', streamId: 'original', reviewId: 'review' }
const accept = { command: 'confirm_feed_review', payload: { reviewId: 'review' } }

test('a newly declared basis offers all four by stable ID, including an explicit empty selection', () => {
  const s = selection()
  const basis = s.controls.basis
  basis.schemaVersion = 5
  basis.components.forEach(row => { row.streamIds = [] })
  s.graph.propertyPackageId = null
  s.graph.components = []
  s.graph.streams = []
  s.graph.units = []
  s.controls.layout.positions = []
  s.package.bound = null
  assert.equal(capture(s), s)
  assert.equal(primaryAction(s), 'check')
  assert.equal(commandChoices(s.graph, 'PR76').match.action, 'package')
  assert.equal(workbenchStatus(s).confirmation, '确认并应用')
  const old = { candidateId: 'old', ids: [ids[0]] }
  assert.deepEqual(reviewBasis(s.graph, basis, 'candidate', old).ids, ids)
  for (const selection of [[], [ids[2]], [ids[3], ids[0]], ids.slice(0, 3), ids]) {
    assert.equal(allowsBasis(s, confirm(selection), false), true)
  }
  s.graph.propertyPackageId = pkg.packageId
  assert.equal(capture(s), s)
  assert.deepEqual(reviewBasis(s.graph, basis, 'candidate', old).ids, [])
})

test('subsets keep names, zero fractions, deleted-source references and feed-specific gaps', () => {
  const s = capture(selection())
  const { graph, controls: { basis } } = s
  const current = reviewBasis(graph, basis, 'candidate')
  assert.deepEqual(current.ids, ids.slice(0, 2))
  assert.equal(current.rows[0].name, 'renamed')
  const edited = reviewBasis(graph, basis, 'candidate', { candidateId: 'candidate', ids: [ids[0], ids[3]] })
  assert.deepEqual(edited.added, [ids[3]])
  assert.deepEqual(edited.missing.map(c => c.id), [ids[1]])
  assert.deepEqual(edited.affected, ['original', 'loose'])
  assert.deepEqual(modelFeeds(graph, basis).map(f => f.state), ['已配置', '待配置', '未接出口'])
  graph.components.push({ id: ids[3] })
  assert.equal(modelFeeds(graph, basis)[0].state, '缺 1 项')
  basis.reviews = [{ ...review, reviewId: null }]
  assert.equal(modelFeeds(graph, basis)[0].state, '待复核 · 缺 1 项')
  assert.equal(capture(s), s)
})

test('a package preview accepts only this reviewed subset, cancellation or departure', () => {
  const s = capture(selection())
  const deny = [
    confirm([]), confirm(['unknown', ...ids]), confirm([...ids, ids[0]]), confirm([ids[0]]),
    { command: 'select_package' }, { command: 'confirm_package', payload: { candidateId: 'candidate' } },
    { command: 'undo', payload: { historyId: 'undo' } }, { command: 'apply_draft' }, accept,
    { command: 'preview_topology' }, { command: 'save_copy' }, { command: 'discard_package', payload: { candidateId: 'old' } },
    { command: 'confirm_components', payload: { ...confirm(ids).payload, path: '/tmp/other' } },
  ]
  for (const action of deny) assert.equal(allowsBasis(s, action, false), false)
  assert.ok(allowsBasis(s, confirm(ids), false))
  assert.ok(allowsBasis(s, confirm([ids[1], ids[0]]), false))
  assert.ok(allowsBasis(s, { command: 'discard_package', payload: { candidateId: 'candidate' } }, false))
  assert.equal(allowsBasis(s, confirm(ids), true), false)
  const start = { command: 'select_package' }
  const current = capture(model())
  assert.ok(allowsBasis(current, start, false))
  assert.equal(allowsBasis(current, start, true), false)
  current.controls.pendingDrafts = 1
  assert.equal(allowsBasis(current, start, false), false)
})

test('same-value review depends on the current owner, outlet, complete graph set and a live binding', () => {
  const s = model()
  s.controls.basis.reviews = [review]
  assert.equal(capture(s), s)
  assert.equal(primaryAction(s), 'review')
  assert.equal(phaseLabel(s), '待复核')
  assert.equal(allowsBasis(s, accept, false), true)
  assert.equal(allowsBasis(s, accept, true), false)
  for (const payload of [{ reviewId: 'old' }, { reviewId: 'review', streamId: 'fresh' }]) {
    assert.equal(allowsBasis(s, { ...accept, payload }, false), false)
  }
  for (const mutate of [
    r => { r.controls.basis.reviews[0].unitId = 'unit-b' },
    r => { r.controls.basis.reviews[0].streamId = 'loose' },
    r => { r.controls.basis.reviews[0].reviewId = 'save' },
    r => { r.controls.basis.reviews.push(review) },
    r => { r.graph.components.push({ id: ids[2] }) },
    r => { r.package.bound = null; r.controls.basis.components = [] },
  ]) {
    const r = structuredClone(s)
    mutate(r)
    assert.throws(() => capture(r), /能力不匹配/)
  }
  s.package.bound = null
  s.controls.basis.components = []
  s.controls.basis.reviews = [{ ...review, reviewId: null }]
  assert.equal(capture(s), s)
  assert.equal(primaryAction(s), 'check')
  assert.equal(allowsBasis(s, accept, false), false)
  assert.match(workbenchStatus(s).status, /重新确认/)
})

test('component references and package metadata are validated after the complete delta', () => {
  const frame = receive(null, reply(model()))
  const current = selection()
  const delta = s => reply(['controls', 'package'].map(kind => ({ kind, value: s[kind] })), 2, 'changes')
  assert.deepEqual(receive(frame, delta(current)).snapshot, current)
  for (const mutate of [
    r => { r.controls.basis.schemaVersion = 7 },
    r => { r.controls.basis.components[1].streamIds = ['loose'] },
    r => { r.controls.basis.components[0].streamIds.push('missing') },
    r => { r.controls.basis.components[0].streamIds.push('loose') },
    r => { r.controls.basis.components[3].streamIds.push('original') },
    r => { r.package.candidate = { ...pkg, componentIds: [ids[0], ...ids.slice(0, 3)] } },
    r => { r.package.candidate = { ...pkg, source: 'remote' } },
    r => { r.package.bound.packageId = 'other' },
    r => { r.controls.layout.editId = 'overlap' },
    r => { r.controls.topology.editId = 'overlap' },
    r => { r.controls.saveId = 'overlap' },
    r => { r.controls.canResume = true },
  ]) {
    const r = structuredClone(current)
    mutate(r)
    assert.throws(() => receive(frame, delta(r)), /能力不匹配/)
  }
  assert.equal(frame.snapshot.package.candidate, null)
})

test('v5 upgrade consent takes priority over close, save and layout grants', () => {
  const s = freeze(model())
  s.controls.basis.schemaVersion = 5
  s.controls.canSelectPackage = false
  s.controls.basis.upgradeId = 'upgrade'
  const resolve = confirm => ({ command: 'resolve_upgrade', payload: { upgradeId: 'upgrade', confirm } })
  for (const close of [null, { closeId: 'close', canSave: false }]) {
    s.close = close
    assert.equal(capture(s), s)
    assert.ok(allowsBasis(s, resolve(true), false))
    assert.ok(allowsBasis(s, resolve(false), false))
    for (const action of [
      { command: 'resolve_close' }, { command: 'save_copy' }, { command: 'select_package' },
      { ...resolve(true), payload: { upgradeId: 'previous', confirm: true } },
      { ...resolve(true), payload: { upgradeId: 'upgrade', confirm: true, path: '/tmp' } },
      resolve(1),
    ]) assert.equal(allowsBasis(s, action, false), false)
  }
  s.controls.basis.schemaVersion = 6
  assert.throws(() => capture(s), /能力不匹配/)
})

test('the bridge forwards only current basis, review and upgrade decisions', async t => {
  const calls = []
  globalThis.window = Object.assign(new EventTarget(), {
    setTimeout, clearTimeout, __RF_PAGE__: '1',
    __TAURI_INTERNALS__: {
      transformCallback: () => 1,
      invoke: async (name, payload) => calls.push({ name, ...payload }),
    },
  })
  t.after(() => { delete globalThis.window })
  const client = await import('../src/connection.ts?basis')
  client.connect()
  const { replies } = calls[0]
  let sequence = 0
  const show = value => {
    replies.onmessage({ ...reply(value, ++sequence), requestId: String(calls.length), outcome: 'accepted' })
    assert.equal(client.current().frame?.snapshot, value)
    assert.equal(client.current().pending, false)
  }
  show(model())
  assert.equal(client.send({ command: 'select_package' }), true)
  show(selection())
  assert.equal(client.send(confirm([ids[0]])), false)
  assert.equal(client.send(confirm(ids.slice(0, 2))), true)
  const reassigned = model()
  reassigned.controls.basis.reviews = [review]
  show(reassigned)
  assert.equal(client.send(accept), true)
  const saved = model()
  saved.controls.basis.schemaVersion = 5
  saved.controls.dirty = true
  show(saved)
  assert.equal(client.send(accept), false)
  client.requestSave()
  const upgrade = freeze(structuredClone(saved))
  upgrade.controls.canSelectPackage = false
  upgrade.controls.basis.upgradeId = 'new'
  show(upgrade)
  assert.equal(client.send({ command: 'close_case' }), false)
  assert.equal(client.send({ command: 'resolve_upgrade', payload: { upgradeId: 'new', confirm: false } }), true)
  show(saved)
  assert.deepEqual(calls.slice(1).map(c => c.request.action.command), [
    'select_package', 'confirm_components', 'confirm_feed_review', 'save_copy', 'resolve_upgrade',
  ])
})
