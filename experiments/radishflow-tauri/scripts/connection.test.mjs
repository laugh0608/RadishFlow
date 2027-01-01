import { history, inputs } from './feed-fixture.mjs'
import { waitingForModel } from './model-fixture.mjs'
import assert from 'node:assert/strict'
import test from 'node:test'
import { workbenchStatus } from '../src/workbenchStatus.ts'

function snapshot(sequence, requestId, viewId = '2') {
  return {
    protocolVersion: 1, sessionId: '1', viewId, sequence, requestId, outcome: 'accepted',
    data: { kind: 'snapshot', value: {
      graph: null, drafts: [], controls: { canOpen: true }, package: {},
      result: null, issue: null, close: null,
    } },
  }
}

async function page(t, name) {
  const calls = []
  globalThis.window = Object.assign(new EventTarget(), {
    setTimeout, clearTimeout,
    __TAURI_INTERNALS__: {
      transformCallback: () => 1,
      invoke: async (name, payload) => calls.push({ name, ...payload }),
    },
  })
  t.after(() => { delete globalThis.window })
  const connection = await import('../src/connection.ts?' + name)
  return { connection, calls }
}

test('native ready can arrive before the JS module, and duplicate signals do not reopen', async t => {
  const { connection, calls } = await page(t, 'early')
  window.__RF_PAGE__ = '3'
  connection.connect()
  window.dispatchEvent(new Event('rf-ready'))
  assert.equal(calls.length, 1)
  assert.equal(calls[0].page, '3')
  assert.equal(calls[0].name, 'attach_workbench')
  const { replies } = calls[0]
  replies.onmessage(snapshot(1, '1'))
  assert.equal(calls[1].request.action.command, 'open_sample_copy')
  replies.onmessage(snapshot(2, '2'))
  assert.equal(calls.length, 2)
  assert.equal(connection.current().pending, false)
})

function copySnapshot(sequence, requestId, phase = 'idle') {
  const reply = snapshot(sequence, requestId)
  const value = reply.data.value
  value.controls = {
    phase, mode: 'auto', canOpenSaved: phase === 'idle', copyName: 'sample-123',
    canResume: false, reviewingSaved: false, historyId: 'undo-1',
  }
  value.graph = { documentId: 'doc-pr76-acyclic', revision: 2 }
  value.result = { resultId: 'old' }
  value.package.bound = { packageId: 'synthetic-quaternary-v17' }
  return reply
}

function librarySnapshot(sequence, requestId, loaded, entries = []) {
  const reply = snapshot(sequence, requestId)
  const value = reply.data.value
  Object.assign(value.controls, { phase: 'idle', canOpenSaved: true })
  value.library = { softwareVersion: 'dev', active: null, recovery: null, entries, loaded }
  return reply
}

test('library attachment lists once, reports failure without looping and permits manual retry', async t => {
  const { connection, calls } = await page(t, 'library-retry')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  replies.onmessage(librarySnapshot(1, '1', false))
  assert.deepEqual(calls[1].request.action, { command: 'list_cases' })
  const opening = librarySnapshot(2, '2', false)
  opening.data.value.controls.phase = 'opening'
  replies.onmessage(opening)
  connection.send({ command: 'list_cases' })
  replies.onmessage({ ...librarySnapshot(3, '2', false), outcome: 'rejected',
    diagnostic: { code: 'test.read', message: '无法读取' } })
  assert.match(connection.current().error, /无法读取/)
  replies.onmessage(librarySnapshot(4, null, false))
  assert.equal(calls.length, 2)
  connection.send({ command: 'list_cases' })
  assert.deepEqual(calls[2].request.action, { command: 'list_cases' })
  replies.onmessage(librarySnapshot(5, '3', true))
  assert.equal(calls.length, 3)
  assert.equal(connection.current().error, undefined)
  connection.send({ command: 'open_saved_copy' })
  assert.deepEqual(calls[3].request.action, { command: 'open_saved_copy' })
  replies.onmessage({ ...librarySnapshot(6, '4', true), outcome: 'cancelled' })
  assert.equal(calls.length, 4)
})

test('recovery notices do not trigger another list, block opening or turn committed writes into failures', async t => {
  const { connection, calls } = await page(t, 'library-recovery')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const entry = { authoring: false, caseId: 'case', name: 'C', previewId: 'p', checks: [{ status: 'ok' }] }
  const home = librarySnapshot(1, '1', true, [entry])
  home.data.value.library.recovery = '已隔离 2 项。'
  replies.onmessage(home)
  assert.equal(calls.length, 1)
  assert.equal(connection.current().frame.snapshot.library.recovery, '已隔离 2 项。')
  const open = { command: 'open_case', payload: { caseId: 'case', previewId: 'p' } }
  connection.send(open)
  assert.deepEqual(calls[1].request.action, open)
  const opened = copySnapshot(2, '2')
  opened.sessionId = '3'
  const active = { ...home.data.value.library, entries: [], active: entry, recovery: null }
  opened.data.value.library = active
  Object.assign(opened.data.value.controls, { saveId: 's', dirty: true })
  replies.onmessage(opened)
  assert.equal(connection.current().frame.snapshot.library.recovery, null)
  const save = { command: 'save_copy', payload: { saveId: 's' } }
  connection.send(save)
  assert.deepEqual(calls[2].request.action, save)
  const recovery = '已发布，目录同步失败。'
  const controls = { ...opened.data.value.controls, dirty: false, saveId: null }
  replies.onmessage({ ...opened, sequence: 3, requestId: '3', data: { kind: 'changes', value: [
    { kind: 'library', value: { ...active, recovery } }, { kind: 'controls', value: controls },
  ] } })
  const state = connection.current()
  assert.equal(state.frame.snapshot.library.recovery, recovery)
  assert.equal(state.frame.snapshot.library.active, entry)
  assert.equal(state.frame.snapshot.controls.dirty, false)
  assert.equal(state.error, undefined)
  assert.equal(state.pending, false)
  assert.equal(calls.length, 3)
})

test('case actions bind to the latest preview and closing re-enters the library with a fresh index', async t => {
  const { connection, calls } = await page(t, 'library-identity')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const caseId = 'case-1'
  const entry = { authoring: false, caseId, name: 'C', previewId: 'a', checks: [{ status: 'ok' }] }
  replies.onmessage(librarySnapshot(1, '1', true, [entry]))
  const newEntry = { ...entry, previewId: 'b' }
  const library = librarySnapshot(2, null, true, [newEntry, { ...entry, caseId: 'blocked', previewId: null }])
  replies.onmessage({ ...library, data: { kind: 'changes', value: [
    { kind: 'library', value: library.data.value.library },
  ] } })
  connection.send({ command: 'open_case', payload: { caseId, previewId: 'a' } })
  connection.send({ command: 'open_case', payload: { caseId: 'blocked', previewId: 'b' } })
  connection.send({ command: 'close_case' })
  assert.equal(calls.length, 1)
  const action = { command: 'open_case', payload: { caseId, previewId: 'b' } }
  connection.send(action)
  assert.deepEqual(calls[1].request.action, action)
  const review = reviewSnapshot(3, '2')
  review.data.value.library = { ...library.data.value.library, entries: [], loaded: false, active: newEntry }
  replies.onmessage(review)
  connection.send({ command: 'list_cases' })
  connection.send({ command: 'create_case', payload: { name: 'C2' } })
  assert.equal(calls.length, 2)
  assert.equal(connection.current().frame.snapshot.library.active, newEntry)
  connection.send({ command: 'close_case' })
  assert.deepEqual(calls[2].request.action, { command: 'close_case' })
  const close = { closeId: 'q', waiting: false, canSave: true, returnToLibrary: true }
  replies.onmessage({ ...review, sequence: 4, requestId: '3',
    data: { kind: 'changes', value: [{ kind: 'close', value: close }] } })
  assert.deepEqual(connection.current().frame.snapshot.close, close)
  connection.send({ command: 'resolve_close', payload: { closeId: 'q', choice: 'discard' } })
  replies.onmessage({ ...librarySnapshot(5, '4', false), sessionId: '4' })
  assert.deepEqual(calls[4].request.action, { command: 'list_cases' })
  assert.equal(calls[4].request.sessionId, '4')
  replies.onmessage({ ...librarySnapshot(6, '5', true, [newEntry]), sessionId: '4' })
  const create = { command: 'create_case', payload: { name: 'C2' } }
  connection.send(create)
  assert.deepEqual(calls[5].request.action, create)
  replies.onmessage({ ...librarySnapshot(7, '6', true, [newEntry]), sessionId: '4', outcome: 'rejected' })
  assert.equal(calls.length, 6)
})

