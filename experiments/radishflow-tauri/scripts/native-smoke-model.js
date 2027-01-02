// Debug host only. Exercise WebView gestures on the v5 case created by
// native-smoke-blank. The Node driver independently verifies files after exit.
;(async () => {
  const restoring = '__CASE__' === 'restore'
  const find = selector => document.querySelector(selector)
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    throw Error(what + ' · ' + (find('[role=alert]') ?? document.body).innerText.slice(0, 220))
  }
  const frame = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
  const click = async selector => (await wait(selector + ':enabled')).click()
  const svg = () => find('svg.process-diagram')
  const units = () => [...svg().querySelectorAll('[data-pfd-unit]')]
  const idle = () => find('.studio[data-authoring=true][data-phase=idle][aria-busy=false]')
  const clean = () => idle()?.dataset.dirty === 'false' && idle()?.dataset.layoutDirty === 'false'
  const point = unit => ({ x: +unit.dataset.x, y: +unit.dataset.y })
  const ids = () => units().map(u => u.dataset.pfdUnit).sort().join(',')
  async function preview(kind, x, y, gesture) {
    if (gesture) {
      const area = svg().getBoundingClientRect()
      svg().dispatchEvent(new MouseEvent(gesture, {
        clientX: area.left + area.width * x, clientY: area.top + area.height * y,
        button: gesture === 'contextmenu' ? 2 : 0, bubbles: true, cancelable: true,
      }))
    } else await click('#add-unit')
    const search = await wait('#model-search:focus')
    if (kind === 'flash_drum') {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(search, 'Flash')
      search.dispatchEvent(new Event('input', { bubbles: true }))
      await wait('filter equipment', () => document.querySelectorAll('[data-add-kind]').length === 1 &&
        find('[data-add-kind=flash_drum][aria-selected=true]'))
      search.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    } else await click('[data-add-kind="' + kind + '"]')
    await wait('close equipment picker', () => !find('.model-library') && idle())
    await frame()
    const area = svg().getBoundingClientRect()
    const position = { clientX: Math.round(area.left + area.width * x), clientY: Math.round(area.top + area.height * y) }
    svg().dispatchEvent(new PointerEvent('pointermove', {
      bubbles: true, pointerId: 1, isPrimary: true, ...position,
    }))
    await wait('placement preview follows pointer', () => {
      const symbol = find('[data-model-preview="' + kind + '"]')?.getScreenCTM()
      return symbol && Math.abs(symbol.e - position.clientX) < 1 && Math.abs(symbol.f - position.clientY) < 1
    })
    return position
  }
  async function place(kind, x, y, gesture) {
    const before = new Set(units().map(u => u.dataset.pfdUnit))
    const position = await preview(kind, x, y, gesture)
    if (gesture === 'dblclick') {
      svg().dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    } else svg().dispatchEvent(new MouseEvent('click', {
      ...position, button: 0, detail: 1, bubbles: true, cancelable: true,
    }))
    await wait('placed ' + kind, () => idle() && !find('[data-model-preview]') && units().length === before.size + 1)
    const added = units().filter(u => !before.has(u.dataset.pfdUnit))
    assert(added.length === 1 && added[0].dataset.unitKind === kind, 'wrong new unit or reused ID')
    assert(added[0].getAttribute('aria-pressed') === 'true', 'new unit not selected')
    assert(idle().dataset.dirty === 'true' && idle().dataset.layoutDirty === 'true', 'placement was not staged')
  }

  async function build() {
    await wait('.overview-empty')
    await preview('heater', .5, .5)
    svg().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    await wait('cancel placement', () => !find('[data-model-preview]') && find('#add-unit:enabled') && clean())
    assert(!units().length && find('#undo:disabled'), 'cancelled placement created history')

    await place('feed', .21, .36)
    await place('heater', .41, .36)
    await place('valve', .61, .36)
    await place('flash_drum', .81, .36)
    await place('feed', .21, .67, 'contextmenu')
    const before = ids()
    await place('heater', .51, .67, 'dblclick')
    await click('#undo')
    await wait('undo only last placement', () => idle() && ids() === before)
    assert(!find('[data-pfd-stream]'), 'auto-connected a stream')
  }

  async function drag(cancel) {
    const heater = () => find('[data-pfd-unit][data-unit-kind=heater]')
    const unit = heater()
    const before = point(unit)
    const rect = unit.getBoundingClientRect()
    const zoom = +svg().dataset.zoom
    const event = (target, type, moved) => {
      const buttons = type === 'pointerdown' || type === 'pointermove' ? 1 : 0
      target.dispatchEvent(new PointerEvent(type, {
        clientX: Math.round(rect.left + rect.width / 2) + (moved ? 36 : 0),
        clientY: Math.round(rect.top + rect.height / 2) + (moved ? 48 : 0),
        pointerType: 'mouse', pointerId: 3, button: 0, buttons, isPrimary: true,
        bubbles: true, cancelable: true,
      }))
    }
    event(unit, 'pointerdown', false)
    event(svg(), 'pointermove', true)
    const translated = () => {
      const after = point(heater())
      return Math.abs(after.x - before.x - 36 / zoom) < 1e-6 && Math.abs(after.y - before.y - 48 / zoom) < 1e-6
    }
    await wait('drag preview in world units', () => heater().dataset.moving === 'true' && translated())
    if (cancel) assert(clean(), 'drag preview was sent before release')
    event(svg(), cancel ? 'pointercancel' : 'pointerup', true)
    await frame()
    if (cancel) await wait('cancel drag', () => {
      const after = point(heater())
      return idle() && after.x === before.x && after.y === before.y
    })
    else await wait('move heater', () => idle() && translated())
  }

  // Capture rendered units, ports and camera, never user paths or IPC grants.
  // The following click and receipt give the title notification time to drain.
  function capture() {
    const { cameraX, cameraY, zoom } = svg().dataset
    const items = units().map(u => ({
      id: u.dataset.pfdUnit, kind: u.dataset.unitKind, ...point(u),
      ports: [...u.querySelectorAll('[data-port]')].map(p => p.dataset.port + '/' + p.dataset.direction).sort(),
    }))
    assert(items.length === 5 && new Set(items.map(u => u.id)).size === 5, 'missing or duplicate unit')
    document.title = 'rf-smoke:drawing ' + JSON.stringify({
      items, viewport: { x: +cameraX, y: +cameraY, zoom: +zoom },
    })
  }

  await click('.case-item[data-authoring=true]')
  await click('.case-preview[data-authoring=true] #open-case')
  await wait('open saved model', () => clean() && idle().dataset.reviewing === 'true' && svg())
  await frame()
  assert(find('#undo:disabled') && find('#package:enabled') && idle().dataset.packageBound === 'false', 'unexpected binding or history')
  if (restoring) {
    capture()
    await drag(true)
    assert(clean(), 'cancelled drag left an edit')
  } else {
    await build()
  }
  await drag(false)
  if (restoring) {
    await wait('layout only', () => idle()?.dataset.layoutDirty === 'true')
    assert(idle().dataset.dirty === 'false' && find('#undo:disabled'), 'move changed engineering input')
    await click('#project')
    await click('#close-case')
    await click('#return')
    await wait('return to unsaved layout', () => !find('dialog') && idle()?.dataset.layoutDirty === 'true')
  } else {
    const prior = +svg().dataset.zoom
    await click('.pfd-zoom [aria-label="放大"]')
    svg().dispatchEvent(new KeyboardEvent('keydown', { key: 'F10', shiftKey: true, bubbles: true, cancelable: true }))
    await wait('picker survives zoom receipt', () => idle() && +svg().dataset.zoom > prior && find('#model-search:focus'))
    await click('[data-add-kind=heater]')
    await wait('[data-model-preview=heater]')
    svg().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }))
    await wait('zoom in', () => idle() && +svg().dataset.zoom > prior && !find('[data-model-preview]'))
    const x = +svg().dataset.cameraX
    const y = +svg().dataset.cameraY
    for (const key of ['ArrowRight', 'ArrowDown']) {
      svg().dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
    }
    await wait('pan both axes', () => idle() && +svg().dataset.cameraX > x && +svg().dataset.cameraY > y)
    await frame()
    capture()
  }
  await click('#project')
  const save = await wait('#save:enabled')
  assert(save.textContent.includes(restoring ? '保存布局' : '保存案例'), 'incorrect save scope')
  await click('#save')
  await wait('successful save', clean)
  await click('#project')
  await click('#close-case')
  await wait('.case-item[data-authoring=true]')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
