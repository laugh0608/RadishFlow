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
    reply.data.value.drafts = [{
      field: 'heaterDuty', draftId: 'draft-' + sequence, submissionId: 'apply-' + sequence,
      unit: 'kW', text, canEdit: true, canDutyEnter: enter,
    }]
    replies.onmessage(reply)
  }
  receipt('35')
  return { connection, calls, receipt }
}

test('fast input keeps the latest text and Enter waits for its actual submission ID', async t => {
  const { connection, calls, receipt } = await editor(t, 'fast')
  connection.edit('heaterDuty', '4')
  connection.edit('heaterDuty', '40')
  connection.edit('heaterDuty', '40.0', true)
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
    connection.edit('heaterDuty', '40')
    connection.edit('heaterDuty', '40', true)
    if (mode === 'changed') connection.edit('heaterDuty', '41')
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
  connection.edit('heaterDuty', '4')
  connection.edit('heaterDuty', '40', true)
  connection.cancelPendingEnter('heaterDuty')
  assert.equal(connection.current().typing.text, '40')
  receipt('4')
  assert.equal(calls[2].request.action.command, 'update_draft')
  assert.equal(calls[2].request.action.payload.text, '40')
  receipt('40')
  assert.equal(calls.length, 3)
  assert.equal(connection.current().pending, false)
  connection.edit('heaterDuty', '40', true)
  assert.deepEqual(calls[3].request.action, {
    command: 'apply_draft', payload: { intent: 'dutyEnter', submissionId: 'apply-3' },
  })
  receipt('40', { enter: false })
})
