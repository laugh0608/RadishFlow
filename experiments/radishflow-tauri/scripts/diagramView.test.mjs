import assert from 'node:assert/strict'
import test from 'node:test'
import {
  fit, fitTo, maxZoom, minZoom, minimumZoom, panBy, quickPosition, reveal, viewBox, visibleArea, wheel, zoomAt,
} from '../src/diagramView.ts'

const boxes = [
  { left: 20, top: 116, width: 644, height: 458 },
  { left: 24, top: 116, width: 912, height: 331 },
]

test('the quick bar fits between panels without occupying the selected object or the next click', () => {
  const area = boxes[0]
  for (const [left, top, width, height] of [
    [28, 118, 208, 136], [388, 475, 275, 97], [22, 76, 254, 539], [407, 40, 260, 546],
  ]) {
    const target = { left, top, width, height }
    const { x, y } = quickPosition(area, target, target, 242, 45)
    assert.ok(x >= area.left && x + 242 <= area.left + area.width)
    assert.ok(y >= area.top && y + 45 <= area.top + area.height)
    assert.ok(y + 45 < top || y > top + height || x + 242 < left || x > left + width)
  }
  const label = { left: 200, top: 245, width: 370, height: 197 }
  assert.ok(quickPosition(area, area, label, 242, 45).y + 45 < label.top)
  assert.equal(quickPosition(area, { ...label, left: 701 }, label, 242, 45), undefined)
})

test('the 980 × 650 return bar stays clear of the flash drum and adjacent readings', () => {
  // 70% macOS sample, relative to the WebView content origin.
  const area = visibleArea({ left: 0, top: 0, width: 980, height: 650 }, [])
  const gas = { left: 673, top: 132, width: 290, height: 133 }
  const liquid = { left: 673, top: 363, width: 290, height: 132 }
  const drum = { left: 617, top: 203, width: 180, height: 283 }
  const valve = { left: 426, top: 277, width: 111, height: 132 }
  const throttle = { left: 510, top: 275, width: 135, height: 66 }
  const heated = { left: 305, top: 275, width: 149, height: 66 }
  const targets = [gas, liquid, drum, valve, throttle, heated]
  for (const [target, mark] of [
    [gas, { left: 735, top: 134, width: 138, height: 74 }],
    [liquid, { left: 735, top: 365, width: 138, height: 74 }],
    [throttle, { left: 538, top: 280, width: 78, height: 43 }],
  ]) {
    const neighbours = targets.filter(other => other !== target)
    const { x, y } = quickPosition(area, target, mark, 233, 46, .7, neighbours)
    assert.ok(x >= area.left && x + 233 <= area.left + area.width)
    assert.ok(y >= area.top && y + 46 <= area.top + area.height)
    for (const b of targets) {
      assert.ok(x + 233 < b.left || x > b.left + b.width || y + 46 < b.top || y > b.top + b.height)
    }
  }
})

test('fit takes the wider side of a dragged inspector after reserving space for the tray', () => {
  const surface = { left: 0, top: 0, width: 1120, height: 680 }
  const tray = { side: 'left', left: 18, width: 328, top: 75, height: 510 }
  const card = { side: 'floating', left: 410, top: 80, width: 306, height: 450 }
  assert.equal(visibleArea(surface, [card]).width, 398)
  const open = visibleArea(surface, [card, tray])
  assert.deepEqual(open, visibleArea(surface, [tray, card]))
  assert.equal(open.left, 735)
  assert.equal(open.width, 385)
})

test('crowding never hides Return or trades a clear second click for a covered one', () => {
  const area = { left: 0, top: 87, width: 980, height: 477 }
  const pipe = { left: 610, top: 111, width: 679, height: 257 }
  const mark = { left: 782, top: 115, width: 336, height: 186 }
  const { x, y } = quickPosition(area, pipe, mark, 233, 46, 3, [area])
  assert.ok(x >= area.left && x + 233 <= area.left + area.width)
  assert.ok(y > pipe.top + pipe.height && y + 46 <= area.top + area.height)
})

