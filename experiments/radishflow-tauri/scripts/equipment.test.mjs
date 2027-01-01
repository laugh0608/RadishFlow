import assert from 'node:assert/strict'
import test from 'node:test'
import { receive } from '../src/protocol.ts'
import { waitingForModel } from './model-fixture.mjs'

function cell(text, units, applied = text) {
  return { text, unit: units[0], units, applied, dirty: text !== applied, error: null }
}

function snapshot(sequence, { mode = 'duty', duty = '35', pressure = '' } = {}) {
  const units = ['heater', 'heater', 'valve', 'flash_drum'].map((kind, i) => ({
    id: kind + i, kind, ports: [{ name: 'in', direction: 'inlet', kind: 'material', streamId: null }],
    outletTemperatureK: null, outletPressurePa: null, heatDutyW: kind === 'heater' ? 35000 : null,
  }))
  const drafts = units.map(({ id: unitId, kind }, i) => {
    const appliedMode = kind === 'heater' ? 'duty' : kind === 'valve' ? 'pressure' : 'unspecified'
    const equipment = {
      kind, unitId, appliedMode, mode: i === 0 ? mode : appliedMode,
      pressure: cell(i === 0 ? pressure : '', ['Pa', 'MPa'], ''),
      temperature: kind === 'valve' ? null : cell('', ['K', '°C']),
      duty: kind === 'heater' ? cell(i === 0 ? duty : '35', ['kW', 'W'], '35') : null,
      inletPressurePa: null, effectivePressurePa: null,
    }
    if (equipment.duty?.text === '-') equipment.duty.error = '请补全数值'
    const canDutyEnter = !!equipment.duty?.dirty && !equipment.duty.error && mode === 'duty' && !equipment.pressure.dirty
    const dirty = !!equipment.duty?.dirty || equipment.mode !== appliedMode || equipment.pressure.dirty
    return {
      unitId, field: 'equipment', equipment, dirty, canDutyEnter, text: '', unit: '', diagnostic: null,
      draftId: unitId + '-' + sequence, canEdit: true,
      submissionId: dirty && !equipment.duty?.error ? 'submit-' + sequence : null,
    }
  })
  const pendingDrafts = drafts.filter(d => d.dirty).length
  return {
    graph: { units, streams: [], components: [], documentId: 'doc', revision: 3, propertyPackageId: null },
    library: { active: { authoring: true, caseId: 'model' }, entries: [], recovery: null },
    drafts, issue: null, result: null, package: {}, close: null,
    controls: {
      ...waitingForModel(),
      canEdit: true, phase: 'idle', pendingDrafts, canSelectPackage: false,
      layout: { positions: units.map(({ id }, x) => ({ unitId: id, x, y: 0 })), editId: 'move',
        placeId: pendingDrafts ? null : 'place', viewport: null, dirty: false, warning: null },
      topology: { editId: pendingDrafts ? null : 'edit', redoId: null, preview: null },
    },
  }
}

function reply(sequence, options) {
  return {
    sessionId: 's', viewId: 'v', sequence, requestId: String(sequence), protocolVersion: 1,
    outcome: 'accepted', data: { kind: 'snapshot', value: snapshot(sequence, options) },
  }
}

test('the model owns each equipment review, its applied mode and one submission identity', () => {
  const initial = receive(null, reply(1))
  const next = reply(2, { duty: '0' })
  const drafts = next.data.value.drafts
  const delta = rows => ({ ...next, data: { kind: 'changes', value: [{ kind: 'drafts', value: rows }] } })
  assert.equal(receive(initial, delta(drafts)).snapshot.drafts[0].equipment.duty.text, '0')
  for (const corrupt of [
    d => { d[0].equipment.unitId = d[1].unitId },
    d => { d[0].draftId = d[1].draftId },
    d => { d[1].draftId = d[0].submissionId },
    d => { d[0].equipment.appliedMode = 'temperature' },
    d => { d[0].equipment.mode = 'unspecified' },
    d => { d[0].equipment.pressure.dirty = true },
    d => { d[0].equipment.pressure.error = '超压' },
    d => { d[0].equipment.pressure = d[0].equipment.temperature },
    d => { d[0].equipment.effectivePressurePa = -2 },
    d => { d[0].field = 'heaterDuty' },
    d => { d[0].feed = {} },
    d => { d[2].equipment.temperature = d[0].equipment.temperature },
    d => { d[3].equipment.kind = 'heater' },
    d => { d[3].equipment.duty = d[0].equipment.duty },
    d => { d[3].equipment.mode = 'duty' },
    d => { delete d[3].equipment },
  ]) {
    const rows = structuredClone(drafts)
    corrupt(rows)
    assert.throws(() => receive(initial, delta(rows)))
  }
  assert.equal(initial.snapshot.drafts[0].equipment.duty.text, '35')
  const wrong = reply(2)
  const s = wrong.data.value
  s.library.active.authoring = false
  delete s.controls.layout
  delete s.controls.topology
  assert.throws(() => receive(initial, wrong))
})