test('blank creation and reviewed reopen have no implicit simulation, export, fork or clean writes', async t => {
  const { connection, calls } = await page(t, 'blank')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const source = { caseId: 'm', previewId: 'p' }
  const entry = { ...source, name: '空白', authoring: true, checks: [{ status: 'ok' }], baseVersion: 0, generation: 0 }
  const create = { command: 'create_blank_case', payload: { name: entry.name } }
  const open = { command: 'open_case', payload: source }
  const save = { command: 'save_copy', payload: { saveId: 'write' } }
  const frame = (sequence, reviewingSaved) => {
    const reply = librarySnapshot(sequence, String(calls.length), false)
    reply.sessionId = 'model-' + sequence
    const s = reply.data.value
    s.graph = { documentId: 'm', revision: 0, units: [], streams: [], components: [] }
    Object.assign(s.library, { active: entry, history: null })
    Object.assign(s.controls, waitingForModel(), { reviewingSaved, canSelectPackage: false,
      dirty: false, saveId: null, canOpenSaved: false, canEdit: true, pendingDrafts: 0,
      topology: { editId: 'ports', redoId: null, preview: null },
      layout: { editId: 'edit', placeId: 'place', positions: [], viewport: null, dirty: false, warning: null } })
    replies.onmessage(reply)
    assert.equal(connection.current().frame.snapshot, s)
    return s
  }
  replies.onmessage(librarySnapshot(1, '1', true))
  connection.send({ ...create, payload: { name: '   ' } })
  connection.send(create)
  connection.send(create)
  assert.deepEqual(calls[1].request.action, create)
  assert.match(workbenchStatus(frame(2, false)).status, /^流程待补全/)
  for (const action of [save, create, open, { command: 'select_package' }, { command: 'pause_auto' },
    { command: 'resume_auto' }, { command: 'preview_export', payload: source },
    { command: 'save_version', payload: { saveId: 'write', name: 'V1' } }]) connection.send(action)
  assert.equal(calls.length, 2)
  connection.send({ command: 'close_case' })
  assert.equal(calls[2].request.action.command, 'close_case')
  replies.onmessage(librarySnapshot(3, '3', true, [entry]))
  connection.send(create)
  connection.send({ command: 'preview_fork', payload: source })
  connection.send({ command: 'preview_export', payload: source })
  connection.send({ command: 'open_case', payload: { ...source, previewId: 'old' } })
  assert.equal(calls.length, 3)
  connection.send(open)
  assert.deepEqual(calls[3].request.action, open)
  const s = frame(4, true)
  assert.match(workbenchStatus(s).status, /^查阅中.*待补全/)
  connection.send(save)
  assert.equal(calls.length, 4)
  const dirty = { ...s.controls, dirty: true, saveId: 'write' }
  replies.onmessage({ ...librarySnapshot(5, null, false), sessionId: 'model-4',
    data: { kind: 'changes', value: [{ kind: 'controls', value: dirty }] } })
  connection.send({ command: 'save_copy', payload: { saveId: 'old' } })
  connection.send(save)
  assert.deepEqual(calls[4].request.action, save)
  replies.onmessage({ ...librarySnapshot(6, '5', false), sessionId: 'model-4',
    data: { kind: 'changes', value: [{ kind: 'controls', value: s.controls }] } })
  connection.send(save)
  assert.equal(calls.length, 5)
})

function reviewSnapshot(sequence, requestId) {
  const reply = copySnapshot(sequence, requestId)
  reply.sessionId = '3'
  const value = reply.data.value
  Object.assign(value.controls, {
    copyName: 'sample-456', reviewingSaved: true, mode: 'paused', historyId: null,
  })
  value.package = { bound: null, candidate: null, candidateId: null }
  value.result = null
  value.issue = { code: 'studio.pr76.basis_required', message: '待绑定物性包' }
  return reply
}

test('opening a saved copy sends no path and a cancelled or rejected picker keeps the session', async t => {
  const { connection, calls } = await page(t, 'saved-cancel')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  replies.onmessage(copySnapshot(1, '1'))
  const original = connection.current().frame.snapshot
  const open = { command: 'open_saved_copy' }
  connection.send(open)
  assert.deepEqual(calls[1].request, {
    protocolVersion: 1, viewId: '2', sessionId: '1', requestId: '2', action: open,
  })
  replies.onmessage(copySnapshot(2, '2', 'picking'))
  connection.send(open)
  assert.equal(calls.length, 2)
  replies.onmessage({ ...copySnapshot(3, '2'), outcome: 'cancelled' })
  assert.deepEqual(connection.current().frame.snapshot, original)
  assert.equal(connection.current().error, undefined)
  connection.send(open)
  replies.onmessage(copySnapshot(4, '3', 'opening'))
  replies.onmessage({ ...copySnapshot(5, '3'), outcome: 'rejected',
    diagnostic: { code: 'studio.pr76.sample_access', message: '无法打开保存件。' } })
  assert.equal(connection.current().frame.sessionId, '1')
  assert.deepEqual(connection.current().frame.snapshot, original)
  assert.match(connection.current().error, /studio.pr76.sample_access/)
})

test('a saved copy replaces the same-revision snapshot and waits for explicit resume after reconnect', async t => {
  const { connection, calls } = await page(t, 'saved-success')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  replies.onmessage(copySnapshot(1, '1'))
  connection.send({ command: 'open_saved_copy' })
  replies.onmessage(copySnapshot(2, '2', 'picking'))
  replies.onmessage(copySnapshot(3, '2', 'opening'))
  const opened = reviewSnapshot(4, '2')
  replies.onmessage(opened)
  const saved = connection.current()
  assert.equal(saved.frame.sessionId, '3')
  const { controls, result, package: pkg } = saved.frame.snapshot
  assert.equal(controls.copyName, 'sample-456')
  assert.equal(controls.historyId, null)
  assert.equal(result, null)
  assert.equal(pkg.bound, null)
  assert.equal(saved.pending, false)
  replies.onmessage(copySnapshot(3, '2'))
  replies.onmessage(stale(calls[1].request))
  assert.equal(connection.current(), saved)
  assert.equal(calls.length, 2)

  const next = await page(t, 'saved-reattach')
  window.__RF_PAGE__ = '2'
  next.connection.connect()
  const bound = reviewSnapshot(1, '1')
  bound.viewId = '9'
  bound.data.value.package.bound = { packageId: 'synthetic-quaternary-v17' }
  bound.data.value.controls.canResume = true
  bound.data.value.issue = null
  next.calls[0].replies.onmessage(bound)
  assert.equal(next.calls.length, 1)
  assert.equal(next.connection.current().frame.snapshot.controls.reviewingSaved, true)
  next.connection.send({ command: 'resume_auto' })
  assert.deepEqual(next.calls[1].request, { protocolVersion: 1, viewId: '9',
    sessionId: '3', requestId: '2', action: { command: 'resume_auto' } })
  const started = copySnapshot(2, '2', 'solving')
  started.data.value.controls.copyName = 'sample-456'
  started.data.value.controls.historyId = null
  started.data.value.result = null
  next.calls[0].replies.onmessage({ ...started, sessionId: '3', viewId: '9' })
  assert.equal(next.connection.current().pending, false)
  assert.equal(next.connection.current().frame.snapshot.controls.reviewingSaved, false)
  assert.equal(next.connection.current().frame.snapshot.controls.copyName, 'sample-456')
})

test('package confirmation distinguishes saved review, pause and the initial sample', () => {
  const review = reviewSnapshot(1, '1').data.value
  assert.match(workbenchStatus(review).status, /查阅中.*请选择/)
  review.package.candidate = { packageId: 'synthetic-quaternary-v17' }
  assert.deepEqual(workbenchStatus(review), {
    cancelling: false, confirmation: '确认物性包', status: '查阅中 · 待确认物性包',
  })
  review.package.bound = review.package.candidate
  review.package.candidate = null
  review.issue = null
  review.controls.canResume = true
  assert.match(workbenchStatus(review).status, /查阅中.*恢复自动计算/)
  review.controls.pendingDrafts = 1
  review.controls.canResume = false
  assert.match(workbenchStatus(review).status, /查阅中.*草稿/)
  review.controls.reviewingSaved = false
  assert.equal(workbenchStatus(review).confirmation, '确认物性包')
  review.controls.pendingDrafts = 0
  review.controls.mode = 'review'
  review.package.bound = null
  review.package.candidate = { packageId: 'synthetic-quaternary-v17' }
  assert.equal(workbenchStatus(review).confirmation, '确认并计算')
})