test('at 300% the outlet shortcut avoids the pipe just below its reading', () => {
  const area = { left: 0, top: 87, width: 980, height: 477 }
  const target = { left: 37, top: 119, width: 1100, height: 447 }
  const mark = { left: 256, top: 119, width: 468, height: 249 }
  for (const width of [119, 232]) {
    const { x, y } = quickPosition(area, target, mark, width, 45, 3)
    assert.ok(y >= area.top && y + 45 < 392 - 13 * 3)
    assert.ok(x >= 0 && x + width <= area.width)
    assert.ok(x + width < mark.left || x > mark.left + mark.width)
  }
})

function close(a, b) {
  assert.ok(Math.abs(a - b) < 1e-8, [a, b].join(' != '))
}

test('off-centre zoom anchors the pointer in tall and wide SVGs, including after a pan', () => {
  assert.equal(viewBox(fit), '-28 -273 1352 534')
  for (const box of boxes) {
    const x = box.left + 0.72 * box.width
    const y = box.top + 0.29 * box.height
    const start = panBy(fit, box, 60, 35)
    const v = zoomAt(start, box, 1.5, x, y)
    close((start.x - v.x) * v.zoom, (1 - v.zoom) * 0.22 * box.width)
    close((start.y - v.y) * v.zoom, (1 - v.zoom) * -0.21 * box.height)
    const end = zoomAt(v, box, 1, x, y)
    close(end.x, start.x)
    close(end.y, start.y)
    close(panBy(v, box, 45, -15).x, v.x - 45 / v.zoom)
  }
})

test('wheel distinguishes horizontal trackpad input, Shift, lines and page deltas', () => {
  const box = boxes[1]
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

test('the 03 viewport fills the window while centring its fitted drawing beside the panel', () => {
  const surface = { left: 0, top: 0, width: 1280, height: 768 }
  const area = visibleArea(surface, [{ side: 'right', left: 956, top: 116, width: 306, height: 536 }])
  assert.deepEqual(area, { left: 0, top: 87, width: 944, height: 595 })
  const camera = fitTo(area)
  close(camera.zoom, 908 / 1352)
  const [x, y, w, h] = viewBox(camera, surface, area).split(' ').map(Number)
  close(w * camera.zoom, 1280)
  close(h * camera.zoom, 768)
  close((648 - x) * camera.zoom, 472)
  close((-6 - y) * camera.zoom, 384.5)
  close((336 - x) * camera.zoom, 472 - 312 * camera.zoom)
  const all = visibleArea(surface, [])
  close(fitTo(all).zoom, 1244 / 1352)
  assert.equal(minimumZoom(area), minZoom)
})

test('pinch and pan account for the actual area between panels, notifications and table', () => {
  const surface = { left: 10, top: 20, width: 1280, height: 768 }
  const area = visibleArea(surface, [
    { side: 'left', left: 28, top: 100, width: 328, height: 340 },
    { side: 'top', left: 370, top: 96, width: 514, height: 54 },
    { side: 'bottom', left: 28, top: 481, width: 1244, height: 270 },
    { side: 'right', left: 0, top: 0, width: 0, height: 0 },
  ])
  assert.deepEqual(area, { left: 375, top: 155, width: 915, height: 321 })
  const pointer = { x: 1098, y: 263 }
  const project = camera => {
    const [x, y] = viewBox(camera, surface, area).split(' ').map(Number)
    return [x + (pointer.x - surface.left) / camera.zoom, y + (pointer.y - surface.top) / camera.zoom]
  }
  const before = panBy(fitTo(area), area, 75, -23)
  const after = zoomAt(before, area, 1.5, pointer.x, pointer.y)
  project(before).forEach((coordinate, i) => close(coordinate, project(after)[i]))
  const narrow = visibleArea(surface, [{ side: 'bottom', left: 28, top: 369, width: 1244, height: 330 }])
  const small = fitTo(narrow)
  close(small.zoom, (369 - 5 - 107 - 24) / 534)
  assert.ok(small.zoom < minZoom)
  close(zoomAt(fit, narrow, .01).zoom, small.zoom)
})

test('300% reveal uses the full device including its tag and preserves the requested scale', () => {
  const area = { left: 0, top: 87, width: 944, height: 595 }
  const enlarged = zoomAt(fit, area, 3)
  const device = { left: 576, top: 22, width: 575, height: 732 }
  const located = reveal(enlarged, area, device)
  assert.equal(located.zoom, 3)
  close(device.left + device.width + (enlarged.x - located.x) * 3, 936)
  close(device.top + device.height / 2 + (enlarged.y - located.y) * 3, 384.5)
})
