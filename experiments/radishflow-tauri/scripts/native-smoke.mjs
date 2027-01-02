import { spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { once } from 'node:events'
import assert from 'node:assert/strict'
import { mkdir, mkdtempDisposable, readdir, readFile, realpath } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { verifyModelHistory } from './native-smoke-history.mjs'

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
  const drawings = [...log.matchAll(/^\[native-smoke\] rf-smoke:drawing (.+)$/gm)].map(m => JSON.parse(m[1]))
  if (stage === 'blank_layout') {
    const inputs = [...log.matchAll(/^\[native-smoke\] rf-smoke:canvas (.+)$/gm)].map(m => m[1])
    assert.deepEqual(inputs, ['1 script wheel', '2 script wheel', '3 script click'],
      'unexpected input during the controlled blank layout check')
  }
  if (['heater_history', 'heater_reopen', 'vapor_history', 'vapor_reopen'].includes(stage)) {
    const readings = [...log.matchAll(/^\[native-smoke\] rf-smoke:heater (.+)$/gm)].map(m => JSON.parse(m[1]))
    return { rows, steps, readings }
  }
  return { rows, steps, drawings }
}

// This focused run owns a separate temporary HOME and must never fall
// through into the full suite (in particular, on a misspelled argument).
if (process.argv[2] === '--compare') {
  assert.deepEqual(process.argv.slice(2), ['--compare'])
  await mkdir(join(home.path, 'm02'), { mode: 0o700 })
  const { rows, steps } = await run('compare')
  assert.deepEqual(steps, ['close', 'drained'])
  const runs = rows.filter(r => r.phase === 'solving')
  assert.deepEqual(runs.map(r => r.watts), [35000, 180000])
  assert.equal(new Set(runs.map(r => r.run)).size, 2)
  assert.equal(new Set(rows.filter(r => r.result).map(r => r.result)).size, 2)
  assert.ok(!rows.some(r => r.phase === 'saving' || r.outcome === 'rejected'))
  console.log('compare: physical outlets, switch, swap, return, withdrawal and absent liquid verified')
  await home.remove()
  process.exit()
}
if (process.argv[2] === '--variables') {
  assert.deepEqual(process.argv.slice(2), ['--variables'])
  await mkdir(join(home.path, 'm02'), { mode: 0o700 })
  const { rows, steps } = await run('variables')
  assert.deepEqual(steps, ['close', 'drained'])
  const runs = rows.filter(r => r.phase === 'solving')
  assert.deepEqual(runs.map(r => r.watts), [35000, 180000, 0.035])
  assert.equal(new Set(runs.map(r => r.run)).size, 3)
  assert.equal(new Set(rows.filter(r => r.result).map(r => r.result)).size, 3)
  assert.ok(!rows.some(r => r.phase === 'saving' || r.outcome === 'rejected'))
  console.log('variables: input, balance, table, draft, withdrawal, absent product, composition and tiny flow verified')
  await home.remove()
  process.exit()
}
if (process.argv[2] === '--blank-layout') {
  assert.deepEqual(process.argv.slice(2), ['--blank-layout'])
  await mkdir(join(home.path, 'm02'), { mode: 0o700 })
  const { rows, steps } = await run('blank_layout')
  assert.deepEqual(steps, ['close', 'drained'])
  assert.ok(rows.every(r => r.outcome === 'accepted' && !r.run && !r.result && !r.dirty && !r.canUndo))
  assert.ok(!rows.some(r => r.phase === 'saving'))
  assert.deepEqual(rows.map(r => r.layoutAction).filter(Boolean), ['create_blank', 'manual', 'fit'])
  const active = rows.filter(r => r.positions != null)
  assert.ok(active.every(r => r.positions === 0 && r.preflight === 'missing'))
  const initial = active[0]
  assert.match(initial.sha256, /^[a-f0-9]{64}$/)
  assert.ok(active.every(r => r.sha256 === initial.sha256))
  assert.deepEqual(active.map(r => [r.layoutAction, r.manualZoom, r.layoutDirty, r.canSave]), [
    [null, null, false, false], ['manual', 3, true, true], ['fit', null, false, false],
  ])
  console.log('blank layout: clean startup, wheel to 300%, fit restored clean V0 without saving')
  await home.remove()
  process.exit()
}
if (['--heater-history', '--vapor-history'].includes(process.argv[2])) {
  const vapor = process.argv[2] === '--vapor-history'
  assert.deepEqual(process.argv.slice(2), [vapor ? '--vapor-history' : '--heater-history'])
  const { verifyHeaterHistory } = await import('./native-smoke-heater-history.mjs')
  const root = join(home.path, 'm02')
  await mkdir(root, { mode: 0o700 })
  await verifyHeaterHistory(run, root, vapor)
  await home.remove()
  process.exit()
}
if (process.argv.length > 2) {
  const vapor = process.argv[2] === '--vapor'
  assert.deepEqual(process.argv.slice(2), [vapor ? '--vapor' : '--heater'])
  await mkdir(join(home.path, 'm02'), { mode: 0o700 })
  const { rows, steps } = await run(vapor ? 'vapor' : 'heater')
  assert.deepEqual(steps, ['reconnected', 'close', 'drained'])
  const solving = rows.filter(r => r.phase === 'solving')
  // Progress deltas reuse the same trial ID, result and unchanged duty.
  const jobs = vapor ? solving.filter((r, i) => r.run !== solving[i - 1]?.run) : solving
  if (vapor) {
    assert.ok(solving.every(r => r.run && r.bound && !r.canResume && r.kelvin === 330))
    assert.ok(!rows.some(r => r.outcome === 'rejected'))
  }
  assert.equal(jobs.length, 4, 'initial, cancelled trial, retried trial, explicit forward')
  const [initial, cancelled, trial, forward] = jobs
  assert.equal(new Set(jobs.map(j => j.run)).size, 4)
  assert.ok(jobs.every(j => j.run && !j.canResume && j.bound && j.kelvin === 330))
  assert.ok(!initial.result && initial.mode === 'auto' && initial.watts === 35000)
  assert.ok(cancelled.result && [cancelled, trial].every(j =>
    j.mode === 'paused' && j.watts === initial.watts && j.result === cancelled.result))
  assert.ok(!forward.result && forward.mode === 'paused' && forward.watts > 35000 && forward.watts < 40000)
  if (vapor) {
    assert.ok(Math.abs(forward.watts - 38160.353089) < 0.001)
    for (const r of solving.filter(r => r.run === cancelled.run || r.run === trial.run)) {
      assert.ok(r.watts === 35000 && r.result === cancelled.result && r.mode === 'paused')
    }
  }
  assert.deepEqual(rows.filter(r => r.phase === 'verifying').map(r => r.run), [initial.run, forward.run])
  const draining = rows.filter(r => r.phase === 'draining')
  assert.ok(draining.length && draining.every(r => !r.run && !r.canResume &&
    r.mode === 'paused' && r.result === cancelled.result))
  assert.ok(rows.slice(rows.indexOf(cancelled), rows.indexOf(trial)).some(r => r.outcome === 'cancelled'))
  const adoption = rows.slice(rows.indexOf(trial), rows.indexOf(forward))
  assert.ok(adoption.some(r => r.phase === 'idle' && !r.result && r.watts === forward.watts && r.mode === 'paused'))
  const results = [...new Set(rows.map(r => r.result).filter(Boolean))]
  assert.equal(results.length, 2, 'trial or resume published extra results')
  assert.equal(results[0], cancelled.result)
  const after = rows.slice(rows.indexOf(forward))
  assert.ok(after.some(r => r.mode === 'paused' && r.result === results[1] && r.watts === forward.watts))
  assert.ok(after.some(r => r.mode === 'auto' && r.result === results[1] && r.watts === forward.watts))
  assert.ok(!rows.some(r => r.phase === 'saving'), 'implicit save')
  await home.remove()
  console.log(vapor ? 'vapor' : 'heater', 'cancellation, preview, adoption, explicit forward, resume and reconnect verified')
  process.exit()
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
    records.set(schemaVersion, { index, body, sha256: v0.sha256, directory: join(root, name) })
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
  assert.ok(blank.some(r => r.canSelectPackage))
  assert.ok(blank.every(r => r.canSelectPackage === !r.closing && r.watts === null && r.kelvin === null))
  console.log(stage, 'blank v4 and example preserved, no package selection or solver launch')
}

