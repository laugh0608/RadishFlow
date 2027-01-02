import assert from 'node:assert/strict'
import test from 'node:test'
import { baseline, forkName, nameIssue, openable, overview, recentCases, reviewedCase, savedAt } from '../src/caseReview.ts'

const entry = {
  authoring: false,
  caseId: 'case-a', name: '方案 C', savedAtMs: 42, softwareVersion: 'dev', lastSavedWithVersion: 'dev',
  differsFromV0: false, previewId: 'view-a', checks: [{ status: 'ok' }],
}

test('case names use trimmed Unicode characters and reject ambiguous or duplicate names', () => {
  const names = [entry]
  for (const value of ['', ' \t ', 'x/y', 'x\\y', 'x\ty', 'x\u007fy', '🌱'.repeat(61), ' 方案 C ', '方案 c']) {
    assert.ok(nameIssue(value, names), value)
  }
  assert.equal(nameIssue('  ' + '🌱'.repeat(60) + ' ', names), undefined)
  assert.equal(nameIssue('方案 C_2', names), undefined)
})

test('recent working copies preserve ID, unknown times and independent V0 differences', () => {
  const missing = { ...entry, caseId: 'broken', savedAtMs: null }
  const latest = { ...entry, caseId: 'case-b', savedAtMs: 43, differsFromV0: true }
  const entries = [missing, entry, latest]
  assert.deepEqual(recentCases(entries), [latest, entry, missing])
  assert.equal(entries[0], missing)
  assert.equal(savedAt(null), '未知')
  assert.equal(savedAt(Number.MAX_SAFE_INTEGER), '未知')
  assert.match(savedAt(Date.UTC(2026, 5, 1)), /2026/)
  assert.equal(baseline(entry), '与 V0 相同')
  assert.equal(baseline(latest), '基于 V0 · 有改动')
})

test('only current host previews permit opening, and unknown versions are never shown as green', () => {
  assert.equal(overview(entry), '可打开')
  for (const change of [{ softwareVersion: null }, { lastSavedWithVersion: null },
    { checks: [{ status: 'notice' }] }, { checks: [{ status: 'unknown' }] }]) {
    assert.equal(overview({ ...entry, ...change }), '请核对')
    assert.ok(openable({ ...entry, ...change }))
  }
  for (const change of [{ previewId: null }, { previewId: '' }, { checks: [] },
    { checks: [{ status: 'ok' }, { status: 'blocked' }] }]) {
    assert.equal(overview({ ...entry, ...change }), '无法打开')
    assert.equal(openable({ ...entry, ...change }), false)
  }
})

test('fork names preserve the copy suffix, Unicode character limit and case-insensitive uniqueness', () => {
  assert.equal(forkName('C', [entry]), 'C_Copy')
  assert.equal(forkName('C', [{ name: 'c_copy' }]), 'C_Copy_2')
  assert.equal(forkName('C', [{ name: 'C_Copy' }, { name: 'C_Copy_3' }]), 'C_Copy_2')
  const source = '🌱'.repeat(60)
  const entries = [{ name: source }]
  for (let i = 1; i <= 12; i++) {
    const name = forkName(source, entries)
    const suffix = i === 1 ? '_Copy' : '_Copy_' + i
    assert.equal(name, '🌱'.repeat(60 - suffix.length) + suffix)
    assert.equal(nameIssue(name, entries), undefined)
    entries.push({ name })
  }
})

test('a fork preview is usable only in its own loaded list and at the reviewed source generation', () => {
  const library = { entries: [entry], loaded: true, active: null }
  const preview = { caseId: entry.caseId, previewId: entry.previewId }
  assert.equal(reviewedCase(library, preview), entry)
  for (const changed of [{ loaded: false }, { active: entry }, { entries: [] },
    { entries: [{ ...entry, checks: [{ status: 'blocked' }] }] }]) {
    assert.equal(reviewedCase({ ...library, ...changed }, preview), undefined)
  }
  for (const changed of [{ caseId: 'same-name-different-case' }, { previewId: 'stale' }]) {
    assert.equal(reviewedCase(library, { ...preview, ...changed }), undefined)
  }
})
