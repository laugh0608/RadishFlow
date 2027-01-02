// Configure an unconnected model without a package. The second process must
// get its specs from the saved project, not from the previous editing session.
;(async () => {
  const stage = '__CASE__'
  const name = 'M06 单元规格'
  const find = selector => document.querySelector(selector)
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const idle = () => find('.studio[data-authoring=true][aria-busy=false][data-phase=idle]')?.dataset
  const clean = () => idle()?.dirty === 'false' && idle().layoutDirty === 'false'
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    const context = find('[role=alert], dialog[open], .equipment-spec') ?? document.body
    throw Error(what + ' · ' + context.innerText.slice(0, 350))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const enter = el => {
    el.focus({ preventScroll: true })
    el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
  }
  const fill = (el, value) => {
    assert(!el.disabled && !el.readOnly, 'read-only ' + el.id)
    el.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(el, value)
    el.dispatchEvent(new Event('input', { bubbles: true }))
  }
  const device = kind => find('svg [data-unit-kind="' + kind + '"]')
  const field = target => '#equipment-' + target
  const value = target => find(field(target))?.value
  const spec = () => find('.equipment-spec')?.dataset
  const applied = mode => wait('applied ' + mode, () => idle() && spec()?.mode === mode &&
    spec().appliedMode === mode && find('#apply:disabled') && find('#discard-draft:disabled'))
  async function select(kind, mode) {
    enter(await wait(kind, () => idle() && device(kind)))
    await wait('selected ' + kind, () => device(kind)?.getAttribute('aria-pressed') === 'true')
    await applied(mode)
    assert(spec().unitId === device(kind).dataset.pfdUnit, 'wrong equipment owner')
  }
  async function choose(mode) {
    await click('button[data-equipment-mode="' + mode + '"]')
    await wait('choose ' + mode, () => idle() && spec()?.mode === mode)
  }
  async function units(target, symbol) {
    const input = await wait(field(target) + '-unit:enabled')
    if (input.value === symbol) return
    input.value = symbol
    input.dispatchEvent(new Event('change', { bubbles: true }))
    await new Promise(resolve => requestAnimationFrame(resolve))
    await wait('switch to ' + symbol, () => idle() && find(field(target) + '-unit')?.value === symbol)
  }
  async function edit(target, text) {
    fill(await wait(field(target)), text)
    await new Promise(resolve => requestAnimationFrame(resolve))
    await wait(target + '=' + text, () => idle() && value(target) === text && find('#discard-draft:enabled'))
  }
  async function check(target, symbol, expected) {
    await units(target, symbol)
    const actual = value(target)
    assert(actual && Math.abs(Number(actual) - expected) < 1e-9, target + ': got ' + actual + ' ' + symbol)
  }
  async function apply(mode) {
    await click('#apply')
    await applied(mode)
  }

  async function create() {
    await click('#new-case')
    fill(await wait('#case-name'), name)
    await click('#start-blank')
    await wait('#start-blank:checked')
    await click('#create-case')
    await wait('empty canvas', () => clean() && find('.overview-empty'))
    for (const [kind, x] of [['heater', .25], ['valve', .5], ['flash_drum', .75]]) {
      await click('#add-unit')
      await click('[data-add-kind="' + kind + '"]')
      await wait('[data-model-preview="' + kind + '"]')
      const svg = find('svg.process-diagram')
      const box = svg.getBoundingClientRect()
      svg.dispatchEvent(new MouseEvent('click', {
        bubbles: true, cancelable: true, detail: 1,
        clientX: box.left + x * box.width, clientY: box.top + box.height * .5,
      }))
      await wait('placed ' + kind, () => idle() && device(kind))
    }
  }

  async function heater() {
    await select('heater', 'unspecified')
    await choose('duty')
    await units('duty', 'kW')
    await edit('duty', '0')
    await units('pressure', 'MPa')
    await edit('pressure', '3.25')
    assert(find('#wire-tool:disabled') && find('#undo:disabled'), 'draft did not lock graph and history')
    await choose('temperature')
    assert(find('#apply:disabled'), 'absent temperature inherited the duty value')
    await choose('duty')
    await check('duty', 'kW', 0)
    await apply('duty')
    await check('duty', 'W', 0)
    await choose('temperature')
    await units('temperature', 'K')
    await edit('temperature', '355')
    await apply('temperature')
    await click('#undo')
    await applied('duty')
    await check('duty', 'W', 0)
    await check('pressure', 'Pa', 3250000)
    await click('#redo')
    await applied('temperature')
    await check('temperature', 'K', 355)
    await click('#undo')
    await applied('duty')
    await units('duty', 'kW')
    await edit('duty', '-2.5')
    await wait('#apply:enabled')
    enter(find('#equipment-duty'))
    await applied('duty')
    await check('duty', 'W', -2500)
    assert(find('#redo:disabled'), 'new duty retained old redo branch')
  }

  async function valve() {
    await select('valve', 'pressure')
    assert(value('pressure') === '', 'inheritance replaced with a default')
    assert(find('#effective-pressure').textContent === '待确认', 'unconnected inlet appeared to be known')
    await units('pressure', 'MPa')
    await edit('pressure', '2')
    await apply('pressure')
    assert(find('#effective-pressure').textContent === '2000000 Pa', 'wrong effective pressure')
    await click('#inherit-pressure')
    await wait('inherited', () => idle() && value('pressure') === '')
    await apply('pressure')
    await click('#undo')
    await wait('pressure restored', () => idle() && value('pressure'))
    await check('pressure', 'kPa', 2000)
  }

  async function flash() {
    await select('flash_drum', 'unspecified')
    await choose('temperature')
    await units('pressure', 'MPa')
    await edit('pressure', '1.5')
    assert(find('#apply:disabled') && spec().appliedMode === 'unspecified', 'partial TP was applied')
    await choose('adiabatic')
    await apply('adiabatic')
    await choose('temperature')
    await units('temperature', '°C')
    await edit('temperature', '25')
    await check('temperature', 'K', 298.15)
    await apply('temperature')
    await choose('unspecified')
    await click('#discard-draft')
    await applied('temperature')
  }

  const item = '.case-item[data-authoring=true][aria-label="' + name + '"]'
  if (stage === 'equipment') {
    await create()
    await heater()
    await valve()
    await flash()
    await click('#project')
    await click('#save')
    await wait('saved specs', clean)
  } else {
    await click(item)
    await wait('case selected', () => find('#case-title')?.textContent === name)
    await click('.case-preview[data-authoring=true] #open-case')
    await wait('reopened model', () => clean() && idle().reviewing === 'true')
    await select('heater', 'duty')
    await check('duty', 'W', -2500)
    await check('pressure', 'Pa', 3250000)
    await select('valve', 'pressure')
    await check('pressure', 'MPa', 2)
    await select('flash_drum', 'temperature')
    await check('temperature', '°C', 25)
    await check('pressure', 'MPa', 1.5)
    assert(clean() && find('#undo:disabled') && find('#discard-draft:disabled'), 'unit switches changed inputs')
  }
  assert(idle().caseSchema === '5' && idle().packageBound === 'false', 'unexpected package binding')
  await click('#project')
  await click('#close-case')
  await wait(item)
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error __CASE__ ' + error })