// Two fresh hosts exercise a combined save and a layout-only save. The
// v5 case inherited from the previous two launches still has its original V0.
async function readModel({ directory, body: initial }, generation = 1, schema = 5) {
  const index = await readFile(join(directory, 'case.json'), 'utf8')
  const { schemaVersion, caseId, documentId, working, v0 } = JSON.parse(index)
  assert.equal(schemaVersion, schema)
  assert.equal(working.generation, generation)
  assert.equal(working.baseSnapshotId, v0.snapshotId)
  assert.equal(await readFile(join(directory, 'v0.rfproj.json'), 'utf8'), initial)
  assert.equal(v0.sha256, createHash('sha256').update(initial).digest('hex'))
  const digest = working.sha256
  assert.match(digest, /^[0-9a-f]{64}$/)
  const body = await readFile(join(directory, 'work-' + digest + '.rfproj.json'), 'utf8')
  assert.equal(createHash('sha256').update(body).digest('hex'), digest)
  const project = JSON.parse(body)
  assert.equal(project.schemaVersion, 4)
  assert.equal(project.document.metadata.documentId, documentId)
  const { units, streams, components, thermo } = project.document.flowsheet
  assert.deepEqual(Object.values(units).map(u => u.kind).sort(), ['feed', 'feed', 'flash_drum', 'heater', 'valve'])
  if (generation === 1) assert.deepEqual(streams, {})
  if (schema === 5) assert.deepEqual([components, thermo], [{}, undefined])
  const layoutBytes = await readFile(join(directory, 'layout-' + generation + '-' + digest + '.json'), 'utf8')
  const layout = JSON.parse(layoutBytes)
  assert.equal(layout.kind, 'radishflow.local-case-layout')
  assert.equal(layout.schemaVersion, 1)
  assert.equal(layout.generation, generation)
  assert.equal(layout.projectSha256, digest)
  assert.equal(layout.caseId, caseId)
  assert.equal(layout.documentId, documentId)
  assert.deepEqual(Object.keys(layout.positions).sort(), Object.keys(units).sort())
  assert.ok(layout.viewport.zoom > 1)
  return { index, body, digest, units, streams, layout, layoutBytes }
}

