import assert from 'node:assert/strict'
import test from 'node:test'
import { reading } from '../src/streamNavigation.ts'
import { composition, properties, streamRows, valueText } from '../src/streamValues.ts'

test('320 streams and 32 shuffled components resolve by ID in tag order without mutating the snapshot', () => {
  const components = Array.from({ length: 32 }, (_, i) => ({ id: 'c-' + i }))
  const streams = Array.from({ length: 320 }, (_, i) =>
    ({ id: 'stream-' + i, tag: 'S-' + String(i).padStart(3, '0'), name: '物流 ' + i }))
  const graph = { documentId: 'long-table', components: components.toReversed(), streams: streams.toReversed() }
  const readings = streams.map(({ id }, i) => ({
    id, temperatureK: 300 + i / 10, pressurePa: 100000, totalMolarFlowMolS: i,
    overallMolarEnthalpyJPerMol: null,
    overallMoleFractions: Object.fromEntries(components.map(({ id }, j) => [id, j === i % 32 ? 1 : 0])),
  }))
  const snapshot = { graph, result: { resultId: 'r1', readings: { streams: [...readings.slice(113), ...readings.slice(0, 113)] } } }
  const before = structuredClone(snapshot)
  const rows = streamRows(graph, snapshot)
  assert.equal(rows.length, 320)
  for (const [i, row] of rows.entries()) {
    assert.deepEqual(row, { ...streams[i], result: readings[i] })
    const values = composition(graph.components, row.result)
    assert.equal(values.length, 33)
    assert.equal(values[31 - i % 32], 100)
    assert.equal(values.filter(x => x === 0).length, 31)
    assert.equal(values.at(-1), 100)
  }
  assert.deepEqual(properties(rows[0].result).map(v => valueText(v)),
    ['300.000000', '100000.000000', '0.000000', '—'])
  assert.deepEqual(snapshot, before)
})

test('missing readings, detached streams, duplicate tags and withdrawn results never borrow values', () => {
  const streams = ['first', 'missing', 'detached'].map(id => ({ id, name: id, tag: 'same' }))
  const graph = { documentId: 'doc', streams }
  const snapshot = {
    graph: { ...graph, streams: streams.slice(0, 2) },
    result: { resultId: 'r1', readings: { streams: [
      { id: 'detached' }, { id: 'first', temperatureK: 310 }, { id: 'other' }, { id: 'first', temperatureK: 330 },
    ] } },
  }
  const rows = streamRows(graph, snapshot)
  assert.deepEqual(rows.map(r => r.id), streams.map(s => s.id))
  for (const row of rows) assert.equal(row.result, reading(snapshot, row.id))
  assert.equal(rows[0].result.temperatureK, 310)
  assert.equal(rows[1].result, undefined)
  assert.equal(rows[2].result, undefined)
  for (const change of [{ graph: null }, { graph: { ...graph, documentId: 'new' } }, { result: null }]) {
    assert.ok(streamRows(graph, { ...snapshot, ...change }).every(row => row.result === undefined))
  }
})

test('the composition total stays unavailable until every required component has a reading', () => {
  const components = ['water', 'light', 'heavy'].map(id => ({ id }))
  const result = { overallMoleFractions: { heavy: 1, light: 0, other: 0 } }
  const display = () => composition(components, result).map(v => valueText(v))
  assert.deepEqual(display(), ['—', '0.000000', '100.000000', '—'])
  result.overallMoleFractions.water = 0
  assert.deepEqual(display(), ['0.000000', '0.000000', '100.000000', '100.000000'])
})

test('absent product keeps its zero flow but not placeholder fractions or their total', () => {
  const components = [{ id: 'a' }, { id: 'b' }]
  const row = { totalMolarFlowMolS: 0, phases: [], overallMoleFractions: { a: 0, b: 1 } }
  const before = structuredClone(row)
  assert.deepEqual(composition(components, row), [undefined, undefined, undefined])
  assert.equal(properties(row)[2], 0)
  assert.deepEqual(row, before)
  assert.deepEqual(composition(components, { ...row, totalMolarFlowMolS: 1e-12 }), [0, 100, 100])
  assert.deepEqual(composition(components, { ...row, phases: [{ label: 'overall' }] }), [0, 100, 100])
  assert.equal(valueText(0, 4), '0.0000')
  assert.equal(valueText(1e-5, 4), '1.000e-5')
  assert.equal(valueText(1e-7), '1.000e-7')
  assert.equal(valueText(undefined, 4), '—')
})