async function page(t, name) {
  const calls = []
  globalThis.window = Object.assign(new EventTarget(), {
    __RF_PAGE__: '1', setTimeout, clearTimeout,
    __TAURI_INTERNALS__: {
      transformCallback: () => 1,
      invoke: async (_, payload) => calls.push(payload),
    },
  })
  t.after(() => { delete globalThis.window })
  const c = await import('../src/connection.ts?equipment-' + name)
  c.connect()
  const deliver = message => calls[0].replies.onmessage(message)
  deliver(reply(1))
  const draft = (i = 0) => c.current().frame.snapshot.drafts[i]
  const action = () => calls.at(-1).request.action
  return { c, calls, draft, deliver, action }
}

test('only the active cells of the rendered object can be edited, independent of package binding', async t => {
  const { c, calls, draft, deliver, action } = await page(t, 'modes')
  const old = draft()
  c.edit(old, '500')
  c.editEquipment(old, 'temperature', '300')
  c.editEquipment(draft(2), 'duty', '17')
  c.switchEquipment(draft(2), 'pressure', 'W')
  c.editEquipment(draft(3), 'pressure', '2')
  assert.equal(c.modeEquipment(draft(2), 'pressure'), false)
  assert.equal(c.modeEquipment(old, 'adiabatic'), false)
  const edit = { kind: 'mode', mode: 'temperature' }
  const payload = { unitId: old.unitId, draftId: old.draftId, edit }
  for (const bad of [{ unitId: draft(1).unitId }, { draftId: 'old' }, { target: 'duty' }, { edit: { ...edit, v: 1 } }]) {
    assert.equal(c.send({ command: 'edit_equipment', payload: { ...payload, ...bad } }), false)
  }
  assert.equal(calls.length, 1)
  assert.equal(c.modeEquipment(old, 'temperature'), true)
  assert.deepEqual(action(), { command: 'edit_equipment', payload })
  c.editEquipment(old, 'duty', '44', true)
  deliver(reply(2, { mode: 'temperature' }))
  assert.equal(calls.length, 2)
  c.editEquipment(old, 'duty', '42')
  c.editEquipment(draft(), 'duty', '42')
  c.switchEquipment(draft(), 'temperature', '°C')
  assert.deepEqual(action().payload.edit, { kind: 'cell', target: 'temperature', edit: { kind: 'switch', unit: '°C' } })
  c.editEquipment(draft(), 'temperature', '400')
  deliver(reply(3, { mode: 'temperature' }))
  assert.equal(calls.length, 3)
  assert.equal(c.current().pending, false)
})

test('Valve inheritance and Flash mode changes stay separate from duty-only Enter', async t => {
  const { c, draft, deliver, action } = await page(t, 'valve-flash')
  c.editEquipment(draft(2), 'pressure', '', true)
  assert.equal(action().payload.unitId, 'valve2')
  assert.equal(action().payload.edit.edit.text, '')
  deliver(reply(2))
  assert.equal(c.modeEquipment(draft(3), 'adiabatic'), true)
  assert.deepEqual(action().payload.edit, { kind: 'mode', mode: 'adiabatic' })
  const flash = (sequence, text) => {
    const message = reply(sequence)
    const d = message.data.value.drafts[3]
    d.dirty = true
    d.equipment.mode = 'adiabatic'
    d.equipment.pressure.text = text
    d.equipment.pressure.dirty = !!text
    d.equipment.pressure.error = text ? null : '请补全数值'
    d.submissionId = text ? 'ok' : null
    deliver(message)
  }
  flash(3, '')
  const apply = intent => c.send({ command: 'apply_draft', payload: { submissionId: 'ok', intent } })
  assert.equal(apply('apply'), false)
  c.editEquipment(draft(3), 'pressure', '2000000', true)
  assert.equal(action().payload.unitId, 'flash_drum3')
  flash(4, '2000000')
  assert.equal(c.current().pending, false)
  assert.equal(apply('dutyEnter'), false)
  assert.equal(apply('apply'), true)
  deliver(reply(5))
  assert.equal(apply('apply'), false)
})

