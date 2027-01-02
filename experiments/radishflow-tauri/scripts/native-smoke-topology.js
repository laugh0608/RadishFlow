// Exercise three cold sessions with only rendered controls. The driver
// compares these observations with the saved graph and original M03 layout.
;(async () => {
  const stage = '__CASE__'
  const find = selector => document.querySelector(selector)
  const all = selector => [...document.querySelectorAll('svg.process-diagram ' + selector)]
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const idle = () => find('.studio[data-authoring=true][data-phase=idle][aria-busy=false]')
  const clean = () => idle()?.dataset.dirty === 'false' && idle()?.dataset.layoutDirty === 'false'
  const wait = async (what, test = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = test()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    const message = find('[role=alert], dialog[open], #wire-panel') ?? document.body
    throw Error(stage + ' ' + what + ' · ' + message.innerText.slice(0, 260))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const hit = item => item.dispatchEvent(new MouseEvent('click', {
    detail: 1, button: 0, bubbles: true, cancelable: true,
  }))
  const key = (item, key) => {
    item.focus({ preventScroll: true })
    item.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  }
  const units = () => all('[data-pfd-unit]')
  const byKind = kind => units().filter(u => u.dataset.unitKind === kind)
  const streams = () => all('[data-pfd-stream]')
  const stream = id => streams().find(s => s.dataset.pfdStream === id)
  const ids = () => streams().map(s => s.dataset.pfdStream).sort()
  const unit = id => units().find(u => u.dataset.pfdUnit === id)
  const port = (id, name) => unit(id)?.querySelector('[data-port="' + name + '"]')
  const at = (id, name) => port(id, name)?.dataset.portStream
  const positions = () => units().map(u => [u.dataset.pfdUnit, u.dataset.x, u.dataset.y]).sort()
  const ports = () => units().flatMap(u => [...u.querySelectorAll('[data-port]')].map(p =>
    [u.dataset.pfdUnit, p.dataset.port, p.dataset.portStream || null])).sort()
  const drawing = () => JSON.stringify({ ids: ids(), ports: ports() })
  const snapshot = () => JSON.stringify([drawing(), positions()])
  const settled = () => idle() && !find('dialog.topology-review, #wire-panel')

  async function start(id) {
    await click('#wire-tool')
    await wait('#wire-panel')
    if (id) {
      hit(stream(id))
      await wait('selected ' + id, () => find('#wire-stream')?.value === id)
    }
  }

  async function choose(id, name, keyboard = false) {
    const target = port(id, name)
    assert(target, 'missing port ' + id + '/' + name)
    if (keyboard) key(target, 'Enter')
    else hit(target)
    const selector = name === 'inlet' ? '#wire-sink' : '#wire-source'
    await wait('selected port ' + id + '/' + name, () => find(selector)?.value === JSON.stringify([id, name]))
  }

  async function review(action, cancel = false, impact = []) {
    if (action === '#wire-preview') await wait('path[data-wire-preview][d]')
    const before = snapshot()
    if (typeof action === 'string') await click(action)
    else action()
    await wait('dialog.topology-review #confirm-topology:enabled')
    const text = find('dialog.topology-review').textContent
    for (const expected of impact) assert(text.includes(expected), 'review missing ' + expected)
    assert(snapshot() === before, 'preview edited the drawing')
    assert(find('#undo:disabled') && find('#redo:disabled'), 'history active during preview')
    await click(cancel ? '#cancel-topology' : '#confirm-topology')
    await wait('resolve ' + action, settled)
    if (cancel) assert(snapshot() === before, 'cancel edited the drawing')
    else assert(snapshot() !== before, 'confirmation did not change the drawing')
  }

  async function connect(source, name, sink, cancel = false) {
    const before = ids()
    await start()
    await choose(source, name, cancel)
    if (sink) await choose(sink, 'inlet')
    else await click('#wire-export')
    await review('#wire-preview', cancel, [source, sink || '外送'])
    if (cancel) return
    const id = at(source, name)
    assert(id && !before.includes(id) && ids().length === before.length + 1, 'missing or reused stream')
    if (sink) assert(at(sink, 'inlet') === id, 'inconsistent stream endpoints')
    else assert(stream(id)?.dataset.status === '外送', 'unlabelled flow outlet')
    return id
  }

  async function replay(selector, expected) {
    await click(selector)
    await wait(selector + ' restores topology and positions', () => settled() && snapshot() === expected)
  }

  await click('.case-item[data-authoring=true]')
  await click('.case-preview[data-authoring=true] #open-case')
  await wait('saved drawing', () => clean() && idle().dataset.reviewing === 'true' && units().length === 5)
  assert(find('#undo:disabled') && find('#redo:disabled') && find('#package:enabled') && idle().dataset.packageBound === 'false', 'unexpected capabilities')
  const [feed, second] = byKind('feed').sort((a, b) => +a.dataset.y - +b.dataset.y).map(u => u.dataset.pfdUnit)
  const heater = byKind('heater')[0].dataset.pfdUnit
  const valve = byKind('valve')[0].dataset.pfdUnit
  const flash = byKind('flash_drum')[0].dataset.pfdUnit
  const placed = JSON.stringify(positions())

  if (stage === 'connect') {
    assert(!ids().length, 'expected five unconnected units')
    await connect(feed, 'outlet', heater, true)
    assert(clean() && find('#undo:disabled'), 'cancelled connection created history')
    await connect(feed, 'outlet', heater)
    await connect(heater, 'outlet', valve)
    const third = await connect(valve, 'outlet', flash)
    await start(third)
    await review('#disconnect-both')
    assert(ids().includes(third) && at(valve, 'outlet') === '' && at(flash, 'inlet') === '', 'stream lost')
  } else if (stage === 'complete') {
    const loose = ids().filter(id => !ports().some(p => p[2] === id))
    assert(ids().length === 3 && loose.length === 1, 'unbound stream not recovered')
    assert(stream(loose[0]).dataset.status === '未连接流股', 'unbound stream presented as a product')
    await start(loose[0])
    await choose(valve, 'outlet')
    await choose(flash, 'inlet')
    await review('#wire-preview')
    assert(at(valve, 'outlet') === loose[0] && at(flash, 'inlet') === loose[0], 'new ID after binding')
    await connect(flash, 'vapor')
    await connect(flash, 'liquid')
  }

  assert(JSON.stringify(positions()) === placed && idle().dataset.layoutDirty === 'false', 'wires moved units')
  document.title = 'rf-smoke:drawing ' + drawing()

  if (stage === 'topology') {
    assert(ids().length === 5, 'connected drawing missing streams')
    const initial = snapshot()
    const inlet = at(feed, 'outlet')
    const heated = at(heater, 'outlet')
    const gas = at(flash, 'vapor')
    assert(inlet && heated && gas, 'incomplete bindings')
    await start(inlet)
    await choose(second, 'outlet')
    await review('#wire-preview', false, [feed, second, inlet, '重新核对'])
    const changed = snapshot()
    assert(at(feed, 'outlet') === '' && at(second, 'outlet') === inlet && at(heater, 'inlet') === inlet,
      'changing source lost stream identity')
    await replay('#undo', initial)
    await replay('#redo', changed)
    await replay('#undo', initial)

    await start(heated)
    await review('#disconnect-sink')
    assert(at(heater, 'outlet') === heated && at(valve, 'inlet') === '', 'wrong end disconnected')
    assert(find('#redo:disabled'), 'superseded branch can still be replayed')

    // The valve now has a free inlet but still feeds the flash drum.
    // Returning its vapor to that inlet would create a cycle.
    const open = snapshot()
    await start(gas)
    const inletOption = id => [...find('#wire-sink').options].find(o => o.value === JSON.stringify([id, 'inlet']))
    assert(inletOption(valve)?.disabled && inletOption(valve).textContent.includes('回路'), 'loop candidate')
    assert(inletOption(heater)?.disabled && inletOption(heater).textContent.includes('占用'), 'occupied candidate')
    await click('#wire-close')
    await wait('cancel wire tool', () => settled() && snapshot() === open)

    await start(heated)
    await choose(valve, 'inlet')
    await review('#wire-preview')
    assert(snapshot() === initial, 'reconnecting the sink changed the stream')

    await start(gas)
    await review('#delete-stream')
    assert(ids().length === 4 && !ids().includes(gas) && at(flash, 'vapor') === '', 'stale export')
    await replay('#undo', initial)

    await review(() => key(unit(heater), 'Delete'), false, [heater, inlet, heated, '保留'])
    const removed = snapshot()
    assert(!unit(heater) && ids().length === 5 && idle().dataset.layoutDirty === 'true', 'unit removal')
    assert(at(feed, 'outlet') === inlet && at(valve, 'inlet') === heated, 'lost adjacent stream or binding')
    assert(stream(inlet).dataset.status === '外送' && stream(heated).dataset.status === '缺少来源',
      'missing source presented as a product')
    await replay('#undo', initial)
    assert(idle().dataset.layoutDirty === 'false', 'restored layout was not clean')
    await replay('#redo', removed)
    await replay('#undo', initial)
    await replay('#redo', removed)
  } else {
    assert(idle().dataset.dirty === 'true', 'missing engineering changes')
    await click('#project')
    await click('#save')
    await wait('topology saved', clean)
  }
  await click('#project')
  await click('#close-case')
  if (stage === 'topology') await click('#discard')
  await wait('.case-item[data-authoring=true]')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
