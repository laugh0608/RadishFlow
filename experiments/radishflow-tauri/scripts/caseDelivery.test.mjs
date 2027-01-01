import assert from 'node:assert/strict'
import test from 'node:test'
import { allowsDelivery, exclusions, exportIssue, exportVersion, importedCases, passes } from '../src/caseDelivery.ts'
import { receive } from '../src/protocol.ts'

const feed = {
  feedTemperatureK: 330, temperatureSpecified: false, propertyPackageId: null,
  feedPressurePa: 5000000, pressureSpecified: false, totalMolarFlowMolS: 10,
  overallMoleFractions: { 'comp-a': 0.22, 'comp-b': 0.18, 'comp-c': 0.25, 'comp-d': 0.35 },
}
const history = {
  baseSnapshotId: 'v1', saved: { ...feed, heaterDutyW: 42000 }, current: { ...feed, heaterDutyW: 43000 },
  versions: [35000, 40000, 45000].map((heaterDutyW, i) => ({
    snapshotId: 'v' + i, canExportV1: i !== 2, inputs: { ...feed, heaterDutyW, totalMolarFlowMolS: i === 2 ? 12 : 10 },
  })),
}
const entry = { authoring: false, caseId: 'c', previewId: 'generation', checks: [{ status: 'ok' }], differsFromBase: true }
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

test('incompatible versions remain selectable, only the chosen v1-compatible snapshot can open the picker', () => {
  const mixed = { ...history, baseSnapshotId: 'v2' }
  const delivery = { kind: 'preview', exportId: 'e', caseId: entry.caseId, history: mixed }
  const choose = snapshotId => ({ command: 'choose_export', payload: { exportId: 'e', snapshotId, disclose: false } })
  assert.equal(exportVersion(mixed).inputs.totalMolarFlowMolS, 12)
  assert.match(exportIssue(exportVersion(mixed)), /进料.*v1/)
  assert.equal(exportIssue(exportVersion(mixed, 'v0')), undefined)
  for (const view of [
    { ...active, library: { active: entry, history: mixed, delivery } },
    { controls, library: { entries: [entry], delivery } },
  ]) {
    assert.ok(!allowsDelivery(view, choose('v2')))
    assert.ok(!allowsDelivery(view, choose('gone')))
    assert.ok(allowsDelivery(view, choose('v0')))
    assert.ok(allowsDelivery(view, choose('v1')))
    for (const canExportV1 of [undefined, false, 'true']) {
      const versions = [{ ...history.versions[0], canExportV1 }]
      const blocked = { ...delivery, history: { ...history, baseSnapshotId: 'v0', versions } }
      assert.ok(!allowsDelivery({ ...view, library: { ...view.library, delivery: blocked } }, choose('v0')))
    }
  }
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
  const begin = { command: 'inspect_import' }
  const home = { controls, library: { loaded: true }, graph: null }
  assert.ok(allowsDelivery(home, begin))
  assert.ok(!allowsDelivery(home, { ...begin, payload: { path: 'private' } }))
  assert.ok(!allowsDelivery({ ...home, library: { loaded: false } }, begin))
  assert.ok(!allowsDelivery(active, begin))
})

