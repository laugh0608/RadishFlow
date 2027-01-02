// Compare the two clients' saved synthetic projects via fresh, read-only CLI v17 processes.
// node scripts/compare-saved.mjs <absolute-cli> <egui> <tauri> [new-evidence-directory]
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, realpathSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, isAbsolute, join, resolve, sep } from 'node:path'
import { fileURLToPath } from 'node:url'

const [cli, egui, tauri, destination] = process.argv.slice(2)
assert([5, 6].includes(process.argv.length) && isAbsolute(cli),
  'Usage: node scripts/compare-saved.mjs <absolute-cli> <egui> <tauri> [new-evidence-directory]')
const clients = { egui: realpathSync(egui), tauri: realpathSync(tauri) }
const sample = fileURLToPath(new URL('../../../examples/automation/pr76-v17-synthetic/', import.meta.url))
const project = 'acyclic.rfproj.json'
const manifest = 'full-manifest.json'
const payload = 'full-payload.json'
const json = path => JSON.parse(readFileSync(path, 'utf8'))
const save = (path, value) => writeFileSync(path, JSON.stringify(value, null, 2) + '\n', { flag: 'wx' })
const digest = path => createHash('sha256').update(readFileSync(path)).digest('hex')
const identity = json(join(sample, 'execute-acyclic.json')).expected_project
const original = json(join(sample, project))
const pkg = json(join(sample, manifest))
assert.equal(digest(join(sample, project)), identity.file_sha256)
assert.equal(identity.document_id, 'doc-pr76-acyclic')
assert.equal(original.document.revision, 1)
assert.equal(pkg.packageId, 'synthetic-quaternary-v17')
assert.equal(pkg.version, '2026.12.1')
const componentIds = ['comp-a', 'comp-b', 'comp-c', 'comp-d']
const feed = original.document.flowsheet.streams['s-feed']
const stages = [
  { name: 'base35', duty: 35000, temperature: 330, revision: 2 },
  { name: 'heat40', duty: 40000, temperature: 330, revision: 2 },
  { name: 'undo35', duty: 35000, temperature: 330, revision: 2 },
  { name: 'fail299', duty: 35000, temperature: 299, revision: 3 },
  { name: 'fixed330', duty: 35000, temperature: 330, revision: 4 },
]

const roots = Object.values(clients)
const folders = roots.flatMap(root => stages.map(({ name }) => realpathSync(join(root, name))))
assert.equal(new Set(folders).size, folders.length, 'expected separate snapshot directories')
const parent = realpathSync(destination ? dirname(resolve(destination)) : tmpdir())
for (const input of [...roots, ...folders]) {
  assert(parent !== input && !parent.startsWith(input + sep), 'evidence must be outside inputs')
}
const evidence = destination ? join(parent, basename(resolve(destination))) : mkdtempSync(join(parent, 'rf-compare-'))
if (destination) mkdirSync(evidence)
console.log('CLI v17 evidence', evidence)

function hashes(dir) {
  return Object.fromEntries(readdirSync(dir, { withFileTypes: true })
    .filter(file => file.isFile()).map(({ name }) => [name, digest(join(dir, name))]))
}

function verifyInput(dir, stage, files) {
  for (const name of [manifest, payload]) assert.equal(files[name], digest(join(sample, name)), name)
  const stored = json(join(dir, project))
  const expected = structuredClone(original)
  const sheet = expected.document.flowsheet
  sheet.thermo = { property_package_id: pkg.packageId }
  sheet.streams['s-feed'].temperature_k = stage.temperature
  if (stage.name === 'fail299' || stage.name === 'fixed330') {
    sheet.units['u-feed'].parameters = { outlet_temperature_k: stage.temperature }
  }
  expected.simulation.steadyStatePlan.pr76.heatDutiesW['u-heater'] = stage.duty
  expected.document.revision = stage.revision
  // Ignore the client clock, but require the full model including every port and stream.
  assert(Number.isFinite(Date.parse(stored.document.metadata.updatedAt)))
  expected.document.metadata.updatedAt = stored.document.metadata.updatedAt
  assert.deepEqual(stored, expected)
  return sheet
}

