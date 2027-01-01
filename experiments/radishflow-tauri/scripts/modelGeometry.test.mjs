import test from 'node:test'
import assert from 'node:assert/strict'
import { dragPoint, finishDrag, modelScene, nudge, pointerWorld, symbolPorts } from '../src/modelGeometry.ts'
import { fitTo, panBy, reveal, viewBox, worldLimit, zoomAt } from '../src/diagramView.ts'

const area = { left: 206, top: 116, width: 722, height: 468 }
const surface = { left: 14, top: 16, width: 1220, height: 722 }
const unit = (id, kind, ...ports) => ({ id, kind, ports, tag: '同名', name: '同设备名' })
const port = (name, streamId = null) =>
  ({ kind: 'material', name, streamId, direction: name === 'inlet' ? 'inlet' : 'outlet' })
const stream = id => ({ id, name: '同流股名', tag: '同名' })
const point = (unitId, x, y) => ({ unitId, x, y })
const close = (a, b) => assert.ok(Math.abs(a - b) < 1e-8, a + ' ≠ ' + b)

test('empty v5 opens at the origin, no template objects or links fabricated', () => {
  const scene = modelScene({ units: [], streams: [] }, [])
  assert.deepEqual(scene.nodes, [])
  assert.deepEqual(scene.streams, [])
  assert.deepEqual(fitTo(area, scene.bounds), { x: 0, y: 0, zoom: 1 })
})

test('material openings survive port order and do not synthesize a stream', () => {
  const units = [
    unit('dupe-tag', 'feed', port('outlet')),
    unit('other', 'feed', port('outlet')),
    unit('heater', 'heater', port('outlet'), port('inlet')),
    unit('valve', 'valve', port('inlet'), port('outlet')),
    unit('flash', 'flash_drum', port('liquid'), port('inlet'), port('vapor')),
  ]
  const positions = units.map((u, i) => point(u.id, -120 * i, 365 * i))
  const scene = modelScene({ units, streams: [] }, positions.toReversed())
  assert.deepEqual(scene.nodes.map(n => n.position), positions)
  assert.deepEqual(scene.nodes.map(n => n.ports.length), [1, 1, 2, 2, 3])
  const [liquid, inlet, vapor] = symbolPorts(units[4])
  assert.ok(liquid.anchor.y > 0 && vapor.anchor.y < 0 && inlet.anchor.x < 0)
  assert.deepEqual(scene.streams, [])
})

test('routes use real stream IDs and endpoints, live movement has no effect on document inputs', () => {
  const graph = {
    units: [
      unit('drum', 'flash_drum', port('vapor', 'v'), port('inlet', 'h'), port('liquid', 'l')),
      unit('heater', 'heater', port('inlet', 'heater'), port('outlet', 'h')),
      unit('feed', 'feed', port('outlet', 'heater')),
    ],
    streams: ['v', 'h', 'heater', 'l', 'loose'].map(stream),
  }
  const positions = [point('feed', 1000, 20), point('drum', 800, 80), point('heater', 500, -340)]
  const before = structuredClone({ graph, positions })
  const scene = modelScene(graph, positions)
  const [v, h, incoming, l, loose] = scene.streams
  assert.equal(v.line.from.y, 80 - 78)
  assert.equal(l.line.from.y, 80 + 78)
  assert.deepEqual(h.line.from, { x: 565, y: -340 })
  assert.deepEqual(h.line.to, { x: 752, y: 80 })
  assert.deepEqual(incoming.line.from, { x: 1052, y: 20 })
  assert.deepEqual(incoming.line.to, { x: 435, y: -340 })
  assert.ok(scene.bounds.top < incoming.label.y)
  assert.equal(loose.line, undefined)
  assert.equal(loose.object.label, '未连接流股')
  assert.ok(loose.label.y > 80 + 78)
  const moved = modelScene(graph, positions, point('heater', 120, -300)).streams
  assert.deepEqual(moved[1].line.from, { x: 185, y: -300 })
  assert.deepEqual(moved[2].line.to, { x: 55, y: -300 })
  assert.equal(moved[1].object.attachment, h.object.attachment)
  assert.deepEqual({ graph, positions }, before)
})

test('detached, inlet-only and ambiguous streams remain separate search targets', () => {
  const graph = {
    units: [unit('a', 'heater', port('inlet', 'in'), port('outlet', 'many')),
      unit('b', 'feed', port('outlet', 'many'))],
    streams: ['many', 'free', 'in'].map(stream),
  }
  const positions = [point('a', 120, 320), point('b', 0, 20)]
  const [many, free, incoming] = modelScene(graph, positions).streams
  assert.equal(many.line, undefined)
  assert.equal(free.line, undefined)
  assert.notDeepEqual(many.label, free.label)
  assert.notEqual(many.object.attachment, free.object.attachment)
  assert.deepEqual(incoming.line.to, { x: 55, y: 320 })
  const detached = modelScene({ units: [], streams: graph.streams }, [])
  assert.ok(detached.streams.every(s => !s.line))
  assert.ok(Number.isFinite(detached.bounds.width))
})