function closeEnough(a, b) {
  assert.ok(Number.isFinite(a) && Number.isFinite(b) && Math.abs(a - b) < 1e-6, a + ' != ' + b)
}

function checkDrawing({ items, viewport }, { units, layout }) {
  assert.deepEqual(items.map(item => item.id).sort(), Object.keys(units).sort())
  assert.equal(new Set(items.map(item => item.x + ',' + item.y)).size, items.length)
  for (const item of items) {
    const unit = units[item.id]
    assert.equal(item.kind, unit.kind)
    assert.ok(unit.ports.length && unit.ports.every(p => p.kind === 'material' && p.stream_id == null))
    assert.deepEqual(item.ports, unit.ports.map(p => p.name + '/' + p.direction).sort())
    closeEnough(item.x, layout.positions[item.id].x)
    closeEnough(item.y, layout.positions[item.id].y)
  }
  for (const key of ['zoom', 'x', 'y']) closeEnough(viewport[key], layout.viewport[key])
}

function checkUnconfigured(rows) {
  const model = rows.filter(r => r.layoutDirty != null)
  assert.ok(model.some(r => r.canSelectPackage))
  for (const r of model) {
    assert.equal(r.canSelectPackage, r.phase === 'idle' && !r.closing && !r.topologyReview)
  }
}

