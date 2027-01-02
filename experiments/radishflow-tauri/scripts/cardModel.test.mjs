import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import test from 'node:test'
import { connections, nearObject, nextTab, watchedProducts } from '../src/cardModel.ts'
import { reading } from '../src/streamNavigation.ts'

function sample() {
  const file = new URL('../../../examples/automation/pr76-v17-synthetic/acyclic.rfproj.json', import.meta.url)
  const { metadata, flowsheet } = JSON.parse(readFileSync(file, 'utf8')).document
  const graph = {
    documentId: metadata.documentId,
    propertyPackageId: 'synthetic-quaternary-v17',
    components: Object.values(flowsheet.components).reverse(),
    streams: Object.values(flowsheet.streams).reverse().map(s => ({ ...s, tag: 'renamed' })),
    units: Object.values(flowsheet.units).map(u => ({
      ...u, ports: u.ports.reverse().map(p => ({ ...p, streamId: p.stream_id })),
    })),
  }
  const unit = id => graph.units.find(u => u.id === id)
  return { graph, heater: unit('u-heater'), valve: unit('u-valve'), flash: unit('u-flash') }
}

test('heater readings use direct material ports and only the sample watches downstream products', () => {
  const { graph, heater, flash } = sample()
  const watch = () => watchedProducts(graph, heater)
  assert.deepEqual(connections(graph, heater).map(p => p.stream.id).sort(), ['s-feed', 's-heated'])
  assert.equal(watch().vapor.id, 's-vap')
  assert.equal(watch().liquid.id, 's-liq')
  assert.equal(watchedProducts(graph, flash), undefined)
  assert.equal(watchedProducts({ ...graph, documentId: 'another' }, heater), undefined)
  assert.equal(watchedProducts({ ...graph, propertyPackageId: 'other' }, heater), undefined)
  assert.equal(watchedProducts({ ...graph, propertyPackageId: null }, heater).vapor.id, 's-vap')
  graph.components[0].id = 'other'
  assert.equal(watch(), undefined)
})

test('a missing or reconnected outlet disables only that product and never reuses a stale result', () => {
  const { graph, heater, flash } = sample()
  const stream = graph.streams.find(s => s.id === 's-vap')
  const snapshot = { graph, result: { readings: { streams: [{ id: stream.id, totalMolarFlowMolS: 5 }] } } }
  assert.equal(reading(snapshot, stream.id).totalMolarFlowMolS, 5)
  graph.streams = graph.streams.filter(s => s !== stream)
  assert.equal(reading(snapshot, stream.id), undefined)
  assert.equal(watchedProducts(graph, heater).vapor, undefined)
  graph.streams.push(stream)
  flash.ports.find(p => p.name === 'vapor').streamId = 's-feed'
  assert.equal(watchedProducts(graph, heater).vapor, undefined)
  assert.equal(watchedProducts(graph, heater).liquid.id, 's-liq')
  assert.equal(reading({ graph, result: null }, stream.id), undefined)
})

test('each intermediate material connection and equipment type is required for both products', () => {
  for (const name of ['inlet', 'outlet']) {
    const { graph, heater, valve } = sample()
    const port = valve.ports.find(p => p.name === name)
    const missing = { vapor: undefined, liquid: undefined }
    port.kind = 'energy'
    assert.deepEqual(watchedProducts(graph, heater), missing)
    assert.ok(!connections(graph, valve).some(c => c.port === port))
    port.kind = 'material'
    port.streamId = 's-liq'
    assert.deepEqual(watchedProducts(graph, heater), missing)
    valve.kind = 'heater'
    assert.equal(watchedProducts(graph, heater), undefined)
  }
})

test('tab navigation wraps, jumps to endpoints and leaves unrelated keystrokes alone', () => {
  assert.equal(nextTab(0, 'ArrowLeft', 3), 2)
  assert.equal(nextTab(2, 'ArrowRight', 3), 0)
  assert.equal(nextTab(1, 'Home', 3), 0)
  assert.equal(nextTab(0, 'End', 3), 2)
  assert.equal(nextTab(0, 'Enter', 3), undefined)
})

test('narrow inspector leaves the adjacent pipe hit exposed and stays within the drawing', () => {
  const mark = { left: 333, right: 426 }
  assert.equal(nearObject(272, .7, 306, 980, [mark]), 434)
  assert.ok(nearObject(905, .7, 306, 980) + 306 < 905)
  assert.equal(nearObject(-80, .7, 306, 980), 18)
  assert.equal(nearObject(1500, .7, 306, 980), 656)
})