function request(out, label, body, exit, dir, files) {
  const path = join(out, label + '.json')
  save(path, body)
  const verb = label === 'query' ? 'query' : 'execute'
  const child = spawnSync(cli, ['--headless', verb, path], { encoding: 'utf8', timeout: 30000 })
  if (child.error) throw child.error
  writeFileSync(join(out, label + '.reply.json'), child.stdout, { flag: 'wx' })
  save(join(out, label + '.process.json'), { exit: child.status, signal: child.signal, stderr: child.stderr })
  assert.deepEqual(hashes(dir), files, 'CLI changed snapshot files')
  assert.equal(child.stderr, '')
  assert.equal(child.status, exit, path + ' unexpected exit ' + child.status)
  const reply = JSON.parse(child.stdout)
  assert.equal(reply.schema_version, 17)
  assert.equal(reply.status, exit === 0 ? 'ok' : exit === 2 ? 'error' : 'failed')
  if (exit === 0) assert.equal(reply.error, null)
  return reply
}

function verifyQuery(reply, sheet, stage, files) {
  assert.deepEqual(reply.project, {
    document_id: identity.document_id, project_schema_version: 4, flow_revision: stage.revision,
    file_sha256: files[project], read_only: false, equipment_task_count: 0,
  })
  assert.deepEqual(reply.steps, [])
  assert.deepEqual(reply.queries.map(q => q.id), ['plan', 'pkg', 'flow'])
  const [plan, pack, result] = reply.queries.map(q => q.value)
  assert.deepEqual(result, { status: 'not_run' })
  assert.deepEqual(plan.method, { id: 'radishflow.acyclic-pr76', version: 1 })
  assert.deepEqual(plan.plan, { kind: 'acyclic_pr76', heat_duties_w: { 'u-heater': stage.duty } })
  assert.deepEqual(plan.component_ids, componentIds)
  assert.deepEqual(plan.stream_ids, Object.keys(sheet.streams).sort())
  assert.deepEqual(plan.unit_ids, Object.keys(sheet.units).sort())
  assert.deepEqual(plan.required_capabilities, original.requiredCapabilities)
  assert.equal(pack.package_id, pkg.packageId)
  assert.equal(pack.version, pkg.version)
  assert.equal(pack.provenance.payload_fingerprint, pkg.hash)
  assert.equal(pack.provenance.canonical_payload_size_bytes, pkg.sizeBytes)
  assert.deepEqual(pack.components.map(c => c.id).sort(), componentIds)
  assert.equal(pack.equation_variant, 'PR76')
  assert.equal(pack.mixing_rule, 'classic_van_der_waals')
  return pack
}

function close(actual, expected, tolerance, field) {
  const error = Math.abs(actual - expected)
  assert(Number.isFinite(actual) && error <= tolerance, field + ' got ' + actual + ', expected ' + expected)
  return error
}

const sum = values => values.reduce((total, value) => total + value, 0)
const rate = s => s.total_molar_flow_mol_s
const watts = s => rate(s) * s.overall_molar_enthalpy_j_per_mol
const amount = (s, id) => rate(s) * s.overall_mole_fractions[id]

function verifyStream(id, s) {
  assert(Number.isFinite(rate(s)) && rate(s) > 0)
  assert(Number.isFinite(s.temperature_k) && s.temperature_k > 0)
  assert.equal(s.pressure_pa, ['s-feed', 's-heated'].includes(id) ? 5000000 : 2000000)
  const labels = id === 's-vap' ? ['vapor'] : id === 's-liq' ? ['liquid'] : ['liquid', 'vapor']
  assert.deepEqual(s.phases.map(p => p.label).sort(), ['overall', ...labels].sort())
  const overall = s.phases.find(p => p.label === 'overall')
  const phases = s.phases.filter(p => p.label !== 'overall')
  assert.equal(overall.phase_fraction, 1)
  assert.equal(overall.molar_enthalpy_j_per_mol, s.overall_molar_enthalpy_j_per_mol)
  assert.deepEqual(overall.mole_fractions, s.overall_mole_fractions)
  for (const p of s.phases) {
    assert(Number.isFinite(p.molar_enthalpy_j_per_mol))
    assert(Number.isFinite(p.phase_fraction) && p.phase_fraction > 0 && p.phase_fraction <= 1)
    assert.deepEqual(Object.keys(p.mole_fractions).sort(), componentIds)
    const fractions = Object.values(p.mole_fractions)
    assert(fractions.every(x => Number.isFinite(x) && x >= 0 && x <= 1))
    close(sum(fractions), 1, 1e-10, id + ' composition')
  }
  const weighted = get => sum(phases.map(p => p.phase_fraction * get(p)))
  close(weighted(() => 1), 1, 1e-10, id + ' phases')
  close(rate(s) * weighted(p => p.molar_enthalpy_j_per_mol), watts(s), 1e-6, id + ' phase enthalpy')
  for (const c of componentIds) {
    close(rate(s) * weighted(p => p.mole_fractions[c]), amount(s, c), 1e-10, id + ' ' + c)
  }
}