let first
for (const stage of ['layout', 'restore']) {
  const { rows, steps, drawings } = await run(stage)
  assert.deepEqual(steps, ['close', 'drained'])
  assert.equal(drawings.length, 1)
  assert.ok(rows.every(r => ['opening', 'idle', 'saving', 'closed'].includes(r.phase) &&
    !r.run && !r.canResume && !r.result && !r.bound && r.outcome !== 'rejected'))
  checkUnconfigured(rows)
  const model = await readModel(saved.get(5))
  const writes = rows.filter(r => r.phase === 'saving')
  assert.equal(writes.length, 1)
  assert.equal(writes[0].dirty, stage === 'layout')
  assert.equal(writes[0].layoutDirty, true)
  assert.ok(rows.some(r => r.phase === 'idle' && !r.dirty && !r.layoutDirty && r.sha256 === model.digest))
  if (stage === 'layout') {
    checkDrawing(drawings[0], model)
    first = model
    console.log('layout placement cancelled, five units and ports checked after undo, drag and zoom saved')
  } else {
    checkDrawing(drawings[0], first)
    assert.equal(model.index, first.index)
    assert.equal(model.body, first.body)
    assert.ok(rows.every(r => !r.dirty))
    const expected = structuredClone(first.layout)
    const id = Object.keys(first.units).find(id => first.units[id].kind === 'heater')
    const moved = model.layout.positions[id]
    closeEnough(moved.x, expected.positions[id].x + 36 / expected.viewport.zoom)
    closeEnough(moved.y, expected.positions[id].y + 48 / expected.viewport.zoom)
    expected.positions[id] = moved
    assert.deepEqual(model.layout, expected)
    console.log('restore camera and positions matched, layout-only save preserved case and project bytes')
  }
}

// The v5 case now has five placed units and a manually adjusted viewport.
// Resolve every binding independently from the saved v4 body, never by tag.
function checkNetwork(model, drawing, partial) {
  const { units, streams, layout } = model
  const ids = Object.keys(streams).sort()
  assert.equal(ids.length, partial ? 3 : 5)
  assert.deepEqual(drawing.ids, ids)
  const ports = []
  const bound = []
  for (const [id, u] of Object.entries(units)) {
    for (const p of u.ports) {
      assert.equal(p.kind, 'material')
      if (p.stream_id != null) {
        assert.ok(ids.includes(p.stream_id))
        bound.push(p.stream_id)
      }
      ports.push([id, p.name, p.stream_id ?? null])
    }
  }
  assert.deepEqual(drawing.ports.sort(), ports.sort())
  for (const [id, s] of Object.entries(streams)) {
    assert.equal(s.id, id)
    assert.deepEqual([s.overall_mole_fractions, s.phases], [{}, []])
  }
  const byKind = kind => Object.keys(units).filter(id => units[id].kind === kind)
  const [feed, other] = byKind('feed').sort((a, b) => layout.positions[a].y - layout.positions[b].y)
  const [heater] = byKind('heater')
  const [valve] = byKind('valve')
  const [flash] = byKind('flash_drum')
  const at = (id, port) => units[id].ports.find(p => p.name === port).stream_id
  const first = at(feed, 'outlet')
  const second = at(heater, 'outlet')
  assert.equal(at(other, 'outlet'), null)
  assert.ok(first && second && first !== second)
  assert.equal(at(heater, 'inlet'), first)
  assert.equal(at(valve, 'inlet'), second)
  if (partial) {
    assert.equal(bound.length, 4)
    return [first, second, ids.find(id => !bound.includes(id))]
  }
  const third = at(valve, 'outlet')
  assert.equal(at(flash, 'inlet'), third)
  assert.equal(bound.length, 8)
  assert.deepEqual([first, second, third, at(flash, 'vapor'), at(flash, 'liquid')].sort(), ids)
  return [first, second, third]
}

