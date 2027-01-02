// Verify the two WebViews' displayed numbers and the independently read
// version tree. No path from a manifest or WebView is used as a file name.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { access, copyFile, readdir, readFile, writeFile } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const builtIn = new URL('../../../examples/automation/pr76-v17-synthetic/full-manifest.json', import.meta.url)
const manifest = JSON.parse(await readFile(builtIn, 'utf8'))
const digest = text => createHash('sha256').update(text).digest('hex')

function verifyTrace({ rows, steps, readings }, candidate, reopened, vapor, { frozen }) {
  assert.deepEqual(steps, ['close', 'drained'])
  assert.deepEqual(readings.map(r => r.label), reopened
    ? ['cold', 'baseline', 'sibling', 'returned'] : ['manual', 'adopted', 'undone', 'redone'])
  assert.ok(rows.every(r => r.outcome !== 'rejected' && r.outcome !== 'cancelled'))
  const solving = rows.filter(r => r.phase === 'solving')
  // Only the bounded trial may deliver multiple solving updates. Never
  // collapse duplicate formal starts or a trial that changed its run ID.
  const jobs = solving.filter((r, i) => {
    if (!vapor || reopened || i < 2 || r.run !== solving[1].run) return true
    assert.equal(solving[i - 1].run, r.run)
    assert.equal(r.watts, 35000)
    assert.equal(r.mode, 'paused')
    assert.equal(r.result, solving[1].result)
    return false
  })
  const formal = reopened ? jobs : jobs.filter((_, i) => i !== 1)
  const results = rows.filter((r, i) => r.result && r.result !== rows[i - 1]?.result)
  const duties = reopened ? [candidate, 35000, 40000, candidate] : [35000, candidate, 35000, candidate]
  assert.deepEqual(formal.map(r => r.watts), duties)
  assert.deepEqual(results.map(r => r.watts), duties)
  assert.deepEqual(results.map(r => r.result), readings.map(r => r.result))
  assert.equal(new Set(results.map(r => r.result)).size, 4)
  assert.deepEqual(rows.filter(r => r.phase === 'verifying').map(r => r.run), formal.map(r => r.run))
  assert.equal(new Set(jobs.map(j => j.run)).size, reopened ? 4 : 5)
  assert.ok(solving.every(j => j.run && !j.canResume && j.bound && j.kelvin === 330 && j.preflight === 'ready'))
  assert.ok(formal.every(j => !j.result))
  const saves = rows.flatMap((r, i) => r.phase === 'saving' ? [i] : [])
  assert.deepEqual(saves.map(i => rows[i].watts),
    reopened ? [candidate, 40000, 40000] : [35000, candidate, candidate])
  // The ordinary save already has the exact V2 body, before undo/redo
  // and before freezing. Continuing from V1 or V2 replaces the working copy.
  const versions = reopened ? [1, 3, 2] : [1, 2, 2]
  for (const [index, i] of saves.entries()) {
    const receipt = rows[i + 1]
    assert.equal(receipt.phase, 'idle')
    assert.equal(receipt.outcome, 'accepted')
    assert.equal(receipt.dirty, false)
    assert.equal(receipt.layoutDirty, false)
    assert.equal(receipt.sha256, frozen[versions[index] - 1].version.sha256)
    assert.equal(receipt.result, reopened && index !== 1 ? null : rows[i].result)
  }
  if (reopened) {
    const review = rows.filter(r => r.reviewingSaved && r.phase === 'idle')
    assert.ok(review.every(r => !r.run && !r.result && r.mode === 'paused'))
    const fresh = review.filter((r, i) => r.canResume && !review[i - 1]?.canResume)
    assert.deepEqual(fresh.map(r => r.watts), [candidate, 35000, candidate])
    assert.ok(fresh.every(r => r.bound && r.preflight === 'ready'))
    assert.ok(jobs.every(j => j.mode === 'auto'))
  } else {
    const placed = rows.findIndex(r => r.dirty)
    assert.ok(placed > 0 && rows[placed].layoutDirty)
    const blank = rows.slice(0, placed).filter(r => r.layoutDirty != null)
    assert.ok(blank.length && blank.every(r => r.layoutDirty === false), 'layout changed before first placement')
    if (vapor) {
      assert.ok(blank.every(r => r.positions === 0 && r.manualZoom === null && !r.canSave))
      assert.equal(rows[placed].layoutAction, 'place')
      assert.equal(rows[placed].positions, 1)
      assert.equal(rows[placed].manualZoom, null)
    }
    assert.equal(jobs[1].watts, 35000)
    assert.equal(jobs[1].result, results[0].result)
    assert.deepEqual(jobs.map(j => j.mode), ['auto', 'paused', 'paused', 'auto', 'auto'])
    assert.ok(rows.some(r => r.phase === 'idle' && !r.result && r.mode === 'paused' && r.watts === candidate))
    assert.deepEqual(readings[0].rows, readings[2].rows, 'undo did not restore manual stream values')
    assert.deepEqual(readings[1].rows, readings[3].rows, 'redo did not restore the adopted stream values')
  }
}

