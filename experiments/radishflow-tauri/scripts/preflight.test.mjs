import assert from 'node:assert/strict'
import { test } from 'node:test'
import { receive } from '../src/protocol.ts'
import { allowsHeater } from '../src/heaterDesign.ts'
import { primaryAction, phaseLabel } from '../src/workbenchLayout.ts'
import { workbenchStatus } from '../src/workbenchStatus.ts'
import { navigate, reconcile } from '../src/streamNavigation.ts'

const ids = ['comp-a', 'comp-b', 'comp-c', 'comp-d']
const fractions = { 'comp-b': 0, 'comp-c': 0.2, 'comp-d': 0.5, 'comp-a': 0.3 }
const packageId = 'synthetic-quaternary-v17'
const port = (direction, streamId) => ({ name: direction, direction, kind: 'material', streamId })
const issue = (category, field, unitId) => ({
  category, code: 'studio.pr76.specification', message: '检查规格', unitId,
  port: null, field, componentId: null, streamId: null,
})
const reply = (value, sequence = 1, kind = 'snapshot') => ({
  sequence, protocolVersion: 1, sessionId: 'session', viewId: 'view', outcome: 'accepted', data: { kind, value },
})
const capture = s => receive(null, reply(s))

function model(phase = 'idle', paused = false) {
  const units = [
    { id: 'h', kind: 'heater', tag: '重名', heatDutyW: 1250, ports: [port('inlet', 's'), port('outlet', 't')] },
    { id: 'f', kind: 'feed', tag: '重名', ports: [port('outlet', 's')] },
  ]
  const components = ids.map(id => ({ id, name: id }))
  const feed = { temperatureK: 310, pressurePa: 5e6, totalMolarFlowMolS: 1, overallMoleFractions: { ...fractions } }
  const idle = phase === 'idle'
  const active = phase === 'solving' || phase === 'verifying'
  return {
    graph: {
      documentId: 'doc', revision: 2, propertyPackageId: packageId, units, components,
      streams: [{ id: 's', feed }, { id: 't', feed: null }],
    },
    controls: {
      phase, mode: paused ? 'paused' : 'auto', canEdit: true, pendingDrafts: 0, runId: active ? 'run' : null,
      canPause: !paused, canResume: paused && idle, canSelectPackage: idle,
      layout: { positions: units.map((u, x) => ({ unitId: u.id, x, y: 0 })), editId: idle ? 'move' : null,
        placeId: idle ? 'place' : null, dirty: false, viewport: null, warning: null },
      topology: { editId: idle ? 'edit' : null, preview: null, redoId: null },
      basis: { schemaVersion: 5, reviews: [], upgradeId: null, components: components.map(c => ({ ...c, streamIds: ['s'] })) },
      preflight: { status: 'ready', components: 'ready', method: 'ready', parameters: 'ready', binding: 'ready', issues: [] },
    },
    package: { candidate: null, candidateId: null, bound: {
      packageId, version: '2026.12.1', fingerprint: 'test', source: 'local-bundled',
      componentIds: ['comp-c', 'comp-a', 'comp-d', 'comp-b'], hasEnthalpy: true,
    } },
    library: { entries: [], active: { authoring: true, caseId: 'active' }, recovery: null },
    issue: null, drafts: [], close: null, result: null,
  }
}

function solved() {
  const s = model()
  s.result = {
    resultId: 'verified',
    readings: {
      steps: [
        { index: 0, unitId: 'f', consumedStreamIds: [], producedStreamIds: ['s'], energyBalance: null },
        { index: 1, unitId: 'h', consumedStreamIds: ['s'], producedStreamIds: ['t'], energyBalance: {
          inletEnthalpyFlowW: 100, outletEnthalpyFlowW: 1350, heatDutyW: 1250,
          residualW: 0, residualScaleW: 1350, scaledResidual: 0,
        } },
      ],
      streams: ['t', 's'].map(id => ({
        id, temperatureK: id === 's' ? 310 : 335, pressurePa: 5e6, totalMolarFlowMolS: 1,
        overallMoleFractions: { ...fractions }, overallMolarEnthalpyJPerMol: 100,
        phases: [{ label: 'overall', phaseFraction: 1, moleFractions: { ...fractions }, molarEnthalpyJPerMol: 100 }],
      })),
    },
  }
  return s
}

function heaterStage(stage, phase = 'idle') {
  const s = model(phase, true)
  const unit = s.graph.units[0]
  unit.outletTemperatureK = null
  unit.outletPressurePa = null
  s.result = solved().result
  const evidence = { actualK: 335, residualK: 0, componentMolS: 0, energyW: 1e-8, scaled: 1e-12 }
  s.controls.heaterDesign = {
    stage, taskId: 'task', actionId: 'fresh', unitId: 'h', streamId: 't',
    observedK: 335, fields: { target: '335 K', lower: '0 W', upper: '2 kW' }, message: null,
    check: { targetK: 335, lowerW: 0, upperW: 2000, beforeW: 1250, outletPressurePa: null },
    trial: stage === 'trial' ? null : {
      dutyW: 1250, method: 'radishflow.acyclic-pr76/1', fingerprint: 'test', temperaturePassK: 335, evidence,
    },
    forward: stage === 'reviewed' ? { resultId: 'verified', met: true, evidence: { ...evidence } } : null,
  }
  return s
}