const blank = saved.get(5)
const example = saved.get(1)
const placed = await readModel(blank)
let previous = placed
let partialIds
for (const stage of ['connect', 'complete', 'topology']) {
  const { rows, steps, drawings } = await run(stage)
  assert.deepEqual(steps, ['close', 'drained'])
  assert.equal(drawings.length, 1)
  assert.ok(rows.every(r => ['opening', 'idle', 'saving', 'closed'].includes(r.phase) &&
    !r.run && !r.canResume && !r.result && !r.bound && r.outcome !== 'rejected'))
  checkUnconfigured(rows)
  assert.ok(rows.every(r => r.kelvin === null), 'unconfigured feed exposed constructor values')
  assert.ok(rows.some(r => r.phase === 'idle' && r.sha256 === previous.digest && !r.dirty &&
    r.reviewingSaved && !r.layoutDirty && r.mode === 'paused'))
  const model = await readModel(blank, stage === 'connect' ? 2 : 3)
  const writes = rows.filter(r => r.phase === 'saving')
  if (stage === 'topology') {
    assert.equal(writes.length, 0)
    assert.ok(rows.some(r => r.dirty && r.layoutDirty), 'device removal should dirty the layout')
    assert.deepEqual(model, previous, 'discard changed project, manifest or layout')
  } else {
    assert.equal(writes.length, 1)
    assert.ok(writes[0].dirty && !writes[0].layoutDirty)
    assert.notEqual(model.digest, previous.digest)
    assert.ok(rows.some(r => r.phase === 'idle' && !r.dirty && !r.layoutDirty && r.sha256 === model.digest))
  }
  assert.deepEqual(model.layout.positions, placed.layout.positions)
  assert.deepEqual(model.layout.viewport, placed.layout.viewport)
  assert.equal(await readFile(join(example.directory, 'case.json'), 'utf8'), example.index)
  assert.equal(await readFile(join(example.directory, 'v0.rfproj.json'), 'utf8'), example.body)
  const ids = checkNetwork(model, drawings[0], stage === 'connect')
  if (stage === 'connect') partialIds = ids
  else assert.deepEqual(ids, partialIds, 'completing the disconnected stream changed its identity')
  previous = model
  console.log(stage, 'verified', Object.keys(model.streams).length, 'streams and all bindings, no run or layout drift')
}

// Read the old v5 archive and the declared v6 dependency without relying on
// the workbench's file loader. Validate the actual stream and both endpoints.
const builtIn = JSON.parse(await readFile(
  new URL('../../../examples/automation/pr76-v17-synthetic/full-manifest.json', import.meta.url), 'utf8'))
const v5 = previous
const [original, replacement] = Object.keys(v5.units).filter(id => v5.units[id].kind === 'feed')
  .sort((a, b) => v5.layout.positions[a].y - v5.layout.positions[b].y)
const inlet = v5.units[original].ports[0].stream_id

async function verifyBasis(model, stage) {
  const archives = (await readdir(blank.directory, { withFileTypes: true }))
    .filter(item => item.isDirectory() && /^v5-[0-9a-f]{64}$/.test(item.name))
  assert.equal(archives.length, 1)
  const archive = { ...blank, directory: join(blank.directory, archives[0].name) }
  assert.deepEqual(await readModel(archive, 3), v5, 'upgrade lost the v5 manifest, project or layout')
  assert.equal(await readFile(join(example.directory, 'case.json'), 'utf8'), example.index)
  assert.equal(await readFile(join(example.directory, 'v0.rfproj.json'), 'utf8'), example.body)

  const record = JSON.parse(model.index)
  const before = JSON.parse(v5.index)
  assert.deepEqual(record.v0, before.v0)
  assert.equal(record.caseId, before.caseId)
  assert.equal(record.documentId, before.documentId)
  assert.deepEqual(record.requirements.package, {
    packageId: builtIn.packageId, packageVersion: builtIn.version,
    payloadFingerprint: builtIn.hash, componentIds: ['comp-a', 'comp-b'],
  })
  assert.deepEqual(record.working.reviewStreams, stage === 'source' ? [inlet] : [])
  const { components, thermo, units, streams } = JSON.parse(model.body).document.flowsheet
  assert.equal(thermo.property_package_id, builtIn.packageId)
  assert.deepEqual(Object.keys(components).sort(), ['comp-a', 'comp-b'])
  assert.deepEqual(model.layout.positions, v5.layout.positions)
  assert.deepEqual(model.layout.viewport, v5.layout.viewport)
  const expected = structuredClone(v5.units)
  if (stage !== 'basis') {
    expected[original].ports[0].stream_id = null
    expected[replacement].ports[0].stream_id = inlet
  }
  for (const [id, unit] of Object.entries(units)) assert.deepEqual(unit.ports, expected[id].ports)
  const inputs = structuredClone(v5.streams)
  Object.assign(inputs[inlet], {
    temperature_k: 330, pressure_pa: 4800000, total_molar_flow_mol_s: 11,
    overall_mole_fractions: { 'comp-a': 1, 'comp-b': 0 },
  })
  assert.deepEqual(streams, inputs)
}

