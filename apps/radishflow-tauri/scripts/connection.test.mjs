import assert from 'node:assert/strict'
import test from 'node:test'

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
