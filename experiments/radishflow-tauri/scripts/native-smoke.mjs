import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import assert from 'node:assert/strict'
import { mkdir, mkdtempDisposable, readdir, readFile, realpath } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

if (process.platform !== 'darwin') throw Error('macOS required')
const binary = fileURLToPath(new URL('../src-tauri/target/debug/radishflow-tauri', import.meta.url))
const parent = await realpath(tmpdir())
await using home = await mkdtempDisposable(join(parent, 'radishflow-smoke-'))

function verifySaves(rows, inputs) {
  const saves = rows.flatMap((r, i) => r.phase === 'saving' ? [i] : [])
  assert.deepEqual(saves.map(i => [rows[i].watts, rows[i].kelvin]), inputs)
  for (const i of saves) {
    const before = rows[i]
    const after = rows[i + 1]
    assert.ok(before.dirty && after.phase === 'idle' && !after.dirty && after.outcome === 'accepted')
    assert.match(after.sha256, /^[a-f0-9]{64}$/)
    assert.notEqual(after.sha256, before.sha256)
    assert.equal(after.result, before.result)
    assert.equal(!!after.result, before.kelvin !== 299)
  }
}

function verifyWorkflow(rows, stage) {
  const failure = stage === 'failure'
  const inputs = [[35000, 330], failure ? [35000, 299] : [40000, 330], [35000, 330]]
  const saves = failure ? inputs.slice(1) : inputs.slice()
  if (!failure) inputs.push([40000, 330], [35000, 330])
  const launches = rows.filter(r => r.phase === 'solving')
  assert.deepEqual(launches.map(r => [r.watts, r.kelvin]), inputs)
  assert.equal(new Set(launches.map(r => r.run)).size, inputs.length)
  const verifying = rows.filter(r => r.phase === 'verifying')
  assert.deepEqual(verifying.map(r => r.run), launches.map(r => r.run))
  assert.ok([...launches, ...verifying].every(r => r.run && r.bound && !r.result))
  const publications = rows.filter((r, i) => r.result && r.result !== rows[i - 1]?.result)
  assert.deepEqual(publications.map(r => [r.watts, r.kelvin]), inputs.filter(([, k]) => k !== 299))
  assert.equal(new Set(publications.map(r => r.result)).size, publications.length)
  verifySaves(rows, saves)
  assert.deepEqual(rows.filter(r => r.outcome === 'rejected').map(r => r.diagnostic),
    failure ? [] : ['studio.pr76.unit_switch'])
  console.log(stage, 'launches', launches.length, 'results', publications.length, 'saves', saves.length)
}

function verifyCancellation(rows, stage) {
  verifySaves(rows, [[35000, 330]])
  const running = rows.filter(r => r.run)
  const ids = [...new Set(running.map(r => r.run))]
  assert.equal(ids.length, 3, 'initial, cancelled, latest')
  for (const [i, watts] of [35000, 39000, 40000].entries()) {
    const seen = running.filter(r => r.run === ids[i])
    assert.ok(seen.every(r => r.watts === watts && r.bound && !r.result && !r.canResume))
    const phases = i === 1 && stage === 'solving' ? ['solving'] : ['solving', 'verifying']
    assert.deepEqual(seen.map(r => r.phase), phases)
  }
  const start = rows.findIndex(r => r.run === ids[1])
  const finish = rows.findIndex(r => r.run === ids[2])
  assert.ok(start > 0 && finish > start)
  const old = rows.slice(start, finish)
  assert.ok(old.every(r => !r.result && r.bound))
  const draining = old.filter(r => r.phase === 'draining')
  assert.deepEqual([...new Set(draining.map(r => r.watts))], [39000, 30000, 40000])
  assert.ok(draining.every(r => !r.run && !r.canResume && r.mode === 'paused'))
  const collected = old.filter(r => r.phase === 'idle')
  assert.equal(collected.length, 1)
  assert.equal(collected[0].outcome, 'cancelled')
  assert.equal(collected[0].mode, 'paused')
  assert.ok(collected[0].canResume && !collected[0].run)
  assert.equal(collected[0].watts, 40000)
  assert.equal(new Set(rows.filter(r => r.result).map(r => r.result)).size, 2)
  console.log(stage, 'cancelled and collected, latest 40 kW resumed once')
}

