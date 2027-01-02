import assert from 'node:assert/strict'
import test from 'node:test'
import { overviewRows } from '../src/diagramOverview.ts'

const port = (name, direction, streamId, kind = 'material') => ({ name, direction, streamId, kind })
const unit = (id, ports) => ({ id, ports, kind: 'heater', name: 'Heater', tag: 'E-101' })
const stream = id => ({ id, name: 'Process', tag: 'S-01' })
const row = (rows, kind, id) => rows.find(r => r.object.kind === kind && r.object.id === id)

test('empty and partial graphs keep the real objects, including unused and dangling ports', () => {
  const graph = { units: [], streams: [] }
  assert.deepEqual(overviewRows(graph, null), [])
  graph.units.push(unit('new', []), unit('half', [
    port('in', 'inlet', null), port('out', 'outlet', 'missing'), port('heat', 'inlet', 'spare', 'energy'),
  ]))
  graph.streams.push(stream('spare'))
  const rows = overviewRows(graph, null)
  assert.equal(rows.length, 3)
  assert.deepEqual(row(rows, 'unit', 'new').links, ['暂无端口'])
  assert.deepEqual(row(rows, 'unit', 'half').links, [
    '物料入口 in · 未连接', '物料出口 out · 缺少流股 missing', '能量入口 heat · spare',
  ])
  assert.deepEqual(row(rows, 'stream', 'spare').links, ['未连接'])
  assert.ok(rows.every(r => r.reading === undefined))
})

test('duplicate tags, multiple instances and shared ID text do not alias ports or readings', () => {
  const graph = {
    units: [
      unit('B', [port('sink', 'inlet', 'A'), port('end', 'outlet', 'final')]),
      unit('A', [port('source', 'outlet', 'A')]),
    ],
    streams: [stream('final'), stream('A')],
  }
  const current = { id: 'A', temperatureK: 312 }
  const result = { readings: { streams: [{ id: 'B', temperatureK: 500 }, current] } }
  for (let i = 0; i < 2; i++) {
    const rows = overviewRows(graph, result)
    assert.equal(rows.length, 4)
    assert.deepEqual(row(rows, 'unit', 'A').links, ['物料出口 source · S-01 (A)'])
    assert.deepEqual(row(rows, 'stream', 'A').links.sort(), ['上游 · E-101 (A) · source', '下游 · E-101 (B) · sink'])
    assert.deepEqual(row(rows, 'stream', 'final').links, ['上游 · E-101 (B) · end', '去向 · 流程外'])
    assert.equal(row(rows, 'stream', 'A').reading, current)
    assert.deepEqual(rows.filter(r => r.reading).map(r => r.object.kind), ['stream'])
    graph.units.reverse()
    graph.streams.reverse()
  }
  graph.units = graph.units.filter(u => u.id !== 'A')
  const after = row(overviewRows(graph, null), 'stream', 'A')
  assert.deepEqual(after.links, ['下游 · E-101 (B) · sink', '上游 · 未连接'])
  assert.equal(after.reading, undefined)
})