test('a modeling case cannot export but its presence never blocks an unrelated inspection or import', () => {
  const modeling = { ...entry, authoring: true }
  const home = { controls, graph: null, library: { loaded: true, entries: [modeling] } }
  const open = { ...active, library: { active: modeling, history } }
  const delivery = { kind: 'preview', exportId: 'e', caseId: entry.caseId, history }
  for (const state of [home, open]) {
    assert.equal(allowsDelivery(state, preview), false)
    const stale = { ...state, library: { ...state.library, delivery } }
    assert.equal(allowsDelivery(stale, { command: 'choose_export',
      payload: { exportId: 'e', snapshotId: 'v0', disclose: false } }), false)
  }
  for (const command of ['inspect_delivery', 'inspect_import']) {
    assert.equal(allowsDelivery(home, { command }), true)
    assert.equal(allowsDelivery(open, { command }), false)
  }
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

const source = { mode: 'direct', caseId: 'sender', snapshotId: 'foreign', caseName: 'C', number: 3 }
const externalOrigin = {
  source, manifestSha256: 'c'.repeat(64), fileSha256: report.fileSha256, projectSha256: report.projectSha256,
  caseSoftwareVersion: null, snapshotSoftwareVersion: 'dev', writtenWithVersion: null, exportedWithVersion: 'dev',
}
const first = { ...entry, caseId: 'b1', name: 'C_Copy', externalOrigin }
const second = { ...first, caseId: 'b2', name: 'C_Copy_2' }
const other = { ...first, caseId: source.caseId, name: 'C', externalOrigin: { ...externalOrigin, fileSha256: 'd'.repeat(64) } }
const plan = { inspectionId: 'review', suggestedName: 'C_Copy_3',
  existing: [first, second].map(({ caseId, name }) => ({ caseId, name })) }
const inspection = { kind: 'inspection', report: { ...report, source }, import: plan }
const confirmation = { kind: 'import_confirmation', report, name: plan.suggestedName, another: true, confirmationId: 'once' }
const library = { entries: [other, first, second], active: null, loaded: true, recovery: null }

test('duplicate navigation resolves only local matches from the complete delivery, never a disclosed ID or project hash', () => {
  assert.deepEqual(importedCases(library, inspection.report, plan), [first, second])
  for (const change of [{ loaded: false }, { active: first }, { entries: [first] }, { entries: [other, second] },
    { entries: [first, { ...second, name: 'changed' }] }]) {
    assert.equal(importedCases({ ...library, ...change }, inspection.report, plan), undefined)
  }
  assert.equal(importedCases(library, report, { ...plan, existing: [] }), undefined)
})

test('import requires a current local inspection, a valid new name and duplicate consent before final confirmation', () => {
  const home = { graph: null, controls: { phase: 'idle' }, library: { ...library, delivery: inspection } }
  const prepare = { command: 'prepare_import', payload: { inspectionId: 'review', name: '试验 B', another: true } }
  const confirm = { command: 'confirm_import', payload: { confirmationId: 'once' } }
  const final = { ...home, library: { ...library, delivery: confirmation } }
  assert.ok(allowsDelivery(home, prepare))
  const readOnly = { ...home, library: { ...library, delivery: { ...inspection, import: null } } }
  assert.ok(!allowsDelivery(readOnly, prepare))
  assert.ok(!allowsDelivery(readOnly, confirm))
  assert.ok(!allowsDelivery(readOnly, { command: 'inspect_import' }))
  assert.ok(allowsDelivery(final, confirm))
  assert.ok(!allowsDelivery(home, confirm))
  assert.ok(!allowsDelivery(final, prepare))
  for (const [state, action] of [[home, prepare], [final, confirm]]) {
    for (const changes of [{ close: {} }, { graph: {} }, { controls: { phase: 'opening' } },
      { library: { ...state.library, active: first } }, { library: { ...state.library, loaded: false } }]) {
      assert.ok(!allowsDelivery({ ...state, ...changes }, action))
    }
    for (const extra of [{ caseId: 'sender' }, { path: 'private' }, { source }, { project: '{}' }]) {
      assert.ok(!allowsDelivery(state, { ...action, payload: { ...action.payload, ...extra } }))
    }
    for (const changes of [{ compatible: false }, { checks: [{ status: 'unknown' }] }, { inputs: null }]) {
      const delivery = { ...state.library.delivery, report: { ...report, ...changes } }
      assert.ok(!allowsDelivery({ ...state, library: { ...library, delivery } }, action))
    }
  }
  for (const change of [{ inspectionId: 'stale' }, { another: false }, { another: 1 }, { name: 'c_copy_2' },
    { name: null }, { name: '' }, { name: ' C ' }, { name: 'A/B' }, { name: '长'.repeat(61) }]) {
    assert.ok(!allowsDelivery(home, { ...prepare, payload: { ...prepare.payload, ...change } }))
  }
  assert.ok(!allowsDelivery(final, { ...confirm, payload: { confirmationId: 'stale' } }))
  assert.ok(!allowsDelivery(final, { ...confirm, payload: { confirmationId: 'once', another: false } }))
})

test('the channel rejects malformed import grants and hidden identity leaks in both the list and active case', () => {
  const frame = (delivery, changes = {}) => receive(null, {
    protocolVersion: 1, sessionId: 's', viewId: 'v', sequence: 1,
    data: { kind: 'snapshot', value: {
      graph: null, controls, drafts: [], package: {}, result: null, issue: null, close: null,
      library: { ...library, delivery, ...changes },
    } },
  })
  for (const delivery of [inspection, confirmation, { ...inspection, import: null }]) {
    assert.equal(frame(delivery).snapshot.library.delivery, delivery)
  }
  for (const change of [{ inspectionId: '' }, { suggestedName: null }, { existing: null },
    { existing: [{ name: 'C' }] }, { existing: [first, first] }]) {
    assert.throws(() => frame({ ...inspection, import: { ...plan, ...change } }), /交付预览/)
  }
  for (const change of [{ confirmationId: '' }, { name: null }, { another: 1 },
    { report: { ...report, checks: [{ status: 'blocked' }] } }]) {
    assert.throws(() => frame({ ...confirmation, ...change }), /交付预览/)
  }
  for (const change of [{ manifestSha256: 'bad' }, { source: { mode: 'hidden', caseId: null } },
    { path: 'private' }, { source: { ...source, ancestor: {} } }, { writtenWithVersion: undefined }]) {
    const invalid = { ...first, externalOrigin: { ...externalOrigin, ...change } }
    assert.throws(() => frame(null, { entries: [invalid] }), /外部案例来源/)
    assert.throws(() => frame(null, { active: invalid }), /外部案例来源/)
  }
  assert.throws(() => frame(null, { active: { ...first, origin: {} } }), /外部案例来源/)
})