test('a gap hides the frame until a new snapshot from this view arrives', async t => {
  const { connection, calls } = await page(t, 'late')
  connection.connect()
  assert.equal(calls.length, 0)
  window.__RF_PAGE__ = '4'
  window.dispatchEvent(new Event('rf-ready'))
  const { replies } = calls[0]
  replies.onmessage(snapshot(1, '1'))
  replies.onmessage({ ...snapshot(3, '2'), data: { kind: 'changes', value: [] } })
  assert.equal(connection.current().frame, null)
  assert.equal(calls[2].request.action.command, 'get_snapshot')
  const id = calls[2].request.requestId
  replies.onmessage(snapshot(4, id, 'stale'))
  replies.onmessage(snapshot(4, '2'))
  assert.equal(connection.current().frame, null)
  replies.onmessage(snapshot(5, id))
  assert.equal(connection.current().frame.sequence, 5)
  assert.equal(connection.current().pending, false)
  assert.equal(calls.length, 3)
})

function owner(connection, unitId) {
  const draft = connection.current().frame.snapshot.drafts.find(d => d.unitId === unitId)
  assert.ok(draft, 'missing review for ' + unitId)
  return draft
}

async function editor(t, name) {
  const { connection, calls } = await page(t, name)
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  let sequence = 0
  function receipt(text, options = {}) {
    const { enter = true, outcome = 'accepted', requestId = calls.at(-1).request?.requestId ?? '1' } = options
    const reply = snapshot(++sequence, requestId)
    reply.outcome = outcome
    reply.data.value.controls = { canOpen: false, canEdit: true }
    reply.data.value.graph = {
      documentId: 'doc', revision: 1, units: [{ id: 'heater-7', kind: 'heater', ports: [] }],
    }
    const review = requestId === null ? sequence - 1 : sequence
    reply.data.value.drafts = [{
      unitId: 'heater-7', field: 'heaterDuty', draftId: 'draft-' + review, submissionId: 'apply-' + review,
      unit: 'kW', text, canEdit: true, canDutyEnter: enter,
    }]
    replies.onmessage(reply)
  }
  receipt('35')
  return { connection, calls, receipt }
}

test('fast input keeps the latest text and Enter waits for its actual submission ID', async t => {
  const { connection, calls, receipt } = await editor(t, 'fast')
  connection.edit(owner(connection, 'heater-7'), '4')
  connection.edit(owner(connection, 'heater-7'), '40')
  connection.edit(owner(connection, 'heater-7'), '40.0', true)
  assert.equal(calls.length, 2)
  assert.equal(connection.current().typing.text, '40.0')
  receipt('35', { requestId: null })
  assert.equal(calls.length, 2)
  receipt('4')
  assert.deepEqual(calls[2].request.action, {
    command: 'update_draft', payload: { field: 'heaterDuty', draftId: 'draft-3', text: '40.0' },
  })
  receipt('40.0')
  assert.deepEqual(calls[3].request.action, {
    command: 'apply_draft', payload: { intent: 'dutyEnter', submissionId: 'apply-4' },
  })
  receipt('40.0', { enter: false })
  assert.equal(connection.current().pending, false)
  assert.equal(connection.current().typing, undefined)
})

test('a rejection, newer edit, or lost Enter permission stops the earlier submission', async t => {
  for (const mode of ['rejected', 'changed', 'blocked']) {
    const { connection, calls, receipt } = await editor(t, mode)
    connection.edit(owner(connection, 'heater-7'), '40')
    connection.edit(owner(connection, 'heater-7'), '40', true)
    if (mode === 'changed') connection.edit(owner(connection, 'heater-7'), '41')
    receipt('40', { enter: mode !== 'blocked', outcome: mode === 'rejected' ? 'rejected' : 'accepted' })
    if (mode === 'changed') {
      assert.equal(calls.at(-1).request.action.payload.text, '41')
      receipt('41')
    }
    assert.ok(!calls.some(call => call.request?.action.command === 'apply_draft'))
    assert.equal(connection.current().pending, false)
  }
})

function runFrame(sequence, requestId, runId, phase = 'solving') {
  const reply = snapshot(sequence, requestId)
  reply.data.value.controls = { mode: 'auto', runId, phase }
  return reply
}

function stale(request) {
  return {
    protocolVersion: 1, sessionId: request.sessionId, viewId: request.viewId,
    sequence: 0, requestId: request.requestId, outcome: 'rejected', data: null,
    diagnostic: { code: 'studio.workbench.stale', message: 'stale request' },
  }
}

async function running(t, name) {
  const { connection, calls } = await page(t, name)
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  replies.onmessage(runFrame(1, '1', 'A'))
  return { connection, calls, emit: reply => replies.onmessage(reply) }
}

test('a cancellation belongs to one run, including verification, never its replacement', async t => {
  const { connection, calls, emit } = await running(t, 'run')
  const cancelA = { command: 'cancel_run', payload: { runId: 'A' } }
  emit(runFrame(2, null, 'A', 'verifying'))
  connection.send(cancelA)
  assert.deepEqual(calls[1].request.action, cancelA)
  emit(runFrame(3, '2', null, 'draining'))
  emit(runFrame(4, null, 'B'))
  connection.send(cancelA)
  assert.equal(calls.length, 2)
  connection.send({ command: 'cancel_run', payload: { runId: 'B' } })
  assert.equal(calls[2].request.action.payload.runId, 'B')
  emit(runFrame(3, null, 'A'))
  emit(stale(calls[1].request))
  assert.equal(connection.current().frame.snapshot.controls.runId, 'B')
  assert.equal(connection.current().pending, true)
  emit(runFrame(5, '3', null, 'draining'))
  assert.equal(connection.current().pending, false)
})

test('a replacement session retires a pending request and ignores its later rejection', async t => {
  const { connection, calls, emit } = await running(t, 'new-session')
  connection.send({ command: 'get_snapshot' })
  const opening = calls[1].request
  emit({ ...runFrame(2, 'other', 'B'), sessionId: 'new' })
  const state = connection.current()
  assert.equal(state.pending, false)
  emit(stale(opening))
  assert.equal(connection.current(), state)
  assert.equal(state.frame.sessionId, 'new')
  connection.send({ command: 'get_snapshot' })
  emit(stale(calls[2].request))
  assert.equal(connection.current().frame, state.frame)
  assert.match(connection.current().error, /studio.workbench.stale/)
  assert.equal(connection.current().pending, false)
})

test('a failed recovery is explicit and never unmasks the old result', async t => {
  const { connection, calls, emit } = await running(t, 'recovery')
  emit({ ...runFrame(3, null, 'A'), data: { kind: 'changes', value: [] } })
  assert.equal(connection.current().frame, null)
  emit(stale(calls[1].request))
  assert.equal(connection.current().disconnected, true)
  assert.equal(connection.current().frame, null)
})

test('late transport failure after recovery cannot disconnect the new snapshot', async t => {
  const { connection, calls, emit } = await running(t, 'late-invoke')
  const warning = t.mock.method(console, 'warn', () => {})
  const invoke = window.__TAURI_INTERNALS__.invoke
  const delayed = Promise.withResolvers()
  window.__TAURI_INTERNALS__.invoke = () => delayed.promise
  connection.send({ command: 'cancel_run', payload: { runId: 'A' } })
  window.__TAURI_INTERNALS__.invoke = invoke
  emit({ ...runFrame(3, null, 'A'), data: { kind: 'changes', value: [] } })
  assert.equal(calls[1].request.action.command, 'get_snapshot')
  emit(runFrame(4, calls[1].request.requestId, 'B'))
  const restored = connection.current()
  const obsolete = Error('obsolete transport')
  delayed.reject(obsolete)
  await new Promise(resolve => setImmediate(resolve))
  assert.equal(warning.mock.callCount(), 1)
  assert.deepEqual(warning.mock.calls[0].arguments.slice(1), ['2', obsolete])
  assert.equal(connection.current(), restored)
  assert.equal(restored.frame.snapshot.controls.runId, 'B')
  window.__TAURI_INTERNALS__.invoke = async () => { throw Error('current transport') }
  connection.send({ command: 'get_snapshot' })
  await new Promise(resolve => setImmediate(resolve))
  assert.equal(connection.current().disconnected, true)
  assert.match(connection.current().error, /current transport/)
})

test('starting IME composition revokes queued Enter but keeps the latest real draft', async t => {
  const { connection, calls, receipt } = await editor(t, 'ime')
  connection.edit(owner(connection, 'heater-7'), '4')
  connection.edit(owner(connection, 'heater-7'), '40', true)
  connection.cancelPendingEnter(owner(connection, 'heater-7'))
  assert.equal(connection.current().typing.text, '40')
  receipt('4')
  assert.equal(calls[2].request.action.command, 'update_draft')
  assert.equal(calls[2].request.action.payload.text, '40')
  receipt('40')
  assert.equal(calls.length, 3)
  assert.equal(connection.current().pending, false)
  connection.edit(owner(connection, 'heater-7'), '40', true)
  assert.deepEqual(calls[3].request.action, {
    command: 'apply_draft', payload: { intent: 'dutyEnter', submissionId: 'apply-3' },
  })
  receipt('40', { enter: false })
})

