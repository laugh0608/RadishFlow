// Verify the two WebViews' displayed numbers and the independently read
// version tree. No path from a manifest or WebView is used as a file name.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'

const builtIn = new URL('../../../examples/automation/pr76-v17-synthetic/full-manifest.json', import.meta.url)
const manifest = JSON.parse(await readFile(builtIn, 'utf8'))
const digest = text => createHash('sha256').update(text).digest('hex')

function verifyTrace({ rows, steps, readings }, candidate, reopened) {
  assert.deepEqual(steps, ['close', 'drained'])
  assert.deepEqual(readings.map(r => r.label), reopened
    ? ['cold', 'baseline', 'sibling', 'returned'] : ['manual', 'adopted', 'undone', 'redone'])
  assert.ok(rows.every(r => r.outcome !== 'rejected' && r.outcome !== 'cancelled'))
  const jobs = rows.filter(r => r.phase === 'solving')
  const formal = reopened ? jobs : jobs.filter((_, i) => i !== 1)
  const results = rows.filter((r, i) => r.result && r.result !== rows[i - 1]?.result)
  const duties = reopened ? [candidate, 35000, 40000, candidate] : [35000, candidate, 35000, candidate]
  assert.deepEqual(formal.map(r => r.watts), duties)
  assert.deepEqual(results.map(r => r.watts), duties)
  assert.deepEqual(results.map(r => r.result), readings.map(r => r.result))
  assert.equal(new Set(results.map(r => r.result)).size, 4)
  assert.deepEqual(rows.filter(r => r.phase === 'verifying').map(r => r.run), formal.map(r => r.run))
  assert.equal(new Set(jobs.map(j => j.run)).size, reopened ? 4 : 5)
  assert.ok(jobs.every(j => j.run && !j.canResume && j.bound && j.kelvin === 330 && j.preflight === 'ready'))
  assert.ok(formal.every(j => !j.result))
  assert.deepEqual(rows.filter(r => r.phase === 'saving').map(r => r.watts),
    reopened ? [candidate, 40000, 40000] : [35000, candidate, candidate])
  if (reopened) {
    const review = rows.filter(r => r.reviewingSaved && r.phase === 'idle')
    assert.ok(review.every(r => !r.run && !r.result && r.mode === 'paused'))
    const fresh = review.filter((r, i) => r.canResume && !review[i - 1]?.canResume)
    assert.deepEqual(fresh.map(r => r.watts), [candidate, 35000, candidate])
    assert.ok(fresh.every(r => r.bound && r.preflight === 'ready'))
    assert.ok(jobs.every(j => j.mode === 'auto'))
  } else {
    assert.equal(jobs[1].watts, 35000)
    assert.equal(jobs[1].result, results[0].result)
    assert.deepEqual(jobs.map(j => j.mode), ['auto', 'paused', 'paused', 'auto', 'auto'])
    assert.ok(rows.some(r => r.phase === 'idle' && !r.result && r.mode === 'paused' && r.watts === candidate))
    assert.deepEqual(readings[0].rows, readings[2].rows, 'undo did not restore manual stream values')
    assert.deepEqual(readings[1].rows, readings[3].rows, 'redo did not restore the adopted stream values')
  }
}

