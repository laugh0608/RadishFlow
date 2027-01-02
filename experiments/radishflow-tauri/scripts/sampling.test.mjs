import { inputs } from './feed-fixture.mjs'
import assert from 'node:assert/strict'
import test from 'node:test'

const settle = () => new Promise(resolve => setImmediate(resolve))
const events = (trace, event) => trace.rows.filter(r => r.event === event)
const bytes = value => Buffer.byteLength(JSON.stringify(value), 'utf8')

async function page(t, name, enabled = true) {
  const calls = []
  let callback
  globalThis.window = Object.assign(new EventTarget(), {
    setTimeout, clearTimeout,
    __TAURI_INTERNALS__: {
      transformCallback: cb => { callback = cb; return 51 },
      invoke: async (name, args) => { calls.push({ name, args }) },
    },
  })
  t.after(() => { delete globalThis.window })
  const app = await import('../src/connection.ts?trace-' + name)
  app.connect()
  assert.equal(calls.length, 0)
  if (enabled) window.__RF_TRACE__ = true
  window.__RF_PAGE__ = '9'
  window.dispatchEvent(new Event('rf-ready'))
  assert.equal(calls[0].name, 'attach_workbench')
  const read = () => window.__RF_READ_TRACE__?.()
  const emit = (message, index = message.sequence - 1) => callback({ index, message })
  return { app, calls, read, emit }
}

function snapshot(sequence, requestId, { phase = 'idle', runId = null, text = '40000', resultId = null } = {}) {
  return {
    protocolVersion: 1, sessionId: '12', viewId: '13', sequence, requestId, outcome: 'accepted',
    data: { kind: 'snapshot', value: {
      graph: { documentId: 'test-document', revision: 1, units: [{ id: 'heater-1', kind: 'heater', ports: [] }] },
      controls: { phase, runId, canEdit: true, historyId: '22' },
      drafts: [{ unitId: 'heater-1', field: 'heaterDuty', draftId: String(sequence), text, canEdit: true,
        canDutyEnter: true, submissionId: String(100 + sequence) }],
      package: {}, issue: null, close: null, result: resultId && {
        resultId, readings: { streams: [
          { id: 's-liq', totalMolarFlowMolS: 4.928682 }, { id: 's-vap', totalMolarFlowMolS: 5.071318 },
        ] },
      },
    } },
  }
}

function diagram(vapor, liquid) {
  return {
    querySelector(selector) {
      const text = { '[data-pfd-flow="s-vap"]': vapor, '[data-pfd-flow="s-liq"]': liquid }[selector]
      return text && { textContent: text + ' mol/s' }
    },
  }
}

test('tracing leaves commands unchanged and separates ordered Channel deliveries from invoke completion', async t => {
  async function run(enabled) {
    const { app, calls, emit, read } = await page(t, 'apply-' + enabled, enabled)
    emit(snapshot(1, '1', { resultId: '31' }))
    app.edit(app.current().frame.snapshot.drafts[0], '40000', true)
    assert.equal(app.current().frame.snapshot.result.resultId, '31')
    emit(snapshot(2, '2', { phase: 'solving', runId: '32' }))
    app.observeCommit(app.current().frame, diagram('—', '—'))
    emit(snapshot(4, null, { resultId: '33' }))
    assert.equal(app.current().frame.sequence, 2)
    emit(snapshot(3, null, { phase: 'verifying', runId: '32' }))
    app.observeCommit(app.current().frame, diagram('5.0713', '4.9287'))
    app.send({ command: 'undo', payload: { historyId: '22' } })
    emit(snapshot(5, '3', { phase: 'solving', runId: '34' }))
    if (enabled) assert.equal(read().pending, 3)
    else assert.equal(window.__RF_READ_TRACE__, undefined)
    await settle()
    return { calls: JSON.stringify(calls), frame: app.current().frame, trace: read() }
  }
  const off = await run(false)
  const on = await run(true)
  assert.equal(off.trace, undefined)
  assert.equal(on.calls, off.calls)
  assert.deepEqual(on.frame, off.frame)
  const { trace } = on
  assert.deepEqual([trace.page, trace.pending, trace.dropped], ['9', 0, 0])
  assert.ok(trace.rows.every((r, i, a) => Number.isSafeInteger(r.us) && r.us >= (a[i-1]?.us ?? 0)))
  const sends = events(trace, 'invoke')
  assert.deepEqual(sends.map(r => r.action), ['attach_workbench', 'apply_draft', 'undo'])
  assert.deepEqual(sends.map(r => r.bytes), JSON.parse(on.calls).map(c => bytes(c.args)))
  assert.deepEqual(sends.map(r => r.input), [undefined, 1, 2])
  assert.equal(sends[0].channel, 51)
  assert.deepEqual(events(trace, 'invoke_ok').map(r => r.request), ['1', '2', '3'])
  assert.deepEqual(events(trace, 'arrival').map(r => [r.seq, r.request]),
    [[1,'1'], [2,'2'], [3,null], [4,null], [5,'3']])
  assert.ok(events(trace, 'arrival').every(r => r.channel === 51 && r.view === '13' && r.session === '12'))
  assert.deepEqual(events(trace, 'adopted').map(r => [r.phase, r.run, r.result]), [
    ['idle', null, '31'], ['solving', '32', null], ['verifying', '32', null],
    ['idle', null, '33'], ['solving', '34', null],
  ])
  assert.equal(events(trace, 'commit_placeholders')[0].seq, 2)
  assert.equal(events(trace, 'commit_readings')[0].result, '33')
})