test('returning from native close retries a cancelled initial listing exactly once', async t => {
  const { connection, calls } = await page(t, 'library-close')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  replies.onmessage(librarySnapshot(1, '1', false))
  const opening = librarySnapshot(2, '2', false)
  opening.data.value.controls.phase = 'opening'
  replies.onmessage(opening)
  const cancelled = librarySnapshot(3, '2', false)
  cancelled.data.value.close = { closeId: '9', canSave: false, waiting: false }
  replies.onmessage({ ...cancelled, outcome: 'cancelled' })
  assert.equal(calls.length, 2)
  connection.send({ command: 'resolve_close', payload: { closeId: '9', choice: 'return' } })
  replies.onmessage({ ...librarySnapshot(4, '3', false), outcome: 'cancelled' })
  assert.deepEqual(calls[3].request.action, { command: 'list_cases' })
  replies.onmessage(librarySnapshot(5, '4', true))
  assert.equal(calls.length, 4)
})

test('history mutations use live save and snapshot IDs, explicit protection and idle formal inputs', async t => {
  const { connection, calls } = await page(t, 'versions')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  function state(sequence, requestId, controls, candidateId = null) {
    const reply = librarySnapshot(sequence, requestId, true)
    const value = reply.data.value
    value.graph = { documentId: 'doc' }
    Object.assign(value.controls, { saveId: 'save', dirty: false }, controls)
    value.package.candidateId = candidateId
    value.library.active = { authoring: false, differsFromBase: sequence <= 5 }
    value.library.history = { ...history('a', ['a']), current: { ...inputs, heaterDutyW: 42000 } }
    replies.onmessage(reply)
  }
  const save = { command: 'save_version', payload: { saveId: 'save', name: '新版本', note: '工况' } }
  const branch = (choice, snapshotId = 'a', saveId = 'save') => ({
    command: 'continue_version', payload: { saveId, snapshotId, choice },
  })
  state(1, '1', { phase: 'saving' })
  connection.send(save)
  state(2, null, { pendingDrafts: 1 })
  connection.send(save)
  connection.send(branch('keep'))
  state(3, null, {}, 'candidate')
  connection.send(branch('discard'))
  state(4, null, {})
  connection.send(branch('continue'))
  connection.send(branch('keep', 'missing'))
  connection.send(branch('keep', 'a', 'stale'))
  connection.send({ ...save, payload: { ...save.payload, saveId: 'stale' } })
  assert.equal(calls.length, 1)
  connection.send(save)
  connection.send(branch('keep'))
  assert.equal(calls.length, 2)
  assert.deepEqual(calls[1].request.action, save)
  state(5, '2', {})
  connection.send(branch('keep'))
  assert.deepEqual(calls[2].request.action, branch('keep'))
  state(6, '3', { dirty: true })
  connection.send(branch('continue'))
  connection.send(branch('discard'))
  assert.deepEqual(calls[3].request.action, branch('discard'))
  state(7, '4', {})
  connection.send(branch('discard'))
  connection.send(branch('continue'))
  assert.deepEqual(calls[4].request.action, branch('continue'))
  state(8, '5', {})
  assert.equal(calls.length, 5)
})

test('forking needs a live case review and sends only the chosen snapshot, name and matching grant', async t => {
  const { connection, calls } = await page(t, 'library-fork')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const source = { caseId: 'case', previewId: 'review' }
  const entry = { authoring: false, ...source, name: 'C', checks: [{ status: 'ok' }] }
  const fork = { ...source, forkId: 'f1', history: history('v2', ['v0', 'v1', 'v2']) }
  const preview = { command: 'preview_fork', payload: source }
  const confirm = { command: 'fork_case', payload: { forkId: 'f1', snapshotId: 'v1', name: 'C_Copy' } }
  replies.onmessage(librarySnapshot(1, '1', true, [entry]))
  connection.send(confirm)
  connection.send({ command: 'preview_fork', payload: { ...source, previewId: 'stale' } })
  assert.equal(calls.length, 1)
  connection.send(preview)
  assert.deepEqual(calls[1].request.action, preview)
  const loading = librarySnapshot(2, '2', true, [entry])
  loading.data.value.controls.phase = 'opening'
  replies.onmessage(loading)
  connection.send(preview)
  assert.equal(calls.length, 2)
  const reviewed = librarySnapshot(3, '2', true, [entry])
  reviewed.data.value.library.fork = fork
  replies.onmessage(reviewed)
  for (const change of [{ forkId: 'stale' }, { snapshotId: 'foreign' }, { name: ' c ' }, { name: 'C/Copy' }]) {
    connection.send({ command: 'fork_case', payload: { ...confirm.payload, ...change } })
  }
  assert.equal(calls.length, 2)
  connection.send(confirm)
  connection.send(confirm)
  assert.equal(calls.length, 3)
  assert.deepEqual(calls[2].request.action, confirm)
  const failure = librarySnapshot(4, '3', true, [entry])
  failure.data.value.library.fork = fork
  replies.onmessage({ ...failure, outcome: 'rejected', diagnostic: { code: 'test.busy', message: '请重试' } })
  assert.match(connection.current().error, /请重试/)
  connection.send(confirm)
  assert.deepEqual(calls[3].request.action, confirm)
  const opened = copySnapshot(5, '4')
  opened.sessionId = 'independent'
  opened.data.value.library = { ...reviewed.data.value.library, active: { authoring: false, caseId: 'copy' }, fork: null }
  replies.onmessage(opened)
  assert.equal(connection.current().frame.snapshot.library.active.caseId, 'copy')
  assert.equal(connection.current().error, undefined)
  connection.send(preview)
  connection.send(confirm)
  assert.equal(calls.length, 4)
})

test('single-version export binds the review, picker and one explicit confirmation to separate host grants', async t => {
  const { connection, calls } = await page(t, 'export')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const source = { caseId: 'c', previewId: 'review' }
  const entry = { authoring: false, ...source, checks: [{ status: 'ok' }] }
  const preview = { kind: 'preview', exportId: 'e', caseId: 'c',
    history: history('v1', ['v0', 'v1']) }
  const report = {
    source: { mode: 'hidden' }, inputs, checks: [{ status: 'ok' }],
    compatible: true, fileSha256: 'a'.repeat(64), projectSha256: 'b'.repeat(64), exportedWithVersion: 'dev',
  }
  const destination = { kind: 'destination', number: 1, confirmationId: 'one', fileName: 'C.rfcase.json', overwrite: true, report }
  let sequence = 0
  function host(delivery, phase = 'idle') {
    const reply = librarySnapshot(++sequence, String(calls.length), true, [entry])
    reply.data.value.library.delivery = delivery
    reply.data.value.controls.phase = phase
    calls[0].replies.onmessage(reply)
  }
  const start = { command: 'preview_export', payload: source }
  const choose = { command: 'choose_export', payload: { exportId: 'e', snapshotId: 'v1', disclose: false } }
  const confirm = { command: 'confirm_export', payload: { confirmationId: 'one' } }
  const dismiss = { command: 'dismiss_delivery' }
  host(null)
  connection.send({ ...start, payload: { ...source, previewId: 'stale' } })
  connection.send({ ...start, payload: { ...source, path: 'x' } })
  connection.send(choose)
  connection.send(confirm)
  connection.send(dismiss)
  connection.send(start)
  assert.equal(calls.length, 2)
  assert.deepEqual(calls[1].request.action, start)
  host(preview)
  for (const change of [{ exportId: 'stale' }, { snapshotId: 'foreign' }, { disclose: 1 },
    { disclose: undefined }, { path: 'x' }, { source }, { writtenWithVersion: 'dev' }]) {
    connection.send({ ...choose, payload: { ...choose.payload, ...change } })
  }
  connection.send({ command: 'list_cases' })
  connection.send({ command: 'open_case', payload: source })
  connection.send(confirm)
  connection.send({ ...choose, payload: { ...choose.payload, disclose: true } })
  connection.send(choose)
  assert.equal(calls.length, 3)
  assert.equal(calls[2].request.action.payload.disclose, true)
  host(preview, 'picking')
  connection.send(choose)
  assert.equal(calls.length, 3)
  host(preview) // Cancel the native picker and choose again with the source hidden.
  connection.send(choose)
  assert.deepEqual(calls[3].request.action, choose)
  host(destination)
  connection.send(choose)
  connection.send({ ...confirm, payload: { confirmationId: 'stale' } })
  connection.send({ ...confirm, payload: { ...confirm.payload, overwrite: true } })
  connection.send(confirm)
  connection.send(confirm)
  assert.equal(calls.length, 5)
  assert.deepEqual(calls[4].request.action, confirm)
  host({ kind: 'exported', fileName: destination.fileName, warning: '请核对' })
  connection.send(confirm)
  connection.send(dismiss)
  assert.deepEqual(calls[5].request.action, dismiss)
  host(null)
  connection.send(confirm)
  assert.equal(calls.length, 6)
})