test('pointer projection agrees with the full bleed SVG despite floating panels and anchored zoom', () => {
  const camera = { x: -11000, y: 25100, zoom: 1.25 }
  const content = { left: -22000, top: -750, width: 32000, height: 25000 }
  const projection = { area, camera }
  const x = 450
  const y = 395
  const p = pointerWorld(projection, x, y)
  const [left, top] = viewBox(camera, surface, area).split(' ').map(Number)
  close(p.x, left + (x - surface.left) / camera.zoom)
  close(p.y, top + (y - surface.top) / camera.zoom)
  const zoomed = zoomAt(camera, area, 2.75, x, y, content)
  const q = pointerWorld({ area, camera: zoomed }, x, y)
  close(p.x, q.x)
  close(p.y, q.y)
  assert.deepEqual(panBy(camera, area, 240, -140, content), { x: -11192, y: 25212, zoom: 1.25 })
  const visible = reveal(camera, area, { left: -55, top: 36, width: 44, height: 60 }, content)
  assert.ok(visible.x < camera.x && visible.y < camera.y)
  assert.deepEqual(camera, { x: -11000, y: 25100, zoom: 1.25 })
})

test('dynamic fit includes all labels and terminal stubs, even at the world limit', () => {
  for (const many of [true, false]) {
    const units = [unit('a', 'feed', port('outlet', 'end'))]
    const positions = [point('a', worldLimit, worldLimit)]
    if (many) {
      units.push(unit('b', 'valve', port('inlet')))
      positions.push(point('b', -worldLimit, -worldLimit))
    }
    const { bounds } = modelScene({ units, streams: [stream('end')] }, positions)
    const camera = fitTo(area, bounds)
    assert.ok(camera.zoom >= .0001 && camera.zoom <= 1)
    assert.ok(camera.x <= worldLimit && camera.y <= worldLimit)
    for (const x of [bounds.left, bounds.left + bounds.width]) {
      assert.ok(Math.abs(x - camera.x) * camera.zoom < area.width / 2)
    }
    for (const y of [bounds.top, bounds.top + bounds.height]) {
      assert.ok(Math.abs(y - camera.y) * camera.zoom < area.height / 2)
    }
  }
})

test('device drag commits one final world displacement only for the original release and edit grant', () => {
  const start = point('actual-id', -100, 88)
  const drag = { id: 3, x: 800, y: 224, zoom: 1.5, start, editId: 'grant' }
  const up = { pointerId: 3, type: 'pointerup', clientX: 836, clientY: 272 }
  assert.deepEqual(dragPoint(drag, up), point('actual-id', -76, 120))
  assert.deepEqual(finishDrag(drag, up, 'grant'), {
    type: 'move', payload: { editId: 'grant', unitId: 'actual-id', x: -76, y: 120 },
  })
  assert.equal(finishDrag(drag, { ...up, clientX: 802, clientY: 226 }, 'grant').type, 'click')
  assert.equal(finishDrag(drag, { ...up, pointerId: 7 }, 'grant').type, 'ignore')
  for (const type of ['pointercancel', 'lostpointercapture', 'pointermove']) {
    assert.equal(finishDrag(drag, { ...up, type }, 'grant').type, 'cancel')
  }
  for (const id of ['reopened', 'stale', null]) assert.equal(finishDrag(drag, up, id).type, 'cancel')
  assert.deepEqual(start, point('actual-id', -100, 88))
})

test('keyboard nudges use world units and all placement paths respect the coordinate limit', () => {
  const p = { x: worldLimit - 4, y: -worldLimit + 8 }
  assert.deepEqual(nudge(p, 'ArrowDown', false), { x: p.x, y: p.y + 1 })
  assert.deepEqual(nudge(p, 'ArrowLeft', true), { x: p.x - 10, y: p.y })
  assert.deepEqual(nudge(p, 'ArrowRight', true), { x: worldLimit, y: p.y })
  assert.deepEqual(nudge(p, 'ArrowUp', true), { x: p.x, y: -worldLimit })
  assert.equal(nudge(p, 'Escape', false), undefined)
  assert.deepEqual(pointerWorld({ area, camera: { ...p, zoom: .1 } }, 902, 222), { x: worldLimit, y: -worldLimit })
})
