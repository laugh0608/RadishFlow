import test from 'node:test'
import assert from 'node:assert/strict'
import { canOpenBinding, choosePort, portKey, streamLabel, wireChoice, wireOptions } from '../src/topologyChoices.ts'
import { connectionPreview, modelScene } from '../src/modelGeometry.ts'

const endpoint = (unitId, port = 'outlet') => ({ unitId, port })
const port = (name, streamId = null) => ({
  kind: 'material', name, streamId, direction: name === 'inlet' ? 'inlet' : 'outlet',
})
const unit = (id, ...ports) => ({ id, tag: '同名', kind: id === '罐' ? 'flash_drum' : 'heater', ports })
const graph = (units, ...ids) => ({ units, streams: ids.map(id => ({ id, tag: '相同' })) })
const option = (g, choice, p) => wireOptions(g, choice).byKey.get(portKey(p))
const pick = (g, choice, p) => choosePort(choice, option(g, choice, p))
const target = endpoint('a:b', 'inlet')
const source = endpoint('a"b')
const liquid = endpoint('罐', 'liquid')
const vapor = endpoint('罐', 'vapor')

test('explicit export or two endpoints, named anchors and immutable document', () => {
  const g = graph([
    unit(target.unitId, port('inlet')), unit('罐', port('liquid'), port('inlet'), port('vapor')),
  ])
  const original = structuredClone(g)
  const nodes = modelScene(g, [{ unitId: '罐', x: 0, y: 0 }, { unitId: target.unitId, x: 300, y: 11 }]).nodes
  const start = wireChoice(g)
  assert.ok(canOpenBinding(start))
  assert.deepEqual(['stream-flash-2-vapor', 'stream-flash-2-vapor-2', 'stream-flash-2-liquid', '定制流股'].map(streamLabel),
    ['flash-2·v', 'flash-2·v2', 'flash-2·l', '定制流股'])
  for (const p of [liquid, vapor]) {
    const one = pick(g, start, p)
    assert.ok(!canOpenBinding(one))
    assert.equal(wireOptions(g, one).edit, undefined)
    const external = { ...one, external: true }
    const { edit } = wireOptions(g, external)
    assert.deepEqual(edit, { kind: 'connect', source: p, sink: null })
    const line = connectionPreview(nodes, edit)
    assert.deepEqual(line.from, { x: 49, y: p === liquid ? 78 : -78 })
    assert.equal(line.to.x, 169)
    const both = pick(g, external, target)
    assert.equal(both.external, false)
    assert.deepEqual(pick(g, pick(g, start, target), p), both)
    const joined = wireOptions(g, both).edit
    assert.deepEqual(joined, { kind: 'connect', source: p, sink: target })
    assert.deepEqual(connectionPreview(nodes, joined).to, { x: 235, y: 11 })
    assert.equal(connectionPreview(nodes, { ...joined, sink: source }), undefined)
  }
  assert.deepEqual(g, original)
})

test('occupied, self and cycle candidates cannot replace a valid choice', () => {
  const g = graph([
    unit('A', port('inlet'), port('outlet', '1')),
    unit('B', port('inlet', '1'), port('outlet', '2')),
    unit('C', port('inlet', '2'), port('outlet')),
    unit('D', port('inlet'), port('outlet')),
  ], '1', '2')
  const selected = pick(g, wireChoice(g), endpoint('C'))
  const cycle = endpoint('A', 'inlet')
  const used = endpoint('B', 'inlet')
  assert.match(option(g, selected, used).reason, /占用/)
  assert.match(option(g, selected, cycle).reason, /回路/)
  assert.equal(pick(g, selected, used), selected)
  assert.equal(pick(g, selected, cycle), selected)
  assert.match(option(g, pick(g, wireChoice(g), cycle), endpoint('C')).reason, /回路/)
  assert.match(option(g, pick(g, wireChoice(g), endpoint('D')), endpoint('D', 'inlet')).reason, /自身/)
})

test('existing routes change just one endpoint, without implicitly dropping a sink', () => {
  const g = graph([
    unit('罐', port('liquid', 's'), port('vapor')),
    unit('other', port('inlet', 's')),
    unit(target.unitId, port('inlet')),
  ], 's')
  const current = wireChoice(g, 's')
  assert.equal(wireOptions(g, current).edit, undefined)
  const next = pick(g, current, vapor)
  assert.deepEqual(wireOptions(g, next).edit, { kind: 'bind', streamId: 's', source: vapor, sink: current.sink })
  assert.equal(pick(g, next, target), next)
  assert.equal(pick(g, next, liquid).source.port, 'liquid')
  assert.equal(wireOptions(g, { ...next, sink: target }).edit, undefined)
  assert.equal(wireOptions(g, { ...next, sink: null, external: true }).edit, undefined)
})

test('partial routes keep their ID and bound end when completing a connection', () => {
  const g = graph([
    unit('罐', port('vapor', 'out'), port('liquid')),
    unit('down', port('inlet', 'in')),
    unit(target.unitId, port('inlet')), unit(source.unitId, port('outlet')),
  ], 'out', 'in', 'loose')
  const out = wireChoice(g, 'out')
  const replacement = pick(g, out, liquid)
  assert.deepEqual(wireOptions(g, replacement).edit, { kind: 'bind', streamId: 'out', source: liquid, sink: null })
  assert.equal(pick(g, replacement, target), replacement)
  const filled = pick(g, out, target)
  assert.equal(pick(g, filled, liquid), filled)
  assert.deepEqual(wireOptions(g, filled).edit, { kind: 'bind', streamId: 'out', source: vapor, sink: target })
  const input = wireChoice(g, 'in')
  assert.equal(pick(g, input, target), input)
  assert.deepEqual(wireOptions(g, pick(g, input, source)).edit, { kind: 'bind', streamId: 'in', source, sink: input.sink })
  const loose = pick(g, pick(g, wireChoice(g, 'loose'), target), source)
  assert.deepEqual(wireOptions(g, loose).edit, { kind: 'bind', streamId: 'loose', source, sink: target })
  assert.equal(wireOptions(g, { ...loose, streamId: 'deleted' }).edit, undefined)
  const positions = g.units.map((u, i) => ({ unitId: u.id, x: i * 200, y: 80 }))
  const { streams } = modelScene(g, positions)
  assert.deepEqual(streams.map(s => s.status), ['外送', '缺少来源', '未连接流股'])
  assert.equal(streams[2].line, undefined)
})