test('standalone preflight permits an empty library, cancellation and blocked reports without a write action', async t => {
  const { connection, calls } = await page(t, 'inspection')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const inspect = { command: 'inspect_delivery' }
  replies.onmessage(librarySnapshot(1, '1', true))
  connection.send({ ...inspect, payload: { path: 'x' } })
  connection.send(inspect)
  connection.send(inspect)
  assert.equal(calls.length, 2)
  assert.deepEqual(calls[1].request.action, inspect)
  replies.onmessage({ ...librarySnapshot(2, '2', true), outcome: 'cancelled' })
  connection.send(inspect)
  const done = librarySnapshot(3, '3', true)
  done.data.value.library.delivery = { kind: 'inspection', import: null, report: {
    source: { mode: 'direct', caseId: 'c', caseName: 'C', number: 0, snapshotId: 'v0' },
    inputs: null, compatible: false, checks: [{ status: 'blocked' }, { status: 'unknown' }],
    fileSha256: 'a'.repeat(64), projectSha256: 'b'.repeat(64), exportedWithVersion: 'dev',
  } }
  replies.onmessage(done)
  assert.equal(connection.current().frame.snapshot.library.delivery.report.compatible, false)
  connection.send(inspect)
  connection.send({ command: 'create_case', payload: { name: 'C_Copy' } })
  connection.send({ command: 'confirm_export', payload: { confirmationId: 'one' } })
  connection.send({ command: 'dismiss_delivery' })
  assert.equal(calls.length, 4)
  assert.deepEqual(calls[3].request.action, { command: 'dismiss_delivery' })
  replies.onmessage(librarySnapshot(4, '4', true))
})

test('a hidden import consumes separate grants, cancellation writes nothing and a missing receipt never retries', async t => {
  const { connection, calls } = await page(t, 'import')
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  const report = {
    source: { mode: 'hidden' }, compatible: true, inputs, checks: [{ status: 'notice' }],
    fileSha256: 'a'.repeat(64), projectSha256: 'b'.repeat(64), exportedWithVersion: 'dev',
  }
  const inspection = { kind: 'inspection', report, import: { inspectionId: 'i', suggestedName: '外部副本', existing: [] } }
  const prepare = { command: 'prepare_import', payload: { inspectionId: 'i', name: '试验 B', another: false } }
  const confirm = { command: 'confirm_import', payload: { confirmationId: 'new' } }
  const inspect = { command: 'inspect_import' }
  const dismiss = { command: 'dismiss_delivery' }
  const review = { kind: 'import_confirmation', confirmationId: 'old', report, name: '试验 B', another: false }
  function home(delivery) {
    const reply = librarySnapshot(calls.length, String(calls.length), true)
    reply.data.value.library.delivery = delivery
    replies.onmessage(reply)
  }
  home(null)
  connection.send(inspect)
  home(inspection)
  connection.send(confirm)
  connection.send({ ...prepare, payload: { ...prepare.payload, another: true } })
  connection.send(prepare)
  connection.send(prepare)
  assert.equal(calls.length, 3)
  assert.deepEqual(calls[2].request.action, prepare)
  home(review)
  connection.send(dismiss)
  home(null)
  const stale = { ...confirm, payload: { confirmationId: 'old' } }
  connection.send(stale)
  connection.send(inspect)
  home({ ...inspection, import: { ...inspection.import, inspectionId: 'second' } })
  connection.send(prepare)
  const next = { ...prepare, payload: { ...prepare.payload, inspectionId: 'second' } }
  connection.send(next)
  home({ ...review, confirmationId: 'new' })
  connection.send(stale)
  connection.send(confirm)
  connection.send(confirm)
  assert.deepEqual(calls.slice(1).map(call => call.request.action), [inspect, prepare, dismiss, inspect, next, confirm])

  // The commit succeeded but its acknowledgement was lost. Resynchronize the
  // library and let the user choose the published case with a new local grant.
  replies.onmessage({ ...librarySnapshot(9, null, true), data: { kind: 'changes', value: [] } })
  assert.deepEqual(calls[7].request.action, { command: 'get_snapshot' })
  const entry = { authoring: false, name: '试验 B', caseId: 'local', previewId: 'p', checks: [{ status: 'ok' }], externalOrigin: {
    fileSha256: report.fileSha256, projectSha256: report.projectSha256, manifestSha256: 'c'.repeat(64),
    exportedWithVersion: 'dev', writtenWithVersion: null, caseSoftwareVersion: null, snapshotSoftwareVersion: null,
    source: { mode: 'hidden' },
  } }
  replies.onmessage(librarySnapshot(10, '8', true, [entry]))
  connection.send(confirm)
  assert.equal(calls.length, 8)
  const open = { command: 'open_case', payload: { caseId: 'local', previewId: 'p' } }
  connection.send(open)
  assert.deepEqual(calls[8].request.action, open)
  const opened = librarySnapshot(11, '9', true)
  opened.sessionId = 'new-case'
  const value = opened.data.value
  value.library.active = entry
  value.graph = { documentId: 'doc-pr76-acyclic' }
  Object.assign(value.controls, { reviewingSaved: true, mode: 'paused' })
  replies.onmessage(opened)
  const current = connection.current().frame.snapshot
  assert.deepEqual(current.library.active.externalOrigin.source, { mode: 'hidden' })
  assert.match(workbenchStatus(current).status, /查阅中.*物性包/)
  assert.equal(current.result, null)
  connection.send(confirm)
  assert.equal(calls.length, 9)
})

function feedFrame(sequence, requestId, options = {}) {
  const reply = librarySnapshot(sequence, requestId, true)
  const view = reply.data.value
  view.controls.canEdit = true
  const cell = (text, unit) => ({ text, unit, units: [unit], applied: text, dirty: false, error: null })
  const feed = {
    unitId: 'u-feed', streamId: 's-feed', total: 1, normalized: true, canRevertPaste: false,
    temperature: cell('330', 'K'), pressure: cell('5', 'MPa'), flow: cell('10', 'mol/s'),
    fractions: ['a', 'b'].map(componentId => ({ ...cell('50', 'mol%'), componentId })),
    ...options,
  }
  const { unitId, streamId } = feed
  view.graph = {
    documentId: 'doc', revision: 1, components: [{ id: 'b' }, { id: 'a' }], streams: [{ id: streamId }],
    units: [{ id: unitId, kind: 'feed', ports: [{ kind: 'material', direction: 'outlet', streamId }] }],
  }
  view.drafts = [{ unitId, field: 'feedTemperature', draftId: 'd' + sequence, canEdit: true, feed }]
  return reply
}

test('rapid cross-field edits, Esc and unit switches use fresh reviews and never resubmit a group', async t => {
  const { connection: c, calls } = await page(t, 'feed-queue')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  host.onmessage(feedFrame(1, '1'))
  const pressure = { kind: 'pressure' }
  const a = { kind: 'fraction', componentId: 'a' }
  const b = { kind: 'fraction', componentId: 'b' }
  c.editFeed(owner(c, 'u-feed'), pressure, '4.8')
  c.editFeed(owner(c, 'u-feed'), a, '2')
  c.editFeed(owner(c, 'u-feed'), a, '23')
  c.editFeed(owner(c, 'u-feed'), b, '77')
  c.restoreFeed(owner(c, 'u-feed'), pressure)
  c.switchFeed(owner(c, 'u-feed'), a, 'mol/mol')
  c.send({ command: 'apply_draft', payload: { submissionId: 'previous', intent: 'apply' } })
  assert.equal(calls.length, 2)
  const update = feedFrame(2, null)
  update.data.value.drafts[0].draftId = 'd1'
  host.onmessage(update)
  assert.equal(c.pendingFeedText(c.current(), owner(c, 'u-feed'), b), '77')
  assert.equal(c.pendingFeedText(c.current(), owner(c, 'u-feed'), a), undefined)
  assert.equal(calls.length, 2)
  for (const [i, [target, edit]] of [
    [pressure, { kind: 'replace', text: '4.8' }], [a, { kind: 'replace', text: '23' }],
    [b, { kind: 'replace', text: '77' }], [pressure, { kind: 'restore' }], [a, { kind: 'switch', unit: 'mol/mol' }],
  ].entries()) {
    const request = calls[i + 1].request
    assert.deepEqual(request.action, { command: 'edit_feed', payload: {
      unitId: 'u-feed', draftId: 'd' + (i ? i + 2 : 1), target, edit,
    } })
    host.onmessage(feedFrame(i + 3, request.requestId))
  }
  assert.equal(c.current().pending, false)
  assert.equal(c.current().typing, undefined)
  assert.equal(calls.length, 6)
})