async function readCase(root, candidate, reopened, vapor) {
  const cases = join(root, 'cases')
  const folders = (await readdir(cases, { withFileTypes: true }))
    .filter(e => e.isDirectory() && /^case-[0-9a-f]{32}$/.test(e.name))
  assert.equal(folders.length, 1)
  const dir = join(cases, folders[0].name)
  const record = JSON.parse(await readFile(join(dir, 'case.json'), 'utf8'))
  assert.equal(record.name, vapor ? 'DS1-P 气量分支' : 'DS1-L 负荷分支')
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
    assert.equal(version.name, ['手动 35 kW', vapor ? '气量反算' : '反算 357 K', '手动 40 kW'][i])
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
    baseline ??= p
    assert.deepEqual(p.document, baseline.document)
    const { units, streams } = p.document.flowsheet
    const heater = Object.values(units).find(u => u.kind === 'heater')
    assert.equal(Object.keys(units).length, 4)
    assert.equal(Object.keys(streams).length, 5)
    assert.ok(Object.values(streams).every(s => s.phases.length === 0))
    assert.deepEqual(p.simulation.steadyStatePlan, {
      method: { id: 'radishflow.acyclic-pr76', version: 1 },
      pr76: { heatDutiesW: { [heater.id]: [35000, candidate, 40000][i] } },
    })
    assert.deepEqual(p, { ...baseline, simulation: { ...baseline.simulation, steadyStatePlan: p.simulation.steadyStatePlan } })
    frozen.push({ version, text, layout })
  }
  return { caseId, documentId, v0, frozen }
}

const cli = fileURLToPath(new URL('../../../target/cli/debug/radishflow-studio', import.meta.url))