async function run(stage) {
  const child = spawn(binary, [], {
    env: {
      ...process.env, HOME: home.path, CFFIXED_USER_HOME: home.path, TMPDIR: parent,
      RADISHFLOW_NATIVE_SMOKE: '1', RADISHFLOW_SMOKE_STAGE: stage,
    },
    stdio: ['ignore', 'inherit', 'pipe'],
    timeout: 45_000,
    killSignal: 'SIGKILL',
  })
  let log = ''
  child.stderr.setEncoding('utf8').on('data', data => {
    log += data
    process.stderr.write(data)
  })
  const [code, signal] = await once(child, 'close')
  assert.equal(code, 0, 'native host failed or timed out: ' + signal)
  assert.doesNotMatch(log, /rf-smoke:error/)
  assert.equal((log.match(/\bRejected\b/g) ?? []).length, stage === 'workflow' ? 1 : 0)
  const rows = [...log.matchAll(/^\[native-run\] (.+)$/gm)].map(m => JSON.parse(m[1]))
  const steps = [...log.matchAll(/^\[native-smoke\] (?:rf-smoke:)?(\w+)$/gm)].map(m => m[1])
  return { rows, steps }
}

for (const stage of ['feed', 'workflow', 'failure', 'solving', 'verifying']) {
  const { rows, steps } = await run(stage)
  if (stage === 'feed') {
    assert.deepEqual(steps, ['close', 'drained'])
    const launches = rows.filter(r => r.phase === 'solving')
    assert.deepEqual(launches.map(r => r.kelvin), [330, 331, 330, 331])
    assert.equal(new Set(launches.map(r => r.run)).size, 4)
    const publications = rows.filter((r, i) => r.result && r.result !== rows[i - 1]?.result)
    assert.equal(new Set(publications.map(r => r.result)).size, 4)
    assert.equal(rows.filter(r => r.phase === 'saving').length, 1)
    console.log('feed: grouped edits, S-01, undo and managed reopen verified')
    continue
  }
  if (stage === 'workflow' || stage === 'failure') {
    assert.deepEqual(steps, ['close', 'drained'])
    verifyWorkflow(rows, stage)
    continue
  }
  assert.deepEqual(steps, ['denied', 'saved', 'reconnected', 'resumed', 'close', 'returned', 'close', 'drained'])
  verifyCancellation(rows, stage)
}

// Read both cases from disk independently of the scan performed by the
// next host. No path, even for a project body, comes from a manifest.
async function readLibrary() {
  const root = join(home.path, 'm02', 'cases')
  const cases = (await readdir(root, { withFileTypes: true }))
    .filter(item => item.isDirectory() && /^case-[0-9a-f]{32}$/.test(item.name))
  assert.equal(cases.length, 2)
  const records = new Map()
  for (const { name } of cases) {
    const index = await readFile(join(root, name, 'case.json'), 'utf8')
    const body = await readFile(join(root, name, 'v0.rfproj.json'), 'utf8')
    const { caseId, working, schemaVersion, v0 } = JSON.parse(index)
    assert.equal(name, 'case-' + caseId)
    assert.equal(v0.number, 0)
    assert.equal(working.generation, 0)
    assert.equal(working.baseSnapshotId, v0.snapshotId)
    assert.equal(working.sha256, v0.sha256)
    assert.equal(v0.sha256, createHash('sha256').update(body).digest('hex'))
    const project = JSON.parse(body)
    assert.equal(project.schemaVersion, 4)
    if (schemaVersion === 5) {
      const { thermo, components, units, streams } = project.document.flowsheet
      assert.equal(thermo, undefined)
      assert.deepEqual([components, units, streams], [{}, {}, {}])
      assert.deepEqual(project.simulation.steadyStatePlan.pr76.heatDutiesW, {})
    }
    records.set(schemaVersion, { index, body, sha256: v0.sha256 })
  }
  assert.ok(records.has(1) && records.has(5), 'template and blank case must coexist')
  return records
}

await mkdir(join(home.path, 'm02'), { mode: 0o700 })
let saved
for (const stage of ['blank', 'reopen']) {
  const { rows, steps } = await run(stage)
  assert.deepEqual(steps, ['close', 'drained'])
  assert.ok(rows.every(r => ['opening', 'idle', 'closed'].includes(r.phase) &&
    !r.run && !r.canResume && !r.result && !r.bound && !r.dirty && r.outcome !== 'rejected'))
  const records = await readLibrary()
  if (saved) assert.deepEqual(records, saved, 'cold reopen rewrote the library')
  saved = records
  const blank = rows.filter(r => r.sha256 === records.get(5).sha256 && r.phase === 'idle')
  assert.ok(blank.some(r => r.reviewingSaved && r.mode === 'paused'))
  assert.ok(blank.every(r => !r.canSelectPackage && r.watts === null && r.kelvin === null))
  console.log(stage, 'blank v4 and example preserved, no package selection or solver launch')
}