test('a rejected review, a changed outlet or a new session never inherits pending feed edits', async t => {
  for (const scenario of ['rejected', 'moved', 'new']) {
    const { connection: c, calls } = await page(t, 'feed-' + scenario)
    window.__RF_PAGE__ = '1'
    c.connect()
    const host = calls[0].replies
    host.onmessage(feedFrame(1, '1'))
    c.editFeed(owner(c, 'u-feed'), { kind: 'flow' }, '11')
    c.editFeed(owner(c, 'u-feed'), { kind: 'pressure' }, '4')
    const reply = feedFrame(2, '2', scenario === 'moved' ? { streamId: 'other' } : {})
    if (scenario === 'new') reply.sessionId = 'other'
    if (scenario === 'rejected') reply.outcome = 'rejected'
    host.onmessage(reply)
    assert.equal(calls.length, 2)
    assert.equal(c.current().typing, undefined)
    assert.match(c.current().error, /未发送/)
  }
})

test('a duplicate composition row invalidates the snapshot and prevents replay', async t => {
  const { connection: c, calls } = await page(t, 'feed-recovery')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  host.onmessage(feedFrame(1, '1'))
  c.editFeed(owner(c, 'u-feed'), { kind: 'temperature' }, '330.5')
  c.editFeed(owner(c, 'u-feed'), { kind: 'flow' }, '12')
  const bad = feedFrame(2, '2')
  const rows = bad.data.value.drafts[0].feed.fractions
  rows[1].componentId = rows[0].componentId
  host.onmessage(bad)
  assert.equal(calls[2].request.action.command, 'get_snapshot')
  host.onmessage(feedFrame(3, calls[2].request.requestId))
  assert.equal(c.current().pending, false)
  assert.equal(calls.length, 3)
})

test('paste uses one reviewed request, never joins the single-field queue or follows a replacement draft', async t => {
  const { connection: c, calls } = await page(t, 'paste-feed')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  const current = () => c.current().frame.snapshot.drafts[0]
  host.onmessage(feedFrame(1, '1'))
  const original = current()
  const edit = { kind: 'preview', anchor: 'a', componentIds: ['a', 'b'], sourceUnit: 'mol%', text: '40\t60' }
  c.editFeed(owner(c, 'u-feed'), { kind: 'flow' }, '12')
  assert.equal(c.pasteFeed('d1', original.feed, edit), false)
  host.onmessage(feedFrame(2, '2'))
  assert.equal(calls.length, 2)
  assert.equal(c.pasteFeed('d1', original.feed, edit), false)
  assert.equal(c.pasteFeed('d2', current().feed, edit), true)
  assert.deepEqual(calls[2].request.action, {
    command: 'paste_feed', payload: { draftId: 'd2', unitId: 'u-feed', streamId: 's-feed', edit },
  })
  c.editFeed(owner(c, 'u-feed'), { kind: 'flow' }, '13')
  assert.equal(c.current().typing, undefined)
  const cells = ['a', 'b'].map((componentId, i) => ({
    componentId, sourceRow: 1, sourceColumn: i + 1, text: ['40', '60'][i], error: null,
  }))
  const paste = { previewId: 'one', sourceUnit: 'mol%', valid: true, rows: [{ cells, total: 1, normalized: true }] }
  const reply = feedFrame(3, '3', { paste })
  reply.data.value.drafts[0].draftId = 'd2'
  host.onmessage(reply)
  const accept = { kind: 'accept', previewId: 'one', index: 0 }
  assert.equal(c.pasteFeed('d2', current().feed, { ...accept, index: 1 }), false)
  assert.equal(c.pasteFeed('d2', current().feed, { ...accept, previewId: 'other' }), false)
  assert.equal(c.pasteFeed('d2', current().feed, accept), true)
  assert.equal(c.pasteFeed('d2', current().feed, accept), false)
  assert.equal(calls.length, 4)
  assert.deepEqual(calls[3].request.action.payload.edit, accept)
  host.onmessage(feedFrame(4, '4', { canRevertPaste: true }))
  host.onmessage(reply)
  assert.equal(current().feed.paste, undefined)
  assert.equal(c.pasteFeed('d4', current().feed, { kind: 'revert' }), true)
  host.onmessage(feedFrame(5, '5'))
  assert.equal(calls.length, 5)
})

function twoFeeds(sequence, requestId) {
  const reply = feedFrame(sequence, requestId)
  const second = feedFrame(sequence, requestId, { unitId: 'feed-2', streamId: 'inlet-2' }).data.value
  const { drafts, graph } = reply.data.value
  graph.units.push(...second.graph.units)
  graph.streams.push(...second.graph.streams)
  drafts.push({ ...second.drafts[0], draftId: 'second-' + sequence })
  if (sequence % 2 === 0) drafts.reverse()
  return reply
}

test('two feeds isolate identical cells, Esc, switches and paste across review reordering', async t => {
  const { connection: c, calls } = await page(t, 'two-feeds')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  host.onmessage(twoFeeds(1, '1'))
  const first = owner(c, 'u-feed')
  const second = owner(c, 'feed-2')
  const a = { kind: 'fraction', componentId: 'a' }
  const pressure = { kind: 'pressure' }
  c.editFeed(second, a, '33')
  c.editFeed(first, a, '76')
  c.restoreFeed(first, a)
  c.switchFeed(first, a, 'mol/mol')
  c.restoreFeed(second, pressure)
  c.switchFeed(second, pressure, 'Pa')
  assert.equal(c.pendingFeedText(c.current(), first, a), undefined)
  assert.equal(c.pendingFeedText(c.current(), second, a), '33')
  assert.equal(c.pendingInput(c.current(), first), undefined)
  assert.equal(calls.length, 2)
  for (const [i, [target, edit]] of [
    [a, { kind: 'replace', text: '33' }], [pressure, { kind: 'restore' }],
    [pressure, { kind: 'switch', unit: 'Pa' }],
  ].entries()) {
    const request = calls[i + 1].request
    assert.deepEqual(request.action, { command: 'edit_feed', payload: {
      unitId: 'feed-2', draftId: 'second-' + (i + 1), target, edit,
    } })
    host.onmessage(twoFeeds(i + 2, request.requestId))
  }
  c.editFeed(second, a, 'stale')
  assert.equal(calls.length, 4)
  assert.equal(c.current().typing, undefined)
  const current = owner(c, 'feed-2')
  const edit = { kind: 'preview', anchor: 'a', componentIds: ['a', 'b'], sourceUnit: 'mol%', text: '25\t75' }
  assert.equal(c.pasteFeed(owner(c, 'u-feed').draftId, current.feed, edit), false)
  assert.equal(c.pasteFeed(current.draftId, current.feed, edit), true)
  assert.deepEqual(calls[4].request.action.payload, {
    draftId: 'second-4', unitId: 'feed-2', streamId: 'inlet-2', edit,
  })
  host.onmessage(twoFeeds(5, calls[4].request.requestId))
})

function twoHeaters(sequence, requestId, text = '40') {
  const reply = snapshot(sequence, requestId)
  const view = reply.data.value
  view.controls = { canEdit: true }
  const units = ['unit-A', 'unit-B'].map(id => ({
    id, kind: 'heater', ports: [{ kind: 'material', direction: 'outlet', streamId: 'out-' + id }],
  }))
  view.graph = { documentId: 'doc', revision: 1, units, streams: units.map(unit => ({ id: 'out-' + unit.id })) }
  view.drafts = units.map(({ id }, i) => ({
    unitId: id, field: 'heaterDuty', unit: 'kW', text: i ? text : '40', canEdit: true,
    canDutyEnter: true, draftId: id + '-' + sequence, submissionId: 'submit-' + id + '-' + sequence,
  }))
  if (sequence % 2 === 0) view.drafts.reverse()
  return reply
}

test('two heater reviews isolate pending text, IME, Enter, units and outdated tokens', async t => {
  const { connection: c, calls } = await page(t, 'two-heaters')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  host.onmessage(twoHeaters(1, '1'))
  const a = owner(c, 'unit-A')
  const b = owner(c, 'unit-B')
  c.edit(b, '4')
  c.edit(b, '40', true)
  c.edit(a, '41')
  c.cancelPendingEnter(a)
  assert.equal(c.pendingInput(c.current(), b).text, '40')
  assert.equal(c.pendingInput(c.current(), a), undefined)
  assert.equal(calls[1].request.action.payload.draftId, 'unit-B-1')
  host.onmessage(twoHeaters(2, '2', '4'))
  assert.deepEqual(calls[2].request.action.payload, { field: 'heaterDuty', draftId: 'unit-B-2', text: '40' })
  host.onmessage(twoHeaters(3, '3'))
  assert.deepEqual(calls[3].request.action, {
    command: 'apply_draft', payload: { submissionId: 'submit-unit-B-3', intent: 'dutyEnter' },
  })
  host.onmessage(twoHeaters(4, '4'))
  c.edit(b, 'stale')
  c.send({ command: 'switch_unit', payload: { draftId: b.draftId, unit: 'W' } })
  c.send({ command: 'discard_draft', payload: { draftId: a.draftId } })
  c.send({ command: 'apply_draft', payload: { submissionId: b.submissionId, intent: 'apply' } })
  assert.equal(calls.length, 4)
  c.send({ command: 'switch_unit', payload: { draftId: owner(c, 'unit-B').draftId, unit: 'W' } })
  assert.deepEqual(calls[4].request.action.payload, { draftId: 'unit-B-4', unit: 'W' })
  host.onmessage(twoHeaters(5, '5'))
})