function verifyBalances(flow, sheet, duty) {
  const { streams, steps } = flow
  assert.equal(flow.status, 'converged')
  assert.deepEqual(Object.keys(streams).sort(), Object.keys(sheet.streams).sort())
  for (const [id, s] of Object.entries(streams)) verifyStream(id, s)
  const [raw, hot, valve, vapor, liquid] = ['s-feed', 's-heated', 's-throttled', 's-vap', 's-liq'].map(id => streams[id])
  assert.equal(raw.temperature_k, 330)
  assert.deepEqual(raw.overall_mole_fractions, feed.overall_mole_fractions)
  const products = watts(vapor) + watts(liquid)
  const enthalpyErrorW = close(products - watts(raw), duty, 1e-6, 'overall heat')
  let maxComponentError = 0
  for (const group of [[raw], [hot], [valve], [vapor, liquid]]) {
    close(sum(group.map(rate)), 10, 1e-10, 'total flow')
    for (const c of componentIds) {
      const error = close(sum(group.map(s => amount(s, c))), amount(feed, c), 1e-10, c)
      maxComponentError = Math.max(error, maxComponentError)
    }
  }
  assert.deepEqual(steps.map(s => s.unit_id), ['u-feed', 'u-heater', 'u-valve', 'u-flash'])
  const heat = [null, [watts(raw), watts(hot), duty], [watts(hot), watts(valve), 0], [watts(valve), products, 0]]
  for (const [i, step] of steps.entries()) {
    assert.equal(step.index, i)
    assert.equal(step.unit_kind, sheet.units[step.unit_id].kind)
    const b = step.energy_balance
    if (!i) {
      assert.equal(b, null)
      continue
    }
    const [input, output, q] = heat[i]
    assert.equal(b.heat_duty_w, q)
    close(b.inlet_enthalpy_flow_w, input, 1e-6, 'inlet')
    close(b.outlet_enthalpy_flow_w, output, 1e-6, 'outlet')
    close(output - input, q, 1e-6, step.unit_id)
    close(b.residual_w, 0, 1e-6, 'energy residual')
    close(b.scaled_residual, 0, 1e-10, 'scaled residual')
  }
  const readings = [hot.temperature_k, rate(vapor), rate(liquid)]
  const display = duty === 35000 ? [354.382482, 4.878461, 5.121539] : [357.577817, 5.071318, 4.928682]
  assert.deepEqual(readings.map(value => Number(value.toFixed(6))), display)
  return { hotK: hot.temperature_k, vaporMolS: rate(vapor), liquidMolS: rate(liquid), maxComponentError, enthalpyErrorW }
}