test('import samples distinguish read-only checks from import and exclude names, grants and provenance', async t => {
  const { app, calls, read, emit } = await page(t, 'case-import')
  const name = '独立案例'
  const inspectionId = 'secret-review'
  const confirmationId = 'secret-confirmation'
  const report = {
    compatible: true, inputs, checks: [{ status: 'ok' }], exportedWithVersion: 'dev',
    source: { mode: 'direct', caseId: 'sender-id', caseName: '源案例', snapshotId: 'sender-snapshot', number: 3 },
    fileSha256: 'a'.repeat(64), projectSha256: 'b'.repeat(64),
  }
  function home(delivery) {
    const reply = snapshot(calls.length, String(calls.length))
    reply.data.value.graph = null
    reply.data.value.drafts = []
    reply.data.value.library = { loaded: true, entries: [], active: null, recovery: null, delivery }
    emit(reply)
  }
  home(null)
  app.send({ command: 'inspect_delivery' })
  home({ kind: 'inspection', report, import: null })
  app.send({ command: 'dismiss_delivery' })
  home(null)
  app.send({ command: 'inspect_import' })
  home({ kind: 'inspection', report, import: { inspectionId, suggestedName: '源案例_Copy', existing: [] } })
  app.send({ command: 'prepare_import', payload: { inspectionId, name, another: false } })
  home({ kind: 'import_confirmation', report, confirmationId, name, another: false })
  app.send({ command: 'confirm_import', payload: { confirmationId } })
  home(null)
  await settle()
  const trace = read()
  assert.deepEqual(events(trace, 'invoke').map(row => row.action),
    ['attach_workbench', 'inspect_delivery', 'dismiss_delivery', 'inspect_import', 'prepare_import', 'confirm_import'])
  assert.doesNotMatch(JSON.stringify(trace), /独立案例|源案例|secret-|sender-|a{64}|b{64}|payload|source/)
  assert.equal(trace.pending, 0)
})

test('queued Enter keeps the original input until apply, with UTF-8 sizing and no draft or diagnostic in rows', async t => {
  const { app, calls, read, emit } = await page(t, 'queued')
  const text = '保密·热负荷🔥'
  emit(snapshot(1, '1', { text: '35000' }))
  app.edit(app.current().frame.snapshot.drafts[0], text)
  app.edit(app.current().frame.snapshot.drafts[0], '40000', true)
  emit(snapshot(2, '2', { text }))
  emit(snapshot(3, '3'))
  assert.equal(calls[3].args.request.action.payload.submissionId, '103')
  emit({ ...snapshot(4, '4'), outcome: 'rejected', diagnostic: { code: 'code', message: '/private/error' } })
  await settle()
  const trace = read()
  const requests = events(trace, 'invoke')
  assert.equal(requests[1].bytes, bytes(calls[1].args))
  assert.ok(requests[1].bytes > JSON.stringify(calls[1].args).length)
  assert.deepEqual(requests.slice(1).map(r => r.input), [undefined, 1, 1])
  assert.equal(events(trace, 'queued')[0].input, 1)
  assert.equal(events(trace, 'superseded').length, 0)
  assert.doesNotMatch(JSON.stringify(trace), /保密|"40000"|"35000"|test-document|private|payload|diagnostic/)
  assert.equal(trace.pending, 0)
})