test('a later receipt cannot revive a queue after its owner, outlet or project was invalidated', async t => {
  for (const scenario of ['owner', 'locked', 'review', 'outlet', 'document', 'revision', 'session']) {
    const { connection: c, calls } = await page(t, 'invalid-' + scenario)
    window.__RF_PAGE__ = '1'
    c.connect()
    const host = calls[0].replies
    host.onmessage(twoHeaters(1, '1'))
    const b = owner(c, 'unit-B')
    c.edit(b, '4')
    c.edit(b, '40', true)
    const reply = twoHeaters(2, null)
    const { graph, drafts } = reply.data.value
    if (scenario !== 'review') drafts.find(d => d.unitId === b.unitId).draftId = b.draftId
    if (scenario === 'owner') drafts.splice(drafts.findIndex(d => d.unitId === b.unitId), 1)
    if (scenario === 'locked') drafts.find(d => d.unitId === b.unitId).canEdit = false
    if (scenario === 'outlet') {
      graph.units.find(u => u.id === b.unitId).ports[0].streamId = 'changed'
      graph.streams.push({ id: 'changed' })
    }
    if (scenario === 'document') graph.documentId = 'other'
    if (scenario === 'revision') graph.revision++
    if (scenario === 'session') reply.sessionId = 'new'
    host.onmessage(reply)
    assert.equal(c.current().typing, undefined, scenario)
    host.onmessage(scenario === 'session' ? stale(calls[1].request) : twoHeaters(3, '2', '4'))
    assert.equal(c.current().pending, false, scenario)
    assert.equal(calls.length, 2, scenario)
  }
})

test('a disconnected view never advances the queue or supplies input to its replacement page', async t => {
  const { connection: c, calls } = await page(t, 'disconnected-editor')
  window.__RF_PAGE__ = '1'
  c.connect()
  const host = calls[0].replies
  host.onmessage(twoFeeds(1, '1'))
  const draft = owner(c, 'feed-2')
  const failure = Promise.withResolvers()
  window.__TAURI_INTERNALS__.invoke = () => failure.promise
  c.editFeed(draft, { kind: 'pressure' }, '3')
  c.editFeed(draft, { kind: 'flow' }, '2')
  failure.reject(Error('transport'))
  await new Promise(resolve => setImmediate(resolve))
  assert.equal(c.current().disconnected, true)
  assert.equal(c.current().typing, undefined)
  const next = await page(t, 'reconnected-editor')
  window.__RF_PAGE__ = '2'
  next.connection.connect()
  next.calls[0].replies.onmessage({ ...twoFeeds(1, '1'), viewId: 'new-view' })
  host.onmessage(twoFeeds(2, '2'))
  next.connection.editFeed(draft, { kind: 'pressure' }, '3')
  assert.equal(c.current().frame, null)
  assert.equal(next.calls.length, 1)
  assert.equal(next.connection.current().typing, undefined)
})

async function canvasPage(t, name) {
  const { connection, calls } = await page(t, name)
  window.__RF_PAGE__ = '1'
  connection.connect()
  const { replies } = calls[0]
  let sequence = 0
  function receipt(patch = {}, overrides = {}, snapshot = {}, controls = {}) {
    const reply = librarySnapshot(++sequence, String(calls.length), false)
    const s = reply.data.value
    s.graph = { documentId: 'a', revision: 1, units: [{ id: 'u1', kind: 'heater', ports: [] }], streams: [], components: [] }
    s.library.active = { caseId: 'case-a', authoring: true }
    const layout = {
      editId: 'e' + sequence, placeId: 'p' + sequence, viewport: null, dirty: false, warning: null,
      positions: [{ unitId: 'u1', x: 5, y: 8 }], ...patch,
    }
    Object.assign(s.controls, waitingForModel(), { canEdit: true, canSelectPackage: false, pendingDrafts: 0,
      dirty: false, saveId: layout.dirty ? 'save-' + sequence : null, layout,
      topology: { editId: layout.placeId ? 't' + sequence : null, redoId: null, preview: null }, ...controls })
    Object.assign(s, snapshot)
    replies.onmessage({ ...reply, ...overrides })
    assert.equal(connection.current().frame?.snapshot, s)
  }
  receipt()
  return { connection, calls, receipt }
}

const viewport = (x, editId = 'e1') => ({ command: 'set_viewport', payload: { editId, viewport: { x, y: 0, zoom: 1 } } })
const moveUnit = { command: 'move_unit', payload: { editId: 'e1', unitId: 'u1', x: 1, y: 2 } }

test('canvas grants cover a specific edit, a real unit and finite world coordinates', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-grants')
  const place = { command: 'place_unit', payload: { kind: 'flash_drum', placeId: 'p1', x: 5, y: 8 } }
  for (const [action, patch] of [
    [place, { placeId: 'old' }], [place, { kind: 'pump' }], [place, { y: NaN }],
    [moveUnit, { editId: 'old' }], [moveUnit, { x: 1_000_001 }], [moveUnit, { unitId: 'u2' }],
    [viewport(3), { viewport: { x: 0, y: 0, zoom: 5 } }],
  ]) assert.equal(connection.send({ ...action, payload: { ...action.payload, ...patch } }), false)
  assert.equal(calls.length, 1)
  assert.equal(connection.send(place), true)
  assert.equal(connection.send(place), false)
  assert.deepEqual(calls[1].request.action, place)
  receipt({ dirty: true })
  assert.equal(connection.send(place), false)
  assert.equal(connection.send(moveUnit), false)
  assert.equal(connection.send(viewport(3)), false)
  assert.equal(connection.send({ command: 'save_copy', payload: { saveId: 'old' } }), false)
  connection.requestSave()
  assert.deepEqual(calls[2].request.action, { command: 'save_copy', payload: { saveId: 'save-2' } })
  receipt()
})

test('wheel bursts coalesce across a pending drag, then save with the acknowledged tokens', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-save')
  assert.equal(connection.send(moveUnit), true)
  assert.equal(connection.send(viewport(10)), true)
  assert.equal(connection.send(viewport(20)), true)
  assert.equal(connection.current().queuedView, true)
  connection.requestSave()
  assert.equal(connection.send(viewport(30)), false)
  assert.equal(calls.length, 2)
  receipt({ dirty: true })
  assert.deepEqual(calls[2].request.action, viewport(20, 'e2'))
  receipt({ dirty: true, viewport: viewport(20).payload.viewport })
  assert.deepEqual(calls[3].request.action, { command: 'save_copy', payload: { saveId: 'save-3' } })
  receipt()
  assert.equal(connection.current().queuedView, false)
  assert.equal(connection.current().pending, false)
})

test('the last unsent viewport is acknowledged before returning to the library', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-close')
  connection.send(viewport(1))
  connection.send(viewport(2))
  assert.equal(calls.length, 1)
  assert.equal(connection.send({ command: 'close_case' }), true)
  assert.deepEqual(calls[1].request.action, viewport(2))
  receipt({ dirty: true })
  assert.deepEqual(calls[2].request.action, { command: 'close_case' })
  receipt()
})

test('rejected or replaced canvas reviews cannot save or close a newer case', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-stale')
  connection.send(viewport(1))
  connection.requestSave()
  receipt({ dirty: true }, { outcome: 'rejected', diagnostic: { code: 'stale', message: '请重试' } })
  assert.equal(connection.current().queuedView, false)
  assert.match(connection.current().error, /请重试/)
  assert.equal(calls.length, 2)
  connection.send(viewport(2, 'e2'))
  connection.send({ command: 'close_case' })
  receipt({ dirty: true }, { sessionId: 'replacement' })
  assert.equal(connection.current().queuedView, false)
  assert.equal(calls.length, 3)
})