for (const [stage, generation] of [['basis', 4], ['source', 5], ['review', 6]]) {
  const { rows, steps } = await run(stage)
  assert.deepEqual(steps, ['close', 'drained'])
  assert.ok(rows.every(r => ['opening', 'idle', 'picking', 'checking', 'confirming', 'saving', 'closed'].includes(r.phase) &&
    !r.run && !r.canResume && !r.result && !r.layoutDirty && r.outcome !== 'rejected'))
  const opened = rows.find(r => r.phase === 'idle' && r.sha256 === previous.digest)
  assert.ok(opened && !opened.bound && !opened.dirty && opened.reviewingSaved && opened.canSelectPackage)
  assert.equal(opened.reviews, stage === 'review' ? 1 : 0)
  const confirmed = rows.filter(r => r.phase === 'confirming')
  assert.equal(confirmed.length, 1)
  assert.equal(confirmed[0].kelvin, stage === 'basis' ? null : 330)
  const bound = rows.find(r => r.phase === 'idle' && r.bound)
  assert.ok(bound && bound.dirty === (stage === 'basis'))
  assert.equal(bound.preflight, 'unsupported')
  assert.deepEqual(bound.checks, ['unsupported', 'ready', 'ready', 'ready'], 'component subset qualified for execution')
  assert.equal(bound.kelvin, stage === 'basis' ? null : 330, 'constructor defaults leaked as feed inputs')
  assert.equal(rows.filter((r, i) => r.upgrade && !rows[i - 1]?.upgrade).length, stage === 'basis' ? 2 : 0)
  const writes = rows.filter(r => r.phase === 'saving')
  assert.equal(writes.length, 1, 'each stage must publish once, even after cancelled upgrade')
  assert.ok(writes[0].bound && writes[0].dirty && writes[0].kelvin === 330)
  const model = await readModel(blank, generation, 6)
  await verifyBasis(model, stage)
  if (stage === 'review') assert.equal(model.body, previous.body, 'same-value review rewrote the project')
  else assert.notEqual(model.digest, previous.digest)
  assert.ok(rows.some(r => r.phase === 'idle' && !r.dirty && r.sha256 === model.digest &&
    r.bound && r.reviews === (stage === 'source' ? 1 : 0)))
  previous = model
  console.log(stage, 'v6 generation', generation, 'verified composition, owner, v5 backup and layout, no run')
}

// M06 uses a new blank case without selecting a property package. Read the
// formal SI parameters and the plan independently of the rendered inspector.
async function readEquipment() {
  const root = join(home.path, 'm02', 'cases')
  const dirs = (await readdir(root, { withFileTypes: true }))
    .filter(item => item.isDirectory() && /^case-[0-9a-f]{32}$/.test(item.name))
    .map(item => join(root, item.name))
    .filter(dir => dir !== blank.directory && dir !== example.directory)
  assert.equal(dirs.length, 1)
  const index = await readFile(join(dirs[0], 'case.json'), 'utf8')
  const { schemaVersion, v0, working, documentId } = JSON.parse(index)
  assert.equal(schemaVersion, 5)
  assert.equal(working.generation, 1)
  assert.equal(working.baseSnapshotId, v0.snapshotId)
  assert.match(working.sha256, /^[a-f0-9]{64}$/)
  const initial = await readFile(join(dirs[0], 'v0.rfproj.json'), 'utf8')
  assert.equal(createHash('sha256').update(initial).digest('hex'), v0.sha256)
  assert.deepEqual(JSON.parse(initial).document.flowsheet.units, {})
  const body = await readFile(join(dirs[0], 'work-' + working.sha256 + '.rfproj.json'), 'utf8')
  assert.equal(createHash('sha256').update(body).digest('hex'), working.sha256)
  const project = JSON.parse(body)
  assert.equal(project.schemaVersion, 4)
  assert.equal(project.document.metadata.documentId, documentId)
  const { components, thermo, streams, units } = project.document.flowsheet
  assert.deepEqual([components, thermo, streams], [{}, undefined, {}])
  const devices = Object.values(units)
  assert.deepEqual(devices.map(u => u.kind).sort(), ['flash_drum', 'heater', 'valve'])
  const device = kind => devices.find(u => u.kind === kind)
  assert.deepEqual(project.simulation.steadyStatePlan.pr76.heatDutiesW, { [device('heater').id]: -2500 })
  assert.deepEqual(device('heater').parameters, { outlet_pressure_pa: 3250000 })
  assert.deepEqual(device('valve').parameters, { outlet_pressure_pa: 2000000 })
  assert.deepEqual(device('flash_drum').parameters, { outlet_pressure_pa: 1500000, outlet_temperature_k: 298.15 })
  return { directory: dirs[0], index, initial, body, digest: working.sha256 }
}

