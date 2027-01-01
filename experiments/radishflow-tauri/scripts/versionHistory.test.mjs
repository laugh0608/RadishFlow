import assert from 'node:assert/strict'
import test from 'node:test'
import { baseline } from '../src/caseReview.ts'
import {
  comparison, equivalentVersion, protectionPreview, protectWork, versionBlock, versionIssue, versionTree,
} from '../src/versionHistory.ts'

const original = {
  heaterDutyW: 40000, feedTemperatureK: 330, temperatureSpecified: false, propertyPackageId: null,
  feedPressurePa: 5000000, pressureSpecified: false, totalMolarFlowMolS: 10,
  overallMoleFractions: { 'comp-a': 0.22, 'comp-b': 0.18, 'comp-c': 0.25, 'comp-d': 0.35 },
}
const saved = { ...original, heaterDutyW: 42000 }
const current = { ...saved, feedTemperatureK: 333 }
const v0 = { snapshotId: 'root', number: 0, parentSnapshotId: null, inputs: original }
const v1 = { snapshotId: 'first', number: 1, parentSnapshotId: 'root', inputs: saved }
const history = { baseSnapshotId: 'root', versions: [v0], current, saved }

test('history follows parent identities rather than numbering, including after resuming a sibling', () => {
  const versions = [v0, v1, { snapshotId: 'next', parentSnapshotId: 'root', number: 2 },
    { snapshotId: 'third', parentSnapshotId: 'first', number: 3 }]
  assert.deepEqual(versionTree(versions).map(r => [r.version.number, r.parent, r.depth]), [
    [0, undefined, 0], [1, 0, 1], [3, 1, 2], [2, 0, 1],
  ])
  assert.deepEqual(versions.map(v => v.number), [0, 1, 2, 3])
  assert.equal(baseline({ baseVersion: 2, differsFromBase: false, differsFromV0: true }), '与 V2 相同')
  assert.equal(baseline({ baseVersion: 3, differsFromBase: true, differsFromV0: false }), '基于 V3 · 有改动')
})

test('compare exact formal inputs, including each feed specification and the package declaration', () => {
  const right = {
    ...current, temperatureSpecified: true, propertyPackageId: 'pr76',
    feedPressurePa: 5100000, pressureSpecified: true, totalMolarFlowMolS: 12.5,
    overallMoleFractions: { 'comp-d': 0.35, 'comp-b': 0.22, 'comp-c': 0.25, 'comp-a': 0.18 },
  }
  const rows = comparison(original, right)
  assert.deepEqual(rows.filter(r => r.changed).map(r => [r.field, r.left, r.right]), [
    ['heaterDutyW', '40 kW', '42 kW'],
    ['feedTemperatureK', '330 K', '333 K'],
    ['temperatureSpecified', '沿用 S-01', '显式指定'],
    ['feedPressurePa', '5000000 Pa', '5100000 Pa'],
    ['pressureSpecified', '沿用 S-01', '显式指定'],
    ['totalMolarFlowMolS', '10 mol/s', '12.5 mol/s'],
    ['overallMoleFractions.comp-a', '0.22', '0.18'],
    ['overallMoleFractions.comp-b', '0.18', '0.22'],
    ['propertyPackageId', '未声明', 'pr76'],
  ])
  for (const key of Object.keys(original)) {
    assert.equal(equivalentVersion(history, { ...original, [key]: right[key] }), undefined)
  }
  assert.equal(equivalentVersion(history, { ...original, heaterDutyW: 40000.00000000001 }), undefined)
  assert.equal(equivalentVersion(history, { ...original }), v0)
})

test('mole fractions follow stable component IDs, distinguishing exact changes, zero and absent entries', () => {
  const reordered = { ...original, overallMoleFractions: Object.fromEntries(Object.entries(original.overallMoleFractions).reverse()) }
  assert.equal(equivalentVersion(history, reordered), v0)
  assert.match(versionIssue({ ...history, current: reordered }, '', ''), /V0/)
  const precise = { ...original, overallMoleFractions: { ...original.overallMoleFractions, 'comp-c': 0.25000000000000006 } }
  assert.equal(equivalentVersion(history, precise), undefined)
  const zero = { ...original, overallMoleFractions: { 'comp-a': 1, 'comp-b': 0 } }
  const missing = { ...original, overallMoleFractions: { 'comp-a': 1, 'comp-c': 0 } }
  assert.deepEqual(comparison(zero, missing).filter(r => r.changed).map(r => [r.field, r.left, r.right]), [
    ['overallMoleFractions.comp-b', '0', '缺失'],
    ['overallMoleFractions.comp-c', '缺失', '0'],
  ])
})

test('save and continue both preserve feed changes even if only pressure provenance differs', () => {
  const saved = { ...original, pressureSpecified: true }
  assert.equal(versionIssue({ ...history, current: saved }, '', ''), undefined)
  for (const edit of [
    { feedPressurePa: 5000000.000000001 },
    { totalMolarFlowMolS: 10.000000000000002 },
    { overallMoleFractions: { ...saved.overallMoleFractions, 'comp-a': 0.2, 'comp-b': 0.2 } },
  ]) {
    const current = { ...saved, ...edit }
    const rows = protectionPreview({ ...history, saved, current })
    assert.deepEqual(rows.map(r => [r.number, !!r.existing]), [[1, false], [2, false]])
    assert.equal(versionIssue({ ...history, versions: [v0, { ...v1, inputs: saved }], current }, '', ''), undefined)
  }
})

test('names and notes are optional, trimmed by character, only notes allow line breaks', () => {
  assert.equal(versionIssue(history, '', ''), undefined)
  assert.equal(versionIssue(history, '  ' + '🌱'.repeat(60), '段落\n' + '字'.repeat(297) + ' '), undefined)
  assert.match(versionIssue(history, '🌱'.repeat(61), ''), /60/)
  assert.match(versionIssue(history, '', 'a'.repeat(301)), /300/)
  assert.match(versionIssue(history, 'x\ny', ''), /控制字符/)
  assert.match(versionIssue(history, '', 'x\u0000y'), /控制字符/)
  assert.match(versionIssue({ ...history, versions: [v0, v1], current: saved }, '其他名称', ''), /V1/)
})

test('continue protects both saved work and unsaved edits, counting each distinct new version once', () => {
  const preview = h => protectionPreview(h).map(r => [r.number, !!r.existing])
  assert.deepEqual(preview(history), [[1, false], [2, false]])
  assert.deepEqual(preview({ ...history, current: { ...saved } }), [[1, false]])
  assert.deepEqual(preview({ ...history, current: original }), [[1, false], [0, true]])
  assert.deepEqual(preview({ ...history, versions: [v0, v1] }), [[1, true], [2, false]])
  assert.deepEqual(preview({ ...history, versions: [v0, v1], current: original }), [[1, true], [0, true]])
  const snapshot = { graph: {}, library: { history, active: { authoring: false, differsFromBase: true } },
    controls: { phase: 'idle', dirty: false, saveId: 'expected' }, package: {} }
  assert.equal(protectWork(snapshot), true)
  snapshot.library.active.differsFromBase = false
  assert.equal(protectWork(snapshot), false)
  snapshot.controls.dirty = true
  assert.equal(protectWork(snapshot), true)
  assert.equal(versionBlock(snapshot), undefined)
  snapshot.controls.pendingDrafts = 1
  assert.match(versionBlock(snapshot), /草稿/)
  snapshot.controls.pendingDrafts = 0
  snapshot.package.candidateId = 'not-applied'
  assert.match(versionBlock(snapshot), /物性包/)
})
