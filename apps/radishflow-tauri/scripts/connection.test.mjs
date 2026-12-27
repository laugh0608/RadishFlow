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
