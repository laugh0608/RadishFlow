import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { materialPorts, materialRoute, materialRoutes } from '../src/materialPorts.ts'

const file = new URL('../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json', import.meta.url)

test('source and destination follow the sample material ports independently of row order and display labels', () => {
  const { units, streams } = JSON.parse(readFileSync(file, 'utf8')).document.flowsheet
  const graph = {
    units: Object.values(units).reverse().map(u => ({
      id: u.id, tag: u.id, ports: u.ports.reverse().map(p => ({ ...p, streamId: p.stream_id })),
    })),
    streams: Object.values(streams).reverse().map(s => ({ id: s.id, tag: 'duplicate' })),
  }
  assert.equal(materialRoute(graph, 's-feed'), 'u-feed → u-heater')
  assert.equal(materialRoute(graph, 's-heated'), 'u-heater → u-valve')
  assert.equal(materialRoute(graph, 's-throttled'), 'u-valve → u-flash')
  for (const [id, name] of [['s-vap', 'vapor'], ['s-liq', 'liquid']]) {
    assert.equal(materialRoute(graph, id), 'u-flash → 流程外')
    assert.deepEqual(materialPorts(graph, id).map(c => c.port.name), [name])
  }
  graph.units.find(u => u.id === 'u-heater').tag = 'renamed'
  assert.equal(materialRoute(graph, 's-heated'), 'renamed → u-valve')
  assert.deepEqual(materialRoutes(graph), new Map(graph.streams.map(({ id }) => [id, materialRoute(graph, id)])))
})

test('nonmaterial ports, detached ports and deleted streams never produce connections', () => {
  const feed = { name: 'source', kind: 'material', direction: 'outlet', streamId: 'a' }
  const inlet = { name: 'sink', kind: 'material', direction: 'inlet', streamId: 'a' }
  const unit = { tag: 'U', ports: [
    { ...feed, streamId: null }, { ...feed, kind: 'energy' }, { ...inlet, kind: 'information' }, inlet, feed,
  ] }
  const graph = { streams: [{ id: 'a' }, { id: 'b' }], units: [unit] }
  assert.deepEqual(materialPorts(graph, 'a'), [{ unit, port: inlet }, { unit, port: feed }])
  assert.equal(materialRoute(graph, 'b'), '未连接')
  assert.equal(materialRoutes(graph).get('b'), '未连接')
  feed.streamId = 'b'
  assert.equal(materialRoute(graph, 'a'), '未连接 → U')
  assert.equal(materialRoute(graph, 'b'), 'U → 流程外')
  graph.streams = []
  assert.deepEqual(materialPorts(graph, 'a'), [])
  assert.equal(materialRoute(graph, 'b'), '未连接')
})
