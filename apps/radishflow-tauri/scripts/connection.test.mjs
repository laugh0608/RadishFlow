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