test('heater grants bind the current outlet, result, stage and single-use action', () => {
  const s = solved()
  const reading = { resultId: 'verified', streamId: 't' }
  const open = { kind: 'open', unitId: 'h', reading }
  assert.ok(allowsHeater(s, open))
  for (const invalid of [{ resultId: 'old' }, { streamId: 's' }, { dutyW: 10 }]) {
    assert.equal(allowsHeater(s, { ...open, reading: { ...reading, ...invalid } }), false)
  }
  s.result.readings.streams[0].totalMolarFlowMolS = 0
  assert.equal(allowsHeater(s, open), false)
  const preview = heaterStage('preview')
  const adopt = { kind: 'step', actionId: 'fresh', step: 'adopt' }
  assert.ok(allowsHeater(preview, adopt))
  assert.equal(allowsHeater(preview, { ...adopt, dutyW: 5000 }), false)
  assert.equal(allowsHeater(preview, { ...adopt, actionId: 'old' }), false)
  assert.equal(allowsHeater(heaterStage('candidate'), adopt), false)
})

test('only an isolated trial may retain a previous result during solve and drain', () => {
  const s = heaterStage('trial', 'solving')
  capture(s)
  s.controls.heaterDesign.stage = 'forward'
  assert.throws(() => capture(s))
  const draining = heaterStage('trial', 'draining')
  assert.throws(() => capture(draining))
  draining.controls.drainingTrial = true
  capture(draining)
  delete draining.controls.heaterDesign
  capture(draining)
  delete draining.controls.drainingTrial
  assert.throws(() => capture(draining))
})

test('a trial cannot borrow another plan, package, evidence or formal verdict', () => {
  const mutations = [
    d => { d.streamId = 's' },
    d => { d.trial.dutyW = 9999 },
    d => { d.trial.fingerprint = 'other' },
    d => { d.trial.evidence.energyW = 1 },
    d => { d.forward.resultId = 'other' },
    d => { d.forward.met = false },
    d => { d.forward.evidence.actualK += 0.001 },
    d => { d.forward.evidence.componentMolS = -1 },
  ]
  capture(heaterStage('reviewed'))
  for (const mutate of mutations) {
    const s = heaterStage('reviewed')
    mutate(s.controls.heaterDesign)
    assert.throws(() => capture(s))
  }
})

test('a verified model resolves arbitrary steps, phases and material port IDs after the complete delta', () => {
  const s = solved()
  const frame = capture(model('verifying'))
  for (const keys of [['controls', 'result'], ['result', 'controls']]) {
    const delta = keys.map(kind => ({ kind, value: s[kind] }))
    const current = receive(frame, reply(delta, 2, 'changes'))
    assert.deepEqual(current.snapshot, s)
    assert.equal(primaryAction(s), 'result')
    assert.equal(phaseLabel(s), '已收敛')
    assert.match(workbenchStatus(s).status, /已复核/)
  }
  for (const mutate of [
    r => { r.resultId = '' },
    r => { r.readings.steps.pop() },
    r => { r.readings.steps[0].unitId = 'h' },
    r => { r.readings.steps[0].producedStreamIds = ['t'] },
    r => { r.readings.steps[1].consumedStreamIds = ['t'] },
    r => { r.readings.steps[1].energyBalance.residualScaleW = NaN },
    r => { r.readings.streams[1].id = 't' },
    r => { r.readings.streams[0].id = 'old' },
    r => { delete r.readings.streams[0].overallMoleFractions['comp-b'] },
    r => { r.readings.streams[0].overallMoleFractions.other = 0 },
    r => { r.readings.streams[0].phases.push(r.readings.streams[0].phases[0]) },
    r => { r.readings.streams[0].phases[0].molarEnthalpyJPerMol = Infinity },
  ]) {
    const broken = structuredClone(s)
    mutate(broken.result)
    assert.throws(() => capture(broken), /建模计算/)
  }
})

test('pending drafts retain applied readings but a changed duty invalidates them even at the same revision', () => {
  const s = solved()
  const c = s.controls
  c.pendingDrafts = 1
  c.canSelectPackage = false
  c.topology.editId = c.layout.placeId = null
  c.preflight.status = 'draft'
  c.preflight.issues = [issue('draft', null, 'h')]
  const frame = capture(s)
  assert.equal(primaryAction(s), 'draft')
  assert.match(workbenchStatus(s).status, /已应用规格/)
  const graph = structuredClone(s.graph)
  graph.units[0].heatDutyW = 2500
  const delta = [{ kind: 'graph', value: graph }]
  assert.throws(() => receive(frame, reply(delta, 2, 'changes')), /旧结果/)
  const next = receive(frame, reply([...delta, { kind: 'result', value: null }], 2, 'changes'))
  assert.equal(next.snapshot.graph.revision, s.graph.revision)
  assert.equal(next.snapshot.result, null)
  assert.equal(frame.snapshot.result.resultId, 'verified')
})

