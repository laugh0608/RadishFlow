import assert from 'node:assert/strict'
import test from 'node:test'
import { allowsDelivery, exclusions, exportVersion, passes } from '../src/caseDelivery.ts'
import { receive } from '../src/protocol.ts'

const history = {
  baseSnapshotId: 'v1', saved: { heaterDutyW: 42000 }, current: { heaterDutyW: 43000 },
  versions: [35000, 40000, 45000].map((heaterDutyW, i) => ({ snapshotId: 'v' + i, inputs: { heaterDutyW } })),
}
const entry = { caseId: 'c', previewId: 'generation', checks: [{ status: 'ok' }], differsFromBase: true }
const controls = { phase: 'idle', dirty: true, pendingDrafts: 2 }
const active = { graph: {}, library: { active: entry, history }, controls }
const preview = { command: 'preview_export', payload: { caseId: 'c', previewId: 'generation' } }
const report = {
  source: { mode: 'hidden' }, compatible: true, inputs: history.versions[1].inputs,
  checks: [{ status: 'notice' }, { status: 'ok' }], fileSha256: 'a'.repeat(64), projectSha256: 'b'.repeat(64),
  caseSoftwareVersion: '26.12.2', snapshotSoftwareVersion: '26.12.3', writtenWithVersion: null, exportedWithVersion: '26.12.4',
}

test('export selects the exact frozen input and identifies each layer of work left behind', () => {
  assert.equal(exportVersion(history).inputs.heaterDutyW, 40000)
  assert.equal(exportVersion(history, 'v0').inputs.heaterDutyW, 35000)
  assert.equal(exportVersion(history, 'v2').inputs.heaterDutyW, 45000)
  assert.equal(exportVersion(history, 'stale'), undefined)
  assert.equal(exportVersion({ ...history, baseSnapshotId: 'gone' }), undefined)
  assert.deepEqual(exclusions(entry, controls), ['上次保存与工作基线不同的输入', '未保存的修改', '2 项未应用草稿'])
  assert.deepEqual(exclusions({ ...entry, differsFromV0: true, differsFromBase: false }, {}), [])
})

test('active history can export with drafts but never while busy, closing, unmanaged or under another review', () => {
  assert.ok(allowsDelivery(active, preview))
  for (const change of [{ graph: null }, { close: {} }, { controls: { phase: 'saving' } }, { library: null },
    { library: { history } }, { library: { active: entry } },
    { library: { history, active: { ...entry, previewId: 'new' } } },
    { library: { history, active: { ...entry, caseId: 'other' } } }]) {
    assert.ok(!allowsDelivery({ ...active, ...change }, preview))
  }
  const inspect = { command: 'inspect_delivery' }
  assert.ok(!allowsDelivery(active, inspect))
  assert.ok(allowsDelivery({ controls, library: { loaded: false }, graph: null }, inspect))
})

test('only a usable report with actual inputs and no unchecked requirements can enable export', () => {
  assert.ok(passes(report))
  for (const changes of [{ compatible: false }, { checks: [] }, { inputs: null },
    { checks: [{ status: 'blocked' }] }, { checks: [{ status: 'ok' }, { status: 'unknown' }] }]) {
    assert.ok(!passes({ ...report, ...changes }))
  }
})

test('the channel refuses unknown scopes, hidden identities and incomplete host confirmations', () => {
  const frame = delivery => receive(null, {
    protocolVersion: 1, sequence: 1, sessionId: 's', viewId: 'v',
    data: { kind: 'snapshot', value: {
      graph: null, controls, drafts: [], package: {}, issue: null, result: null, close: null,
      library: { recovery: null, delivery },
    } },
  })
  const destination = { kind: 'destination', number: 1, confirmationId: 'one', fileName: 'case.rfcase.json', overwrite: false, report }
  assert.equal(frame(destination).snapshot.library.delivery.report, report)
  for (const changes of [{ kind: 'all' }, { number: undefined }, { confirmationId: '' },
    { overwrite: undefined }, { fileName: '/path/to/file' },
    { report: { ...report, source: { mode: 'hidden', caseName: null } } },
    { report: { ...report, source: { mode: 'direct' } } }]) {
    assert.throws(() => frame({ ...destination, ...changes }), /交付预览/)
  }
})