test('a quiet wheel burst sends only the last camera and drops a superseded edit grant', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-wheel')
  const timers = new Map()
  window.setTimeout = (callback, delay) => {
    timers.set(callback, delay)
    return callback
  }
  window.clearTimeout = timer => timers.delete(timer)
  for (let x = 1; x <= 20; x++) assert.equal(connection.send(viewport(x)), true)
  assert.equal(calls.length, 1)
  assert.equal(timers.size, 1)
  const [timeout, duration] = [...timers][0]
  assert.ok(duration > 0)
  timers.delete(timeout)
  timeout()
  assert.deepEqual(calls[1].request.action, viewport(20))
  receipt({ dirty: true })
  assert.equal(connection.retainsPreview('p1'), true)
  assert.equal(connection.retainsPreview('other-grant'), false)
  assert.equal(connection.current().queuedView, false)
  assert.equal(timers.size, 0)
  connection.send(viewport(30, 'e2'))
  receipt({ dirty: true }, { requestId: null })
  assert.equal(connection.retainsPreview('p1'), false)
  assert.equal(connection.retainsPreview('p2'), false)
  assert.equal(connection.current().queuedView, false)
  assert.equal(timers.size, 0)
  assert.equal(calls.length, 2)
})

test('native close during a wheel burst requires returning to the same review or explicit discard', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-quit')
  const choice = choice => ({ command: 'resolve_close', payload: { closeId: 'c', choice } })
  function close() {
    receipt({ editId: null, placeId: null }, { requestId: null }, {
      close: { closeId: 'c', canSave: true, waiting: false },
    })
  }
  connection.send(viewport(45))
  close()
  assert.equal(connection.current().queuedView, true)
  assert.equal(connection.send(choice('save')), false)
  assert.equal(connection.send(choice('return')), true)
  assert.deepEqual(calls[1].request.action, choice('return'))
  receipt({}, { outcome: 'cancelled' })
  assert.deepEqual(calls[2].request.action, viewport(45, 'e3'))
  receipt({ dirty: true })
  assert.equal(connection.current().queuedView, false)
  connection.send(viewport(55, 'e4'))
  close()
  assert.equal(connection.send(choice('discard')), true)
  assert.deepEqual(calls[3].request.action, choice('discard'))
  receipt({}, { sessionId: 'replacement' })
  assert.equal(calls.length, 4)
  assert.equal(connection.current().queuedView, false)
})

test('a save during pointer capture waits for the released unit and preceding wheel change', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-capture')
  connection.send(viewport(15))
  const release = connection.beginCanvasDrag()
  connection.requestSave()
  assert.equal(calls.length, 1)
  release()
  connection.send(moveUnit)
  await Promise.resolve()
  assert.deepEqual(calls[1].request.action, moveUnit)
  receipt({ dirty: true })
  assert.deepEqual(calls[2].request.action, viewport(15, 'e2'))
  receipt({ dirty: true })
  assert.deepEqual(calls[3].request.action, { command: 'save_copy', payload: { saveId: 'save-3' } })
  receipt()
})

test('a cancelled drag has no effect and a captured pan saves its final position', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'canvas-cancel')
  const cancel = connection.beginCanvasDrag()
  connection.requestSave()
  cancel()
  await Promise.resolve()
  assert.equal(calls.length, 1)
  const release = connection.beginCanvasDrag()
  connection.requestSave()
  assert.equal(connection.send(viewport(25)), true)
  release()
  await Promise.resolve()
  assert.deepEqual(calls[1].request.action, viewport(25))
  receipt({ dirty: true })
  assert.deepEqual(calls[2].request.action, { command: 'save_copy', payload: { saveId: 'save-2' } })
  receipt()
})

const deletion = { kind: 'delete_unit', unitId: 'u1' }
const reviewDeletion = editId => ({ command: 'preview_topology', payload: { editId, edit: deletion } })
const confirmDeletion = { command: 'confirm_topology', payload: { previewId: 'review' } }
const cancelDeletion = { command: 'cancel_topology', payload: { previewId: 'review' } }
const redo = { command: 'redo', payload: { redoId: 'r' } }
const undo = { command: 'undo', payload: { historyId: 'h' } }

function receiveDeletion(receipt) {
  const preview = { previewId: 'review', edit: deletion, summary: '删除设备', impact: ['保留流股'], streamId: null }
  receipt({ editId: null, placeId: null }, {}, {}, {
    topology: { editId: null, redoId: null, preview }, historyId: null,
  })
}

test('topology preview can only be confirmed or cancelled once by its current review ID', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'delete-preview')
  const review = reviewDeletion('t1')
  for (const bad of [
    redo, confirmDeletion, cancelDeletion, reviewDeletion('e1'),
    { ...review, payload: { ...review.payload, path: '/tmp' } },
    { ...review, payload: { ...review.payload, edit: { ...deletion, unitId: 'u2' } } },
    { ...review, payload: { ...review.payload, edit: { ...deletion, force: true } } },
  ]) assert.equal(connection.send(bad), false)
  assert.equal(connection.send(review), true)
  assert.equal(connection.send(review), false)
  receiveDeletion(receipt)
  for (const bad of [
    redo, undo, review, moveUnit, viewport(20), { command: 'close_case' },
    { ...confirmDeletion, payload: { previewId: 'expired' } },
    { ...cancelDeletion, payload: { previewId: 'expired' } },
    { ...confirmDeletion, payload: { previewId: 'review', edit: deletion } },
  ]) assert.equal(connection.send(bad), false)
  assert.equal(connection.send(cancelDeletion), true)
  assert.equal(connection.send(confirmDeletion), false)
  receipt({}, { outcome: 'cancelled' })
  assert.equal(connection.send(confirmDeletion), false)
  assert.equal(connection.send(review), false)
  assert.equal(connection.send(reviewDeletion('t3')), true)
  receiveDeletion(receipt)
  assert.equal(connection.send(confirmDeletion), true)
  assert.equal(connection.send(confirmDeletion), false)
  connection.requestSave()
  const empty = { documentId: 'a', revision: 2, streams: [], units: [], components: [] }
  receipt({ dirty: true, positions: [] }, {}, { graph: empty }, { historyId: 'h', dirty: true })
  assert.deepEqual(calls.slice(1).map(c => c.request.action), [
    review, cancelDeletion, reviewDeletion('t3'), confirmDeletion, { command: 'save_copy', payload: { saveId: 'save-5' } },
  ])
  receipt({ positions: [] }, {}, { graph: empty }, { historyId: 'h' })
  assert.equal(connection.send(confirmDeletion), false)
})

test('topology waits for pending views and drags, never reusing previews or history across sessions', async t => {
  const { connection, calls, receipt } = await canvasPage(t, 'topology-authority')
  const permissions = { historyId: 'h', topology: { editId: 't2', redoId: 'r', preview: null } }
  const attempts = [redo, undo, reviewDeletion('t2')]
  receipt({}, { requestId: null }, {}, permissions)
  assert.equal(connection.send(viewport(30, 'e2')), true)
  for (const action of attempts) assert.equal(connection.send(action), false)
  connection.requestSave()
  assert.deepEqual(calls[1].request.action, viewport(30, 'e2'))
  receipt({ viewport: viewport(30).payload.viewport })
  assert.ok(connection.retainsTopologyChoice('t2'))
  assert.equal(connection.send(reviewDeletion('t2')), false)
  const release = connection.beginCanvasDrag()
  assert.equal(connection.send(reviewDeletion('t3')), false)
  release()
  await Promise.resolve()
  assert.equal(connection.send({ ...moveUnit, payload: { ...moveUnit.payload, editId: 'e3' } }), true)
  receipt({}, {}, {}, permissions)
  assert.ok(connection.retainsTopologyChoice('t3'))
  assert.equal(connection.retainsPreview('p3'), false)
  assert.equal(connection.send({ ...redo, payload: { redoId: 'h' } }), false)
  assert.equal(connection.send({ ...undo, payload: { historyId: 'r' } }), false)
  assert.equal(connection.send(redo), true)
  connection.requestSave()
  receipt({ dirty: true }, { sessionId: 'replacement' })
  for (const action of attempts) assert.equal(connection.send(action), false)
  assert.equal(connection.retainsTopologyChoice('t2'), false)
  assert.equal(calls.length, 4)
  receipt({}, { requestId: null }, {}, { historyId: 'h' })
  assert.equal(connection.send(undo), true)
  receipt()
})

test('pending drafts block topology history and previews without blocking camera or movement', async t => {
  const { connection, receipt } = await canvasPage(t, 'topology-drafts')
  receipt({ placeId: null }, { requestId: null }, {}, { pendingDrafts: 1 })
  for (const action of [redo, undo, reviewDeletion('t1'), confirmDeletion]) assert.equal(connection.send(action), false)
  assert.ok(connection.send({ ...moveUnit, payload: { ...moveUnit.payload, editId: 'e2' } }))
  receipt({ placeId: null }, {}, {}, { pendingDrafts: 1 })
  assert.ok(connection.send(viewport(30, 'e3')))
  connection.requestSave()
  receipt()
})