test('issues are scoped to the current unit, port, component, stream and field', () => {
  const s = model('idle', true)
  const c = s.controls
  c.canResume = false
  const check = { ...issue('conflict', 'pressure', 'h'), port: 'inlet', streamId: 's', componentId: 'comp-b' }
  c.preflight.status = 'conflict'
  c.preflight.issues.push(check)
  const frame = capture(s)
  assert.equal(primaryAction(s), 'preflight')
  assert.equal(phaseLabel(s), '输入冲突')
  for (const patch of [
    { category: 'ready' }, { field: 'output' }, { port: 'unknown' }, { unitId: null },
    { unitId: 'f' }, { componentId: 'other' }, { streamId: 'other' }, { code: '' }, { extra: true },
  ]) {
    const bad = structuredClone(s)
    Object.assign(bad.controls.preflight.issues[0], patch)
    assert.throws(() => capture(bad), /建模计算/)
  }
  const next = navigate(reconcile(undefined, frame), frame, { type: 'device', device: 'h', check })
  assert.equal(next.target.device, 'h')
})

test('an unqualified model cannot gain resume, a run token, a previous result or a history grant', () => {
  const s = model('idle', true)
  assert.equal(primaryAction(capture(s).snapshot), 'resume')
  const locked = structuredClone(s)
  locked.controls.canPause = true
  assert.throws(() => capture(locked), /建模计算/)
  const stale = solved()
  stale.controls.runId = 'stale'
  assert.throws(() => capture(stale), /建模计算/)
  const draining = model('draining', true)
  draining.controls.canResume = true
  assert.throws(() => capture(draining), /建模计算/)
  const staleResult = solved()
  staleResult.controls.reviewingSaved = true
  assert.throws(() => capture(staleResult), /建模计算/)
  for (const mutate of [
    s => { delete s.controls.preflight },
    s => { s.controls.preflight.binding = 'review' },
    s => { s.controls.preflight.parameters = 'conflict' },
    s => { s.controls.preflight.method = 'unsupported' },
    s => { s.controls.preflight.components = 'missing' },
    s => { s.library.history = {} },
    s => { s.controls.preflight.status = 'draft' },
    s => { s.controls.preflight.status = 'unsupported'; s.controls.preflight.issues.push(issue('unsupported', 'basis', null)) },
    s => { s.controls.basis.reviews.push({ unitId: 'f', streamId: 's', reviewId: null }) },
    s => { s.package.bound = null; s.controls.basis.components = [] },
  ]) {
    for (const initial of [s, solved(), model('solving')]) {
      const bad = structuredClone(initial)
      mutate(bad)
      assert.throws(() => capture(bad), mutate.toString())
    }
  }
})

test('the bridge only forwards the current pause, explicit resume and matching cancellation', async t => {
  const calls = []
  globalThis.window = Object.assign(new EventTarget(), {
    __RF_PAGE__: '1', setTimeout, clearTimeout,
    __TAURI_INTERNALS__: { transformCallback: () => 1, invoke: async (_, payload) => calls.push(payload) },
  })
  t.after(() => { delete globalThis.window })
  const client = await import('../src/connection.ts?preflight')
  client.connect()
  const { replies } = calls[0]
  let sequence = 0
  const show = s => {
    replies.onmessage({ ...reply(s, ++sequence), requestId: String(calls.length) })
    assert.equal(client.current().frame?.snapshot, s)
  }
  const pause = { command: 'pause_auto' }
  const resume = { command: 'resume_auto' }
  const cancel = { command: 'cancel_run', payload: { runId: 'run' } }
  show(solved())
  assert.equal(client.send(resume), false)
  assert.equal(client.send(cancel), false)
  assert.equal(client.send(pause), true)
  show(model('idle', true))
  assert.equal(client.send(pause), false)
  assert.equal(client.send({ ...resume, payload: {} }), false)
  assert.equal(client.send(resume), true)
  for (const phase of ['solving', 'verifying']) {
    const s = model(phase)
    show(s)
    assert.equal(primaryAction(s), 'cancel')
    assert.equal(client.send({ ...cancel, payload: { runId: 'previous' } }), false)
    assert.equal(client.send({ ...cancel, payload: { runId: 'run', path: 'path' } }), false)
  }
  assert.equal(client.send(cancel), true)
  const draining = model('draining', true)
  show(draining)
  assert.equal(phaseLabel(draining), '正在取消')
  assert.equal(client.send(resume), false)
  assert.equal(client.send(cancel), false)
  show(model('idle', true))
  assert.equal(client.send(resume), true)
  show(solved())
  assert.deepEqual(calls.slice(1).map(c => c.request.action.command), ['pause_auto', 'resume_auto', 'cancel_run', 'resume_auto'])
})