test('IME and a later edit supersede queued Enter without extra submissions', async t => {
  const { app, emit, read, calls } = await page(t, 'ime')
  emit(snapshot(1, '1', { text: '35' }))
  app.edit(app.current().frame.snapshot.drafts[0], '4')
  app.edit(app.current().frame.snapshot.drafts[0], '40', true)
  app.cancelPendingEnter(app.current().frame.snapshot.drafts[0])
  app.edit(app.current().frame.snapshot.drafts[0], '40', true)
  app.edit(app.current().frame.snapshot.drafts[0], '41')
  emit(snapshot(2, '2', { text: '4' }))
  emit(snapshot(3, '3', { text: '41' }))
  await settle()
  assert.deepEqual(events(read(), 'superseded').map(r => r.input), [1, 2])
  assert.deepEqual(calls.slice(1).map(c => c.args.request.action.command), ['update_draft', 'update_draft'])
  assert.equal(read().pending, 0)
})

test('gaps, stale traffic and late transport failures remain distinct from a newly adopted result', async t => {
  const { app, read, emit, calls } = await page(t, 'recovery')
  const deferred = Promise.withResolvers()
  const bridge = window.__TAURI_INTERNALS__
  const original = bridge.invoke
  t.mock.method(console, 'warn', () => {})
  emit(snapshot(1, '1', { phase: 'verifying', runId: '31' }))
  bridge.invoke = () => deferred.promise
  app.send({ command: 'cancel_run', payload: { runId: '31' } })
  bridge.invoke = original
  emit({ ...snapshot(3, null), data: { kind: 'changes', value: [] } }, 1)
  assert.equal(app.current().frame, null)
  app.observeCommit(null, null)
  assert.equal(calls.at(-1).args.request.action.command, 'get_snapshot')
  emit({ ...snapshot(4, '3'), viewId: 'old-view' }, 2)
  emit(snapshot(5, '3', { phase: 'solving', runId: '32' }), 3)
  app.send({ command: 'cancel_run', payload: { runId: '31' } })
  assert.equal(calls.length, 2)
  await settle()
  assert.equal(read().pending, 1)
  deferred.reject(Error('delayed'))
  await settle()
  assert.equal(read().pending, 0)
  assert.equal(app.current().frame.sequence, 5)
  assert.equal(events(read(), 'invoke_error')[0].request, '2')
  assert.equal(events(read(), 'recovery')[0].seq, 3)
  assert.equal(events(read(), 'ignored')[0].seq, 4)
  assert.equal(events(read(), 'commit_unobserved').length, 1)
  assert.doesNotMatch(JSON.stringify(read()), /old-view|delayed/)
  app.send({ command: 'cancel_run', payload: { runId: '32' } })
  emit({ ...snapshot(0, '4'), outcome: 'rejected', diagnostic: { code: 'studio.workbench.stale' }, data: null }, 4)
  assert.equal(events(read(), 'rejected')[0].seq, 0)
  bridge.invoke = async () => { throw Error('unavailable') }
  app.send({ command: 'get_snapshot' })
  await settle()
  assert.equal(app.current().disconnected, true)
  assert.equal(events(read(), 'disconnected').length, 1)
  assert.notEqual(read().pending, 0)
})

test('missing nodes and mismatching readings stay unobserved, and overflow preserves the first rows', async t => {
  const { app, read, emit } = await page(t, 'cap')
  emit(snapshot(1, '1', { resultId: '33' }))
  await settle()
  const frame = app.current().frame
  app.observeCommit(frame, diagram('5.0713', null))
  app.observeCommit(frame, diagram('—', '—'))
  app.observeCommit(frame, diagram('4.9287', '5.0713'))
  app.observeCommit(frame, null)
  assert.equal(events(read(), 'commit_unobserved').length, 4)
  const start = read()
  for (let i = 0; i < 4096; i++) app.observeCommit(null, null)
  const trace = read()
  assert.equal(trace.rows.length, 4096)
  assert.equal(trace.dropped, start.rows.length)
  assert.deepEqual(trace.rows.slice(0, start.rows.length), start.rows)
})

test('a tiny positive product must not be observed as a committed zero', async t => {
  const { app, emit, read } = await page(t, 'small-flow')
  const reply = snapshot(1, '1', { resultId: '31' })
  reply.data.value.result.readings.streams[1].totalMolarFlowMolS = 1e-5
  emit(reply)
  const frame = app.current().frame
  app.observeCommit(frame, diagram('0.0000', '4.9287'))
  app.observeCommit(frame, diagram('1.000e-5', '4.9287'))
  assert.deepEqual(read().rows.map(row => row.event).filter(e => e.startsWith('commit_')),
    ['commit_unobserved', 'commit_readings'])
})