test('multi-field entry preserves order and latest text, Escape only restores its own cell', async t => {
  const { c, calls, draft, deliver, action } = await page(t, 'queue')
  const owner = draft()
  c.editEquipment(owner, 'duty', '1')
  c.editEquipment(owner, 'duty', '10')
  c.editEquipment(owner, 'duty', '100')
  c.editEquipment(owner, 'pressure', '5000')
  c.editEquipment(draft(1), 'duty', '2', true)
  c.restoreEquipment(owner, 'duty')
  assert.equal(c.modeEquipment(owner, 'unspecified'), false)
  assert.equal(c.pendingEquipmentText(c.current(), owner, 'pressure'), '5000')
  assert.equal(c.pendingEquipmentText(c.current(), draft(1), 'pressure'), undefined)
  assert.equal(c.pendingEquipmentText(c.current(), owner, 'duty'), undefined)
  for (const [i, [target, edit, value]] of [
    ['duty', { kind: 'replace', text: '1' }, { duty: '1' }],
    ['duty', { kind: 'replace', text: '100' }, { duty: '100' }],
    ['pressure', { kind: 'replace', text: '5000' }, { duty: '100', pressure: '5000' }],
    ['duty', { kind: 'restore' }, { pressure: '5000' }],
  ].entries()) {
    assert.deepEqual(action(), { command: 'edit_equipment', payload: {
      unitId: owner.unitId, draftId: owner.unitId + '-' + (i + 1), edit: { kind: 'cell', target, edit },
    } })
    deliver(reply(i + 2, value))
  }
  assert.equal(calls.length, 5)
  assert.equal(c.current().pending, false)
})

test('single-duty Enter waits for the fresh review and cannot survive composition or another field', async t => {
  for (const reason of ['confirmed', 'ime', 'pressure']) {
    const { c, calls, draft, deliver, action } = await page(t, 'enter-' + reason)
    c.editEquipment(draft(), 'duty', '-')
    c.editEquipment(draft(), 'duty', '-3.5')
    c.editEquipment(draft(), 'duty', '-3.5', true)
    if (reason === 'ime') c.cancelPendingEnter(draft())
    if (reason === 'pressure') c.editEquipment(draft(), 'pressure', '5000')
    deliver(reply(2, { duty: '-' }))
    assert.equal(action().payload.edit.edit.text, '-3.5')
    deliver(reply(3, { duty: '-3.5' }))
    if (reason === 'confirmed') {
      assert.deepEqual(action(), { command: 'apply_draft', payload: { submissionId: 'submit-3', intent: 'dutyEnter' } })
      deliver(reply(4))
    } else if (reason === 'pressure') {
      assert.equal(action().payload.edit.target, 'pressure')
      deliver(reply(4, { duty: '-3.5', pressure: '5000' }))
    } else {
      assert.equal(calls.length, 3)
    }
    assert.equal(c.current().pending, false)
  }
})

test('unacknowledged text never follows a rejected, moved, replaced or reconfigured unit', async t => {
  for (const reason of ['failed', 'moved', 'replaced', 'duty', 'mode', 'text', 'session']) {
    const { c, calls, draft, deliver } = await page(t, 'expire-' + reason)
    c.editEquipment(draft(), 'duty', '1')
    c.editEquipment(draft(), 'duty', '10', true)
    const r = reply(2, { duty: '1' })
    const s = r.data.value
    if (reason === 'failed') r.outcome = 'rejected'
    if (reason === 'moved') {
      s.graph.streams.push({ id: 'stream' })
      s.graph.units[0].ports[0].streamId = 'stream'
    }
    if (reason === 'duty') s.graph.units[0].heatDutyW = 40_000
    if (reason === 'replaced') s.library.active.caseId = 'other'
    if (reason === 'mode') {
      s.drafts[0].equipment.mode = 'temperature'
      s.drafts[0].canDutyEnter = false
    }
    if (reason === 'text') s.drafts[0].equipment.duty.text = '2'
    if (reason === 'session') r.sessionId = 'new-session'
    deliver(r)
    assert.equal(calls.length, 2)
    assert.match(c.current().error, /复核设备草稿/)
    assert.equal(c.current().pending, false)
  }
})

test('a background delta preserves pending text only while the exact draft remains live', async t => {
  const { c, calls, draft, deliver } = await page(t, 'delta')
  c.editEquipment(draft(), 'duty', '4')
  c.editEquipment(draft(), 'duty', '40', true)
  deliver({ ...reply(2), requestId: null, data: { kind: 'changes', value: [{ kind: 'issue', value: null }] } })
  assert.equal(c.pendingEquipmentText(c.current(), draft(), 'duty'), '40')
  deliver({ ...reply(3), requestId: null })
  assert.equal(c.current().typing, undefined)
  assert.match(c.current().error, /复核草稿/)
  deliver({ ...reply(4, { duty: '4' }), requestId: '2' })
  assert.equal(calls.length, 2)
  assert.equal(c.current().pending, false)
})
