// Independent disk audit of the v6 → v7 upgrade, branch protection and cold
// reopen. Paths are generated locally from validated digests and numbers.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readdir, readFile } from 'node:fs/promises'
import { join } from 'node:path'

const digest = bytes => createHash('sha256').update(bytes).digest('hex')
const file = (dir, name) => readFile(join(dir, name), 'utf8')
const layoutName = ({ generation, sha256 }) => 'layout-' + generation + '-' + sha256 + '.json'
const bodyName = sha => 'work-' + sha + '.rfproj.json'

function verifyTrace({ steps, rows }, reopen) {
  assert.deepEqual(steps, ['close', 'drained'])
  assert.ok(rows.every(r => r.outcome !== 'rejected'))
  const duties = reopen ? [35000] : [40000, 35000, 42000, 43000, 40000, 45000]
  const jobs = rows.filter(r => r.phase === 'solving')
  const receipts = rows.filter((r, i) => r.result && rows[i - 1]?.result !== r.result)
  assert.deepEqual(jobs.map(r => r.watts), duties)
  assert.deepEqual(receipts.map(r => r.watts), duties)
  assert.equal(new Set(jobs.map(r => r.run)).size, duties.length)
  assert.equal(new Set(receipts.map(r => r.result)).size, duties.length)
  assert.deepEqual(rows.filter(r => r.phase === 'verifying').map(r => r.run), jobs.map(r => r.run))
  for (const r of jobs) {
    assert.ok(r.run && r.mode === 'auto' && !r.result && r.bound && r.kelvin === 330)
    assert.deepEqual(r.checks, ['ready', 'ready', 'ready', 'ready'])
  }
  const reviewing = rows.filter(r => r.reviewingSaved && r.phase === 'idle')
  assert.ok(reviewing.every(r => !r.result && !r.run && r.mode === 'paused'))
  const ready = reviewing.filter((r, i) => r.canResume && !reviewing[i - 1]?.canResume)
  assert.deepEqual(ready.map(r => r.watts), reopen ? [35000] : [40000, 40000])
  assert.ok(ready.every(r => r.preflight === 'ready' && r.bound))
  const writes = rows.filter(r => r.phase === 'saving')
  assert.deepEqual(writes.map(r => r.watts), reopen ? [] : [40000, 35000, 42000, 43000, 45000, 45000])
  if (reopen) assert.ok(rows.every(r => !r.dirty && !r.layoutDirty))
}

async function verifyFiles(previous, origin) {
  const { directory: dir, digest: sha, body } = previous
  const old = JSON.parse(previous.index)
  const index = await file(dir, 'case.json')
  const record = JSON.parse(index)
  const { caseId, documentId, v0, working, versions } = record
  assert.equal(record.schemaVersion, 7)
  assert.deepEqual([caseId, documentId], [old.caseId, old.documentId])
  assert.deepEqual([v0.snapshotId, v0.sha256], [old.v0.snapshotId, old.v0.sha256])
  assert.deepEqual(record.requirements, old.requirements)
  assert.equal(await file(dir, 'v0.rfproj.json'), origin.initial)
  assert.equal(digest(origin.initial), v0.sha256)
  const archives = (await readdir(dir, { withFileTypes: true }))
    .filter(item => item.isDirectory() && /^v6-[a-f0-9]{64}$/.test(item.name))
  assert.equal(archives.length, 1)
  const backup = join(dir, archives[0].name)
  assert.equal(await file(backup, 'case.json'), previous.index)
  assert.equal(await file(backup, 'v0.rfproj.json'), origin.initial)
  assert.equal(await file(backup, bodyName(sha)), body)
  assert.equal(await file(backup, layoutName(old.working)), origin.layout)

  assert.deepEqual(versions.map(v => v.number), [1, 2, 3, 4, 5])
  assert.equal(new Set(versions.map(v => v.sha256)).size, 5)
  const id = [v0, ...versions].map(v => v.snapshotId)
  assert.equal(new Set(id).size, 6)
  assert.deepEqual(versions.map(v => v.parentSnapshotId), [id[0], id[1], id[2], id[3], id[1]])
  assert.equal(versions[0].sha256, sha, 'freezing the unmodified M07 body changed its bytes')
  assert.deepEqual(versions.filter(v => [1, 2, 5].includes(v.number)).map(v => [v.name, v.note]),
    [['基准负荷', 'M08 V1'], ['降低负荷', 'M08 V2'], ['从基准继续', 'M08 V5']])
  assert.equal(working.generation, 7)
  assert.equal(working.baseSnapshotId, id[2])
  assert.equal(working.sha256, versions[1].sha256)
  assert.deepEqual(working.reviewStreams, [])

  const source = JSON.parse(body)
  const heater = Object.values(source.document.flowsheet.units).find(u => u.kind === 'heater').id
  const layout = JSON.parse(origin.layout)
  const moved = structuredClone(layout.positions)
  moved[heater].x += 1
  const frozen = []
  for (const [i, version] of versions.entries()) {
    assert.deepEqual(version.requirements, old.requirements)
    assert.deepEqual(version.reviewStreams, [])
    assert.match(version.sha256, /^[a-f0-9]{64}$/)
    const bytes = await file(dir, bodyName(version.sha256))
    assert.equal(digest(bytes), version.sha256)
    const project = JSON.parse(bytes)
    assert.equal(project.schemaVersion, 4)
    assert.equal(project.document.metadata.documentId, documentId)
    assert.equal(project.document.revision, source.document.revision)
    assert.deepEqual(project.document.flowsheet, source.document.flowsheet)
    assert.deepEqual(project.simulation.steadyStatePlan, {
      method: source.simulation.steadyStatePlan.method,
      pr76: { heatDutiesW: { [heater]: [40000, 35000, 42000, 43000, 45000][i] } },
    })
    assert.match(version.layoutSha256, /^[a-f0-9]{64}$/)
    const drawing = await file(dir, 'frozen-' + version.layoutSha256 + '.json')
    assert.equal(digest(drawing), version.layoutSha256)
    const picture = JSON.parse(drawing)
    assert.equal(picture.kind, 'radishflow.local-case-layout')
    assert.equal(picture.schemaVersion, 1)
    // Both inputs protected by the first switch belong to generation 5.
    assert.equal(picture.generation, [2, 3, 5, 5, 6][i])
    assert.deepEqual([picture.caseId, picture.documentId, picture.projectSha256], [caseId, documentId, version.sha256])
    assert.deepEqual(picture.positions, i === 0 || i === 4 ? layout.positions : moved)
    assert.deepEqual(picture.viewport, layout.viewport)
    frozen.push([bytes, drawing])
  }
  const active = await file(dir, layoutName(working))
  assert.deepEqual(JSON.parse(active), { ...JSON.parse(frozen[1][1]), generation: working.generation })
  return { index, frozen, active }
}

export async function verifyModelHistory(run, previous) {
  const { working } = JSON.parse(previous.index)
  const origin = {
    initial: await file(previous.directory, 'v0.rfproj.json'),
    layout: await file(previous.directory, layoutName(working)),
  }
  verifyTrace(await run('history'), false)
  const snapshots = await verifyFiles(previous, origin)
  console.log('history verified V1–V5, protected saved and applied inputs, frozen layouts and v6 archive')
  verifyTrace(await run('history_reopen'), true)
  assert.deepEqual(await verifyFiles(previous, origin), snapshots, 'cold reopen modified the case')
  console.log('history_reopen verified V2 as working baseline, rebind and explicit resume, no disk changes')
}
