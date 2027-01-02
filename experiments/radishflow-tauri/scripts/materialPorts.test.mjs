import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { feedSource, materialPorts, materialRoute, materialRoutes } from '../src/materialPorts.ts'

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

test('only a reviewed material outlet can navigate to its managed feed draft', () => {
  const port = { direction: 'outlet', kind: 'material', streamId: 'pipe-A' }
  const source = { id: 'source-B', kind: 'feed', ports: [port] }
  const graph = {
    units: [{ id: 'sink', kind: 'heater', ports: [{ ...port, direction: 'inlet' }] }, source],
    streams: [{ id: 'other', tag: 'S-01' }, { id: 'pipe-A', tag: 'renamed' }],
  }
  const draft = { unitId: 'source-B', field: 'feedTemperature', feed: { unitId: 'source-B', streamId: 'pipe-A' } }
  const snapshot = { graph, drafts: [draft] }
  assert.equal(feedSource(snapshot, 'pipe-A'), source)
  assert.equal(feedSource(snapshot, 'other'), undefined)
  assert.equal(feedSource({ graph, drafts: [{ field: 'feedTemperature' }] }, 'pipe-A'), undefined)
  for (const change of [{ direction: 'inlet' }, { kind: 'information' }, { streamId: 'other' }]) {
    source.ports = [{ ...port, ...change }]
    assert.equal(feedSource(snapshot, 'pipe-A'), undefined)
  }
})