let equipment
for (const stage of ['equipment', 'equipment_reopen']) {
  const { rows, steps } = await run(stage)
  assert.deepEqual(steps, ['close', 'drained'])
  assert.ok(rows.every(r => ['opening', 'idle', 'saving', 'closed'].includes(r.phase) &&
    !r.run && !r.canResume && !r.result && !r.bound && r.outcome !== 'rejected'))
  const model = await readEquipment()
  assert.ok(rows.some(r => r.phase === 'idle' && r.sha256 === model.digest && !r.dirty && !r.layoutDirty))
  const writes = rows.filter(r => r.phase === 'saving')
  if (stage === 'equipment') {
    assert.equal(writes.length, 1)
    assert.ok(writes[0].dirty && writes[0].layoutDirty)
    equipment = model
  } else {
    assert.equal(writes.length, 0)
    assert.ok(rows.every(r => !r.dirty && !r.layoutDirty))
    assert.deepEqual(model, equipment, 'cold reopen or display change rewrote input')
  }
  assert.deepEqual(await readModel(blank, 6, 6), previous, 'editing a new case changed M05')
  console.log(stage, 'verified heater duty, valve pressure and TP flash in SI without a package or run')
}

// Read the fourth case independently. No run state should be necessary to
// recover the same inputs, solve them again and display the same outlets.
async function readCalculation() {
  const root = join(home.path, 'm02', 'cases')
  const dirs = (await readdir(root, { withFileTypes: true }))
    .filter(item => item.isDirectory() && /^case-[0-9a-f]{32}$/.test(item.name))
    .map(item => join(root, item.name))
    .filter(dir => ![blank.directory, example.directory, equipment.directory].includes(dir))
  assert.equal(dirs.length, 1)
  const index = await readFile(join(dirs[0], 'case.json'), 'utf8')
  const record = JSON.parse(index)
  const { schemaVersion, v0, working, documentId, requirements } = record
  assert.equal(schemaVersion, 6)
  assert.equal(record.name, 'M07 自动计算')
  assert.equal(record.versions, undefined)
  assert.equal(working.generation, 1)
  assert.equal(working.baseSnapshotId, v0.snapshotId)
  assert.deepEqual(working.reviewStreams, [])
  assert.match(working.sha256, /^[a-f0-9]{64}$/)
  const body = await readFile(join(dirs[0], 'work-' + working.sha256 + '.rfproj.json'), 'utf8')
  assert.equal(createHash('sha256').update(body).digest('hex'), working.sha256)
  const project = JSON.parse(body)
  assert.equal(project.schemaVersion, 4)
  assert.equal(project.document.metadata.documentId, documentId)
  const { components, thermo, streams, units } = project.document.flowsheet
  const componentIds = ['comp-a', 'comp-b', 'comp-c', 'comp-d']
  assert.deepEqual(Object.keys(components).sort(), componentIds)
  assert.equal(thermo.property_package_id, builtIn.packageId)
  assert.deepEqual(requirements.package, {
    packageId: builtIn.packageId, packageVersion: builtIn.version, payloadFingerprint: builtIn.hash, componentIds,
  })
  const devices = Object.values(units)
  const device = kind => devices.find(u => u.kind === kind)
  assert.deepEqual(devices.map(u => u.kind).sort(), ['feed', 'flash_drum', 'heater', 'valve'])
  const method = { id: 'radishflow.acyclic-pr76', version: 1 }
  assert.equal(requirements.methodId, method.id)
  assert.equal(requirements.methodVersion, method.version)
  assert.deepEqual(project.simulation.steadyStatePlan, {
    method, pr76: { heatDutiesW: { [device('heater').id]: 40000 } },
  })
  for (const kind of ['valve', 'flash_drum']) assert.deepEqual(device(kind).parameters, { outlet_pressure_pa: 2000000 })
  const feed = streams[device('feed').ports[0].stream_id]
  assert.deepEqual([feed.temperature_k, feed.pressure_pa, feed.total_molar_flow_mol_s], [330, 5e6, 10])
  assert.deepEqual(feed.overall_mole_fractions, { 'comp-a': .22, 'comp-b': .18, 'comp-c': .25, 'comp-d': .35 })
  assert.equal(Object.keys(streams).length, 5)
  for (const stream of Object.values(streams)) {
    assert.deepEqual(stream.phases, [])
    if (stream.id !== feed.id) assert.deepEqual(stream.overall_mole_fractions, {})
  }
  return { directory: dirs[0], index, body, digest: working.sha256 }
}