async function readCase(root, candidate, reopened) {
  const cases = join(root, 'cases')
  const folders = (await readdir(cases, { withFileTypes: true }))
    .filter(e => e.isDirectory() && /^case-[0-9a-f]{32}$/.test(e.name))
  assert.equal(folders.length, 1)
  const dir = join(cases, folders[0].name)
  const record = JSON.parse(await readFile(join(dir, 'case.json'), 'utf8'))
  assert.equal(record.name, 'DS1-L 负荷分支')
  assert.equal(record.schemaVersion, 7)
  const { caseId, documentId, v0, versions, working, requirements } = record
  assert.equal(folders[0].name, 'case-' + caseId)
  assert.deepEqual(versions.map(v => v.number), reopened ? [1, 2, 3] : [1, 2])
  assert.deepEqual(versions.map(v => v.parentSnapshotId), reopened
    ? [v0.snapshotId, versions[0].snapshotId, versions[0].snapshotId] : [v0.snapshotId, versions[0].snapshotId])
  assert.equal(new Set([v0, ...versions].map(v => v.snapshotId)).size, 1 + versions.length)
  assert.equal(new Set(versions.map(v => v.sha256)).size, versions.length)
  assert.equal(working.baseSnapshotId, versions[1].snapshotId)
  assert.equal(working.sha256, versions[1].sha256)
  assert.deepEqual(working.reviewStreams, [])
  assert.deepEqual(requirements.package, {
    packageId: manifest.packageId, packageVersion: manifest.version,
    payloadFingerprint: manifest.hash, componentIds: [...manifest.componentIds].sort(),
  })
  const frozen = []
  let baseline
  for (const [i, version] of versions.entries()) {
    assert.equal(version.name, ['手动 35 kW', '反算 357 K', '手动 40 kW'][i])
    assert.deepEqual(version.requirements, requirements)
    assert.deepEqual(version.reviewStreams, [])
    assert.match(version.sha256, /^[a-f0-9]{64}$/)
    assert.match(version.layoutSha256, /^[a-f0-9]{64}$/)
    const text = await readFile(join(dir, 'work-' + version.sha256 + '.rfproj.json'), 'utf8')
    const layout = await readFile(join(dir, 'frozen-' + version.layoutSha256 + '.json'), 'utf8')
    assert.equal(digest(text), version.sha256)
    assert.equal(digest(layout), version.layoutSha256)
    const drawing = JSON.parse(layout)
    assert.deepEqual([drawing.caseId, drawing.documentId, drawing.projectSha256], [caseId, documentId, version.sha256])
    const p = JSON.parse(text)
    assert.equal(p.schemaVersion, 4)
    assert.equal(p.document.metadata.documentId, documentId)
    baseline ??= p.document
    assert.equal(p.document.revision, baseline.revision)
    assert.deepEqual(p.document.flowsheet, baseline.flowsheet)
    const { units, streams } = p.document.flowsheet
    const heater = Object.values(units).find(u => u.kind === 'heater')
    assert.equal(Object.keys(units).length, 4)
    assert.equal(Object.keys(streams).length, 5)
    assert.ok(Object.values(streams).every(s => s.phases.length === 0))
    assert.deepEqual(p.simulation.steadyStatePlan, {
      method: { id: 'radishflow.acyclic-pr76', version: 1 },
      pr76: { heatDutiesW: { [heater.id]: [35000, candidate, 40000][i] } },
    })
    frozen.push({ version, text, layout })
  }
  return { caseId, documentId, v0, frozen }
}

export async function verifyHeaterHistory(run, root) {
  const first = await run('heater_history')
  const candidate = first.readings.find(r => r.label === 'adopted')?.candidate
  assert.ok(candidate > 35000 && candidate < 40000 && !Number.isInteger(candidate))
  verifyTrace(first, candidate, false)
  const original = await readCase(root, candidate, false)
  const second = await run('heater_reopen')
  verifyTrace(second, candidate, true)
  const after = await readCase(root, candidate, true)
  const sibling = after.frozen.pop()
  assert.deepEqual(after, original, 'cold launch or branch edits changed the frozen V1/V2 inputs')
  assert.deepEqual(second.readings[0].rows, first.readings[1].rows, 'cold V2 stream values')
  assert.deepEqual(second.readings[1].rows, first.readings[0].rows, 'V1 stream values')
  assert.deepEqual(second.readings[3].rows, first.readings[1].rows, 'returned V2 stream values')
  const versions = [...original.frozen, sibling].map(({ version }) => version.sha256)
  console.log('heater history: 35 kW, 357 K target, 40 kW sibling, returned V2', { candidate, versions })
}
