import assert from 'node:assert/strict'
import test from 'node:test'
import { fit, maxZoom, minZoom, panBy, reveal, viewBox, wheel, zoomAt } from '../src/diagramView.ts'

const boxes = [
  { left: 20, top: 116, width: 644, height: 458 },
  { left: 24, top: 116, width: 912, height: 331 },
]
function close(a, b) {
  assert.ok(Math.abs(a - b) < 1e-8, [a, b].join(' != '))
}

test('off-centre zoom anchors the pointer in tall and wide SVGs, including after a pan', () => {
  assert.equal(viewBox(fit), '0 0 1000 560')
  for (const box of boxes) {
    const pixel = Math.min(box.width / 1000, box.height / 560)
    const x = box.left + 0.72 * box.width
    const y = box.top + 0.29 * box.height
    const start = panBy(fit, box, 60, 35)
    const v = zoomAt(start, box, 1.5, x, y)
    close((start.x - v.x) * pixel * v.zoom, (1 - v.zoom) * 0.22 * box.width)
    close((start.y - v.y) * pixel * v.zoom, (1 - v.zoom) * -0.21 * box.height)
    const end = zoomAt(v, box, 1, x, y)
    close(end.x, start.x)
    close(end.y, start.y)
    close(panBy(v, box, 45, -15).x, v.x - 45 / pixel / v.zoom)
  }
})

test('wheel distinguishes horizontal trackpad input, Shift, lines and page deltas', () => {
  const box = boxes[0]
  const e = { clientX: 330, clientY: 250, deltaX: 0, deltaY: -2, deltaMode: 1 }
  assert.deepEqual(wheel(fit, box, { ...e, shiftKey: true }), panBy(fit, box, 32, 0))
  assert.deepEqual(wheel(fit, box, { ...e, deltaX: -4, deltaMode: 0 }), panBy(fit, box, 4, 0))
  assert.deepEqual(wheel(fit, box, e), wheel(fit, box, { ...e, deltaY: -32, deltaMode: 0 }))
  assert.equal(wheel(fit, box, { ...e, deltaMode: 2 }).zoom, maxZoom)
  assert.equal(wheel(fit, box, { ...e, deltaY: 3, deltaMode: 2 }).zoom, minZoom)
})

test('zoom and pan have hard stops, empty or hidden surfaces do not move', () => {
  const box = boxes[1]
  const max = zoomAt(fit, box, 99)
  assert.equal(max.zoom, maxZoom)
  assert.equal(zoomAt(max, box, 5, 10, 20), max)
  assert.equal(zoomAt(fit, box, 0).zoom, minZoom)
  const edge = panBy(fit, box, 1e8, -1e8)
  assert.deepEqual(panBy(edge, box, 15, -15), edge)
  assert.equal(panBy(fit, { ...box, width: 0 }, 15, 15), fit)
  assert.equal(zoomAt(fit, { ...box, height: 0 }, 2), fit)
})

test('locating a mark keeps zoom and moves only the clipped axis by the missing distance', () => {
  const box = boxes[0]
  const v = zoomAt(fit, box, 1.5)
  const label = { left: 50, top: 152, width: 160, height: 90 }
  assert.equal(reveal(v, box, label), v)
  assert.deepEqual(reveal(v, box, { ...label, top: 87 }), panBy(v, box, 0, 37))
  assert.deepEqual(reveal(v, box, { ...label, left: 670 }), panBy(v, box, -174, 0))
  assert.deepEqual(reveal(v, box, { ...label, width: 680 }), panBy(v, box, -48, 0))
})
