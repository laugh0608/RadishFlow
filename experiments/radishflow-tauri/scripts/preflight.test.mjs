import assert from 'node:assert/strict'
import { test } from 'node:test'
import { receive } from '../src/protocol.ts'
import { allowsVapor } from '../src/vaporDesign.ts'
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

// A direct heater → adiabatic drum, with different IDs for the two products.
function vaporStage(stage, phase = 'idle') {
  const s = heaterStage(stage, phase)
  const c = s.controls
  delete c.heaterDesign
  const product = name => ({ ...port('outlet', name), name })
  s.graph.units.push({ id: 'drum', kind: 'flash_drum', outletTemperatureK: null, outletPressurePa: 5e6,
    ports: [port('inlet', 't'), product('vapor'), product('liquid')] })
  c.layout.positions.push({ unitId: 'drum', x: 2, y: 0 })
  const readings = s.result.readings
  readings.steps.push({ index: 2, unitId: 'drum', consumedStreamIds: ['t'],
    producedStreamIds: ['liquid', 'vapor'], energyBalance: null })
  for (const id of ['liquid', 'vapor']) {
    s.graph.streams.push({ id, feed: null })
    const row = structuredClone(readings.streams[0])
    row.id = id
    row.totalMolarFlowMolS = 0.5
    row.phases.push({ ...row.phases[0], label: id })
    readings.streams.push(row)
  }
  const evidence = { actualMolS: 0.5, residualMolS: 0, componentMolS: 0, scaled: 0, energyW: 0 }
  c.vaporDesign = {
    taskId: 'task', actionId: 'grant', stage, unitId: 'drum', heaterId: 'h', streamId: 'vapor', liquidId: 'liquid',
    observedResultId: stage === 'reviewed' ? 'old' : 'verified', observedMolS: 0.5,
    fields: { target: '0.5 mol/s', lower: '1 kW', upper: '2 kW' }, message: null,
    check: { lowerW: 1000, upperW: 2000, beforeW: 1250, targetMolS: 0.5, outletPressurePa: null, fingerprint: 'test' },
    progress: null, failure: null,
    trial: ['ready', 'trial'].includes(stage) ? null :
      { dutyW: 1250, method: 'radishflow.acyclic-pr76/1', fingerprint: 'test', samples: 9, searchResidualMolS: 0, evidence },
    forward: stage === 'reviewed' ? { resultId: 'verified', met: true, evidence: { ...evidence } } : null,
  }
  return s
}

test('vapor actions only accept the actual two-phase reading and a fresh matching step', () => {
  const s = vaporStage('preview')
  capture(s)
  const adopt = { kind: 'step', step: 'adopt', actionId: 'grant' }
  assert.ok(allowsVapor(s, adopt))
  assert.ok(!allowsHeater(s, adopt))
  for (const patch of [{ actionId: 'old' }, { dutyW: 1 }, { path: 'x' }, { step: 'forward' }]) {
    assert.ok(!allowsVapor(s, { ...adopt, ...patch }))
  }
  delete s.controls.vaporDesign
  const open = { kind: 'open', unitId: 'drum', reading: { resultId: 'verified', streamId: 'vapor' } }
  assert.ok(allowsVapor(s, open))
  for (const patch of [{ streamId: 'liquid' }, { resultId: 'old' }, { target: 1 }]) {
    assert.ok(!allowsVapor(s, { ...open, reading: { ...open.reading, ...patch } }))
  }
  s.result.readings.streams.find(r => r.id === 'liquid').totalMolarFlowMolS = 0
  assert.ok(!allowsVapor(s, open))
})

test('vapor progress is a controls delta, never an adoption grant or a late drain update', () => {
  const s = vaporStage('trial', 'solving')
  const initial = capture(s)
  const c = structuredClone(s.controls)
  const d = c.vaporDesign
  d.progress = { stage: { kind: 'probe', dutyW: 1500 }, completed: 1, last: { dutyW: 1000, residualMolS: -0.1 } }
  const frame = receive(initial, reply([{ kind: 'controls', value: c }], 2, 'changes'))
  assert.equal(frame.snapshot.result, s.result)
  assert.ok(!allowsVapor(frame.snapshot, { kind: 'step', step: 'adopt', actionId: 'grant' }))
  for (const mutate of [
    p => { p.completed = 74 }, p => { p.last = null }, p => { p.stage.dutyW = 3000 },
    p => { p.last.residualMolS = Infinity }, p => { p.stage.kind = 'receive' },
  ]) {
    const copy = structuredClone(frame.snapshot)
    mutate(copy.controls.vaporDesign.progress)
    assert.throws(() => capture(copy))
  }
  const draining = vaporStage('trial', 'draining')
  assert.throws(() => capture(draining))
  draining.controls.drainingTrial = true
  capture(draining)
  draining.controls.vaporDesign.progress = d.progress
  assert.throws(() => capture(draining))
})

test('vapor failures retain the issuing task, diagnostic and measured outlets together', () => {
  const s = vaporStage('ready')
  const d = s.controls.vaporDesign
  d.message = '搜索未括根'
  d.failure = { stage: { kind: 'search' }, samples: 9, diagnostic: { code: 'studio.pr76.vapor_no_bracket',
    message: d.message, unitIds: ['h', 'drum'], streamIds: ['vapor', 'liquid'], componentIds: [] } }
  capture(s)
  d.failure.diagnostic.streamIds.pop()
  assert.throws(() => capture(s))
})

test('adopting the current vapor duty keeps the reading but requires a new formal verdict', () => {
  const s = vaporStage('adopted')
  const d = s.controls.vaporDesign
  d.check.lowerW = d.trial.dutyW
  d.fields.lower = '1250 W'
  assert.equal(d.observedResultId, s.result.resultId)
  capture(s)
  const step = action => ({ kind: 'step', step: action, actionId: d.actionId })
  assert.ok(!allowsVapor(s, step('adopt')))
  assert.ok(allowsVapor(s, step('forward')))

  const changed = structuredClone(s)
  changed.controls.vaporDesign.check.beforeW = 1300
  assert.throws(() => capture(changed), 'a changed duty cannot keep the previous readings')
  d.forward = { resultId: s.result.resultId, met: true, evidence: { ...d.trial.evidence } }
  assert.throws(() => capture(s), 'adoption alone is not a formal check')
  d.stage = 'reviewed'
  assert.throws(() => capture(s), 'the original observation cannot certify itself')
  s.result.resultId = d.forward.resultId = 'recomputed'
  capture(s)
})

test('vapor preflight, replay, package and formal result must agree, including missing evidence', () => {
  const reviewed = vaporStage('reviewed')
  capture(reviewed)
  const d = reviewed.controls.vaporDesign
  d.forward.met = null
  d.forward.evidence = null
  d.message = '证据不足'
  capture(reviewed)
  for (const mutate of [
    v => { v.forward.met = false }, v => { v.forward.resultId = 'old' }, v => { v.observedResultId = 'verified' },
    v => { v.check.fingerprint = 'old' }, v => { v.heaterId = 'f' }, v => { v.liquidId = 'vapor' },
    v => { v.trial.evidence.energyW = 1 }, v => { v.trial.dutyW = 3000 }, v => { v.trial.searchResidualMolS = 1e-7 },
    v => { v.forward.evidence.actualMolS = 1 }, v => { v.streamId = 'liquid' },
  ]) {
    const s = vaporStage('reviewed')
    mutate(s.controls.vaporDesign)
    assert.throws(() => capture(s))
  }
  const both = vaporStage('ready')
  both.controls.heaterDesign = heaterStage('preview').controls.heaterDesign
  assert.throws(() => capture(both))
})