function verifyExecution(reply, pack, sheet, stage) {
  assert.equal(reply.steps.length, 1)
  const step = reply.steps[0]
  assert.equal(step.id, 'run')
  const flow = step.result
  assert.deepEqual(reply.queries, [{ id: 'flow', value: flow }])
  assert.equal(flow.method, 'radishflow.acyclic-pr76/1')
  for (const key of ['package_id', 'version', 'implemented_capabilities', 'equation_variant', 'mixing_rule']) {
    assert.deepEqual(flow.property_package[key], pack[key])
  }
  for (const key of ['payload_fingerprint', 'canonical_payload_size_bytes', 'thermo_implementation', 'flash_implementation']) {
    assert.equal(flow.property_package[key], pack.provenance[key])
  }
  if (stage.name !== 'fail299') {
    assert.equal(step.outcome, 'completed')
    return verifyBalances(flow, sheet, stage.duty)
  }
  assert.equal(step.outcome, 'failed')
  assert.deepEqual(step.error, reply.error)
  assert.equal(reply.error.code, 'run_failed')
  assert.equal(flow.status, 'failed')
  assert(!('streams' in flow) && !('steps' in flow))
  assert.deepEqual(flow.diagnostic, reply.error.details.diagnostic)
  assert.equal(flow.diagnostic.code, 'thermo.pr76.temperature_outside_cp_domain')
  assert.equal(flow.diagnostic.message, reply.error.message)
  assert.match(flow.diagnostic.message, /299 K.*Cp domain \[300, 1000\] K.*comp-d.*extrapolation is forbidden/)
  return flow.diagnostic
}

function compareClient(client, root) {
  const results = {}
  let previous = identity
  for (const stage of stages) {
    if (stage.name === 'fail299') previous = identity // Separate run from the untouched sample.
    const dir = join(root, stage.name)
    const out = join(evidence, client, stage.name)
    mkdirSync(out, { recursive: true })
    console.log(client, stage.name)
    const files = hashes(dir)
    const sheet = verifyInput(dir, stage, files)
    const run = (label, body, exit) => request(out, label, body, exit, dir, files)
    const resultQuery = { id: 'flow', query: { kind: 'results', scope: 'flow' } }
    const inputs = {
      schema_version: 17, project: join(dir, project),
      property_package_manifest: join(dir, manifest), property_package_payload: join(dir, payload),
    }
    const query = run('query', { ...inputs, queries: [
      { id: 'plan', query: { kind: 'plan' } }, { id: 'pkg', query: { kind: 'property_package' } }, resultQuery,
    ] }, 0)
    const pack = verifyQuery(query, sheet, stage, files)
    const execute = { ...inputs, steps: [{ id: 'run', action: { kind: 'run_pr76_flow' } }], queries: [resultQuery] }
    const { document_id, file_sha256 } = query.project
    assert.equal(previous.document_id, document_id)
    assert.notEqual(previous.file_sha256, file_sha256)
    const rejection = run('previous', { ...execute, expected_project: previous }, 2)
    assert.deepEqual(rejection.project, query.project)
    assert.equal(rejection.error.code, 'project_conflict')
    assert.equal(rejection.error.stage, 'project')
    assert.deepEqual(rejection.steps, [])
    assert.deepEqual(rejection.queries, [])
    previous = { document_id, file_sha256 }
    const exit = stage.name === 'fail299' ? 4 : 0
    const reply = run('execute', { ...execute, expected_project: previous }, exit)
    assert.deepEqual(reply.project, query.project)
    const detail = verifyExecution(reply, pack, sheet, stage)
    const layoutFiles = Object.keys(files).filter(name => name.endsWith('.rfstudio-layout.json'))
    const record = { client, ...stage, files, layoutFiles, project: query.project, exit, detail }
    summary.rows.push(record)
    console.log(query.project.file_sha256, detail)
    results[stage.name] = { plan: query.queries[0].value, pack, flow: reply.steps[0].result }
  }
  assert.deepEqual(results.undo35, results.base35, 'undo must restore all initial results')
  assert.deepEqual(results.fixed330, results.base35, 'repair must restore all initial results')
  return results
}

const summary = {
  cliSha256: digest(cli), scriptSha256: digest(fileURLToPath(import.meta.url)), sample: identity,
  packageId: pkg.packageId, version: pkg.version, fingerprint: pkg.hash, rows: [],
}
const left = compareClient('egui', clients.egui)
const right = compareClient('tauri', clients.tauri)
for (const { name } of stages) assert.deepEqual(left[name], right[name], 'different CLI results at ' + name)
save(join(evidence, 'summary.json'), summary)
console.log('5 paired synthetic snapshots agree. Each rejected a stale digest. See', join(evidence, 'summary.json'))