// Run on the three files actually saved by the native host. Requests and
// package copies live outside the case library, in the disposable HOME.
async function replayVapor(root, saved, readings) {
  const home = dirname(root)
  const assets = ['full-manifest.json', 'full-payload.json']
  for (const file of assets) await copyFile(new URL(file, builtIn), join(home, file))
  const { caseId, documentId, frozen } = saved
  const indexFile = join(root, 'cases', 'case-' + caseId, 'case.json')
  const indexBytes = await readFile(indexFile)
  const gas = []
  for (const [i, { version, text }] of frozen.entries()) {
    const project = join(basename(root), 'cases', 'case-' + caseId, 'work-' + version.sha256 + '.rfproj.json')
    const request = join(home, 'execute-' + version.number + '.json')
    await writeFile(request, JSON.stringify({
      schema_version: 17, project,
      expected_project: { document_id: documentId, file_sha256: version.sha256 },
      property_package_manifest: assets[0], property_package_payload: assets[1],
      steps: [{ id: 'solve', action: { kind: 'run_pr76_flow' } }],
      queries: [{ id: 'result', query: { kind: 'results', scope: 'flow' } }],
    }), { flag: 'wx' })
    const reply = JSON.parse(execFileSync(cli, ['--headless', 'execute', request], {
      cwd: home, env: { ...process.env, HOME: home, CFFIXED_USER_HOME: home },
      encoding: 'utf8', timeout: 15_000, killSignal: 'SIGKILL',
    }))
    assert.equal(reply.project.document_id, documentId)
    assert.equal(reply.project.file_sha256, version.sha256)
    const flow = reply.queries[0].value
    assert.deepEqual(reply.steps[0].result, flow)
    assert.equal(flow.status, 'converged')
    assert.equal(flow.method, 'radishflow.acyclic-pr76/1')
    assert.equal(flow.property_package.payload_fingerprint, manifest.hash)
    const { units, streams } = JSON.parse(text).document.flowsheet
    const ids = Object.keys(streams).sort()
    assert.deepEqual(Object.keys(flow.streams).sort(), ids)
    const shown = new Map(readings[i].rows)
    assert.deepEqual([...shown.keys()].sort(), ids)
    for (const id of ids) {
      const fields = ['temperature_k', 'pressure_pa', 'total_molar_flow_mol_s', 'overall_molar_enthalpy_j_per_mol']
      for (const [index, key] of fields.entries()) {
        const actual = flow.streams[id][key]
        const expected = shown.get(id)[index]
        assert.ok(Number.isFinite(actual) && Math.abs(actual - expected) <= 1e-12 * Math.max(1, Math.abs(expected)),
          'V' + version.number + ' ' + id + ' ' + key + ': ' + actual + ' vs ' + expected)
      }
    }
    const drum = Object.values(units).find(u => u.kind === 'flash_drum')
    const at = name => flow.streams[drum.ports.find(p => p.name === name).stream_id].total_molar_flow_mol_s
    assert.ok(Math.abs(at('vapor') + at('liquid') - at('inlet')) <= 1e-10)
    gas.push(at('vapor'))
    assert.equal(await readFile(join(home, project), 'utf8'), text)
    assert.deepEqual(await readFile(indexFile), indexBytes)
  }
  assert.ok(gas[0] < 5 - 1e-8 && Math.abs(gas[1] - 5) <= 1e-8 && gas[2] > 5 + 1e-8)
  console.log('v17 vapor flows (mol/s), V1 through V3', gas)
}

export async function verifyHeaterHistory(run, root, vapor) {
  if (vapor) await access(cli)
  const first = await run(vapor ? 'vapor_history' : 'heater_history')
  const candidate = first.readings.find(r => r.label === 'adopted')?.candidate
  assert.ok(candidate > 35000 && candidate < 40000 && !Number.isInteger(candidate))
  if (vapor) assert.ok(Math.abs(candidate - 38160.353089) < 0.001)
  const original = await readCase(root, candidate, false, vapor)
  verifyTrace(first, candidate, false, vapor, original)
  const second = await run(vapor ? 'vapor_reopen' : 'heater_reopen')
  const after = await readCase(root, candidate, true, vapor)
  verifyTrace(second, candidate, true, vapor, after)
  assert.deepEqual({ ...after, frozen: after.frozen.slice(0, 2) }, original,
    'cold launch or branch edits changed the frozen V1/V2 inputs')
  assert.deepEqual(second.readings[0].rows, first.readings[1].rows, 'cold V2 stream values')
  assert.deepEqual(second.readings[1].rows, first.readings[0].rows, 'V1 stream values')
  assert.deepEqual(second.readings[3].rows, first.readings[1].rows, 'returned V2 stream values')
  if (vapor) {
    await replayVapor(root, after, [first.readings[0], first.readings[1], second.readings[2]])
    assert.deepEqual(await readCase(root, candidate, true, vapor), after)
  }
  const versions = after.frozen.map(({ version }) => version.sha256)
  console.log(vapor ? 'vapor history, 5 mol/s target' : 'heater history, 357 K target',
    '35 kW, 40 kW sibling, returned V2', { candidate, versions })
}