let calculation
for (const stage of ['calculation', 'calculation_reopen']) {
  const { rows, steps } = await run(stage)
  const reopen = stage === 'calculation_reopen'
  assert.deepEqual(steps, ['close', 'drained'])
  const current = await readCalculation()
  const launches = rows.filter(r => r.phase === 'solving')
  const jobs = reopen ? [[40000, 330]] :
    [[35000, 330], [35000, 330], [35000, 299], [35000, 330], [39000, 330], [40000, 330]]
  const inputs = r => [r.watts, r.kelvin]
  const ids = launches.map(r => r.run)
  assert.deepEqual(launches.map(inputs), jobs)
  assert.equal(new Set(ids).size, jobs.length)
  assert.deepEqual(rows.filter(r => r.phase === 'verifying').map(r => r.run), ids)
  for (const r of rows.filter(r => r.run)) {
    assert.ok(r.mode === 'auto' && r.bound && !r.result && r.preflight === 'ready' && !r.canResume)
    assert.deepEqual(r.checks, ['ready', 'ready', 'ready', 'ready'])
  }
  const publications = rows.filter((r, i) => r.result && r.result !== rows[i - 1]?.result)
  assert.deepEqual(publications.map(inputs), jobs.filter(([w, k]) => w !== 39000 && k !== 299))
  assert.equal(new Set(publications.map(r => r.result)).size, publications.length)
  assert.ok(rows.some(r => r.result && !r.dirty && !r.layoutDirty && r.sha256 === current.digest))
  if (reopen) {
    assert.deepEqual(current, calculation, 'rebind and computation changed saved inputs')
    const before = rows.slice(0, rows.indexOf(launches[0])).filter(r => r.reviewingSaved)
    assert.ok(before.some(r => !r.bound && !r.canResume && r.checks[3] !== 'ready'))
    assert.ok(before.some(r => r.bound && r.canResume && r.preflight === 'ready'))
    assert.ok(before.every(r => r.mode === 'paused' && !r.result && !r.run))
    assert.ok(rows.every(r => !r.dirty && !r.layoutDirty && r.phase !== 'saving'))
  } else {
    calculation = current
    verifySaves(rows, [[40000, 330]])
    const blocked = rows.filter(r => r.preflight === 'conflict')
    assert.ok(blocked.length && blocked.every(r => r.mode === 'paused' && !r.run && !r.canResume && !r.result))
    const revoked = rows.filter(r => r.phase === 'draining')
    assert.deepEqual([...new Set(revoked.map(r => r.watts))], [39000, 40000])
    assert.ok(revoked.every(r => r.mode === 'paused' && !r.run && !r.canResume && !r.result))
    assert.ok(rows.some(r => r.outcome === 'cancelled' && r.phase === 'idle' && r.canResume && r.watts === 40000))
  }
  console.log(stage, 'verified', jobs.length, 'jobs and', publications.length, 'accepted results with dynamic stream IDs')
}

await verifyModelHistory(run, calculation)
assert.deepEqual(await readModel(blank, 6, 6), previous, 'model versioning changed the M05 case')
assert.equal(await readFile(join(example.directory, 'case.json'), 'utf8'), example.index)
assert.equal(await readFile(join(equipment.directory, 'case.json'), 'utf8'), equipment.index)
