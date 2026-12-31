// Only injected into a debug native-smoke WebView. Use the same bundled package as the ordinary window.
// These DOM events test the bundled UI, not OS input delivery or the system clipboard.
;(async () => {
  const failure = '__CASE__' === 'failure'
  const find = selector => document.querySelector(selector)
  const studio = () => find('.studio')
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 180; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    throw Error('waiting for ' + what + ': ' + (find('[role=alert]') ?? document.body).innerText.slice(0, 220))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const pick = async selector => (await wait(selector)).dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }))
  const nextFrame = () => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)))
  const key = (target, key, options) => target.dispatchEvent(
    new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...options }))
  const idle = () => studio()?.dataset.phase === 'idle' && find('.studio[aria-busy=false]')
  const result = async (raised, old) => {
    const id = await wait('new accepted result', () => {
      const current = studio()?.dataset.result
      return idle() && current !== old && current
    })
    const text = find('.process-diagram').textContent
    const expected = raised ? ['40 kW', '5.0713', '4.9287'] : ['35 kW', '4.8785', '5.1215']
    assert(expected.every(v => text.includes(v)) && !find('[role=alert]'), 'unexpected readings')
    return id
  }
  const save = async () => {
    const id = studio().dataset.result
    await click('#project')
    await click('#save')
    await wait('saved', () => idle() && studio().dataset.dirty === 'false')
    assert(studio().dataset.result === id, 'save changed result')
  }
  const fill = async (selector, value) => {
    const input = await wait(selector)
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
    return input
  }
  const text = async value => {
    const input = await fill('#spec-value:not([readonly])', value)
    await wait('review ' + value, () => idle() && input.value === value &&
      (value === '1e-' ? input.matches('[aria-invalid=true]') : find('#apply:enabled')))
    return input
  }
  await wait('.process-diagram')
  const box = selector => find(selector).getBoundingClientRect()
  const canvas = box('.process-diagram')
  const composer = box('.composer')
  assert(canvas.width === innerWidth && canvas.height === innerHeight, 'canvas must use the full WebView')
  assert(Math.abs(composer.left + composer.width / 2 - innerWidth / 2) < 1, 'off-centre command bar')
  assert(box('.brand').right < box('.tools').left && box('.tools').right < box('.runzone').left &&
    box('.base').right < composer.left && composer.right < box('.pfd-zoom').left, 'overlapping controls')
  assert(!!find('.card') === (innerWidth >= 1120 && innerHeight >= 680), 'initial inspector')
  await click('#tree')
  await wait('#finder:focus')
  assert(document.querySelectorAll('#results button').length === 9 && !find('#results small'), 'unbound tree')
  const finder = await fill('#finder', 'Feed')
  await wait('duplicate names', () => document.querySelectorAll('#results button').length === 2)
  key(finder, 'Enter')
  await wait('#finder:focus')
  assert(!find('[data-field=feedTemperature][aria-pressed=true], [data-pfd-stream=s-feed][aria-pressed=true]'),
    'ambiguous Feed picked without a choice')
  key(finder, 'ArrowDown')
  await wait('#results [data-object=u-feed][aria-selected=true]')
  key(finder, 'ArrowUp')
  await wait('#results [data-object=s-feed][aria-selected=true]')
  key(finder, 'k', { metaKey: true })
  await wait('#command:focus')
  const query = await fill('#command', 'S-04')
  await wait('#suggestions')
  key(query, 'Escape')
  await wait('#finder:focus')
  assert(finder.value === 'Feed' && query.value === 'S-04' && !find('#suggestions'), 'lost searches on Escape')
  key(finder, 'Escape')
  await wait('#tree:focus')
  assert(!find('#tray'), 'second Escape did not close the browser')
  for (const id of ['settings', 'layers']) {
    await click('#' + id)
    await click('.popover button:last-child')
    key(await wait('#tray .dismiss:focus'), 'Escape')
    await wait('#' + id + ':focus')
  }
  await click('#tree')
  await wait('#finder:focus')
  await fill('#finder', '气相产品')
  await wait('unique product', () => document.querySelectorAll('#results button').length === 1 &&
    find('#results [data-object=s-vap]'))
  key(find('#finder'), 'Enter')
  const unbound = await wait('[data-pfd-stream=s-vap][aria-pressed=true][aria-disabled=true]:focus')
  assert(!find('.card') && (innerWidth >= 1120 || !find('#tray')), 'locate without results')
  key(unbound, 'Enter')
  await wait('[data-pfd-stream=s-vap]:focus')
  assert(!find('.stream-panel') && !studio().dataset.result, 'opened a stale result')
  key(unbound, 'r')
  await wait('.sheet-body > .grid-scroll:focus')
  assert(!find('tr[aria-selected=true], [data-row] button:enabled'), 'unbound row received focus')
  key(document.activeElement, 'Escape')
  await wait('#show-streams:focus')
  await pick('[data-field=heaterDuty]')
  const heater = await wait('[data-field=heaterDuty][aria-pressed=true]:focus')
  await wait('.quick')
  assert(!find('.card'), 'ordinary device click opened the editor')
  key(heater, 'Enter')
  await wait('#spec-value:focus')
  await click('#package')
  await wait('#tray')
  assert(innerWidth >= 1120 || !find('.card')?.offsetWidth, 'narrow layout must use one panel')
  await click('#select')
  await wait('#confirm:enabled')
  assert(!studio().dataset.result && find('.pkg').textContent === 'synthetic-quaternary-v17', 'package preview')
  const light = '[data-component="comp-a"] input'
  assert(find(light).checked && find('[data-component="comp-a"]').textContent.includes('22.0%'), 'feed by ID')
  await click(light)
  await wait('#confirm:disabled')
  assert(find('#component-warning').textContent.includes('S-01') &&
    !studio().dataset.result && studio().dataset.dirty === 'false', 'referenced selection must not commit')
  await click('#all-components')
  await click('#discard-package')
  await wait('#select:enabled')
  assert(!find('#confirm') && !studio().dataset.result && studio().dataset.dirty === 'false', 'discard preview')
  await click('#select')
  await click('#confirm')
  const original = await result(false)
  assert(find('#tray .dismiss:focus, #select:focus'), 'lost keyboard focus on automatic calculation')
  await click('#select')
  await wait('#confirm:enabled')
  await click(light)
  find(light).focus()
  key(find(light), 'Escape')
  await wait('preview dismissed', () => idle() && !find('#tray') && find('#package:focus') &&
    find('#primary-action').textContent.includes('查看结果'))
  assert(studio().dataset.result === original && find('#primary-action').textContent.includes('查看结果'),
    'discarding reselection changed the current result')
  await click('#package')
  await wait('#select:enabled')
  // Close in the same event turn, before the asynchronous preview returns.
  find('#select').click()
  find('#tray .dismiss').click()
  await wait('late preview released', () => idle() && !find('#tray') &&
    find('#primary-action:enabled')?.textContent.includes('查看结果'))
  assert(studio().dataset.result === original, 'late preview replaced the current result')
  await click('#package')
  await wait('#select:enabled')
  await click('#tray .dismiss')
  await wait('.studio:not(:has(#tray)) #primary-action:enabled')
  assert(find('#primary-action').textContent.includes('查看结果'), 'expected result action')
  assert(find('[data-pfd-flow=s-vap]').textContent === '4.8785 mol/s' &&
    find('[data-pfd-flow=s-liq]').textContent === '5.1215 mol/s', 'sampled readings')
  if (failure) {
    await pick('[data-field=feedTemperature]')
    await wait('feed editor', () => find('.card label[for=spec-value]')?.textContent === '进料温度')
    await text('299')
    await click('#apply')
    const issue = () => find('[role=alert]')?.textContent
    await wait('Cp failure', () => idle() && !studio().dataset.result && issue())
    const message = issue()
    assert(['thermo.pr76.temperature_outside_cp_domain', 'u-feed', 's-feed', 'comp-d']
      .every(v => message.includes(v)), 'wrong Cp failure')
    await save()
    assert(issue() === message, 'save cleared diagnostic')
    await pick('[data-field=heaterDuty]')
    await wait('.unit-switch')
    await click('[role=alert] button')
    await wait('temperature focus', () => find('#spec-value:focus')?.value === '299')
    await text('330')
    await click('#apply')
    await wait('repair pending', () => idle() && !studio().dataset.result && !issue() &&
      find('#resume-auto:enabled') && find('#apply:disabled'))
    await click('#resume-auto')
    await result(false, original)
    await save()
  } else {
    await save()
    // Reproduce shrinking the drawing from a wide layout with E-101 open.
    // The resize handler runs before the fitted viewBox has been committed.
    if (innerWidth === 980) {
      const drawing = find('.canvas')
      const card = find('.card')
      drawing.style.width = '1280px'
      card.dataset.obstacle = 'right'
      card.style.setProperty('--card-left', '956px')
      await nextFrame()
      assert(box('.process-diagram').width === 1280, 'wide drawing setup')
      drawing.style.removeProperty('width')
      window.dispatchEvent(new Event('resize'))
      await nextFrame()
      const pipe = '[data-pfd-stream=s-heated]'
      const r = box(pipe + ' .pfd-hit')
      const hit = document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)
      assert(hit?.closest(pipe), 'E-101 hid the S-02 midpoint after resizing')
    }
    await click('.card .dismiss')
    await wait('[data-field=heaterDuty]:focus')
    await nextFrame()

    // Resolve both hits at the same point. Opening a card on the first click used
    // to refit the diagram, putting S-03 or VLV-101 under the second click.
    const pipe = '[data-pfd-stream=s-heated]'
    const fullView = find('.process-diagram').getAttribute('viewBox')
    const line = box(pipe + ' .pfd-hit')
    const clientX = line.left + line.width / 2
    const clientY = line.top + line.height / 2
    const hit = (type, detail) => {
      const target = document.elementFromPoint(clientX, clientY)
      assert(target?.closest(pipe), 'S-02 moved away from the double click')
      target.dispatchEvent(new MouseEvent(type, { bubbles: true, detail, clientX, clientY }))
    }
    hit('click', 1)
    await wait(pipe + '[aria-pressed=true]:focus')
    await wait('.quick')
    await nextFrame()
    assert(!find('.card'), 'ordinary pipe click opened a card')
    assert(find('.process-diagram').getAttribute('viewBox') === fullView, 'first click moved the drawing')
    hit('click', 2)
    hit('dblclick', 2)
    assert((await wait('#stream-card:focus')).textContent.includes('S-02 · 流股详情'), 'wrong pipe details')
    await click('.card .dismiss')
    await wait(pipe + ':focus')
    await pick('[data-pfd-product=s-vap]')
    assert((await wait('#stream-card:focus')).textContent.includes('S-04 · 流股详情'), 'wrong product details')
    const productTop = box('.card header').top
    await click('#card-tab-1')
    await wait('.phase-table')
    assert(find('.phase-table').textContent.includes('comp-d'), 'missing phase composition')
    await click('#card-tab-2')
    await wait('.connections')
    assert(find('.connections').textContent.includes('V-101') && box('.card header').top === productTop,
      'wrong product connection or moved header')
    await click('.card .dismiss')
    await wait('[data-pfd-stream=s-vap]:focus')
    await pick('[data-field=heaterDuty] [data-quick]')
    const input = await wait('#spec-value:focus')
    assert(input.selectionStart === 0 && input.selectionEnd === input.value.length, 'duty badge did not select text')
    await click('.unit-switch button:last-child')
    await wait('kW', () => idle() && find('.unit-switch button:last-child[aria-pressed=true]'))
    await text('1e-')
    await click('.unit-switch button:first-child')
    await wait('invalid switch', () => find('[role=alert]')?.textContent.includes('studio.pr76.unit_switch'))
    assert(find('#spec-value').value === '1e-' && find('.unit-switch [aria-pressed=true]').textContent === 'kW',
      'invalid switch changed text or unit')
    await text('40')
    await click('.unit-switch button:first-child')
    await wait('W draft', () => idle() && find('#spec-value').value === '40000' &&
      find('.unit-switch button:first-child[aria-pressed=true]'))
    find('.card .dismiss').focus()
    key(document.activeElement, 'Escape')
    await wait('exit details', () => !find('#spec-value') && find('[data-field=heaterDuty]:focus'))
    assert(studio().dataset.result === original && studio().dataset.dirty === 'false', 'draft committed')
    await click('#command')
    const command = await fill('#command', 's-0')
    await wait('five suggestions', () => document.querySelectorAll('#suggestions button').length === 5)
    key(command, 'ArrowUp')
    await wait('#suggestions [aria-selected=true]')
    key(command, 'Enter')
    const product = await wait('[data-pfd-stream=s-liq][aria-pressed=true]:focus')
    assert(!find('.card') && !find('#suggestions') && !command.value, 'search must stop on the drawing')
    key(product, 'r')
    const tag = await wait('[data-row=s-liq][aria-selected=true] button:focus')
    key(tag, 'f')
    key(await wait('.studio.focus .process-diagram:focus'), 'Escape')
    await wait('[data-row=s-liq] button:focus')
    const cell = find('[data-row=s-liq] td[data-column=temperatureK][tabindex]')
    cell.focus()
    for (const options of [{ repeat: true }, { isComposing: true }, { shiftKey: true },
      { ctrlKey: true }, { altKey: true }, { metaKey: true }, { keyCode: 229 }]) {
      assert(!key(cell, 'Enter', options) && !key(tag, 'Enter', options), 'unguarded Enter')
    }
    key(cell, 'Enter')
    await wait('[data-pfd-stream=s-liq][aria-pressed=true]:focus')
    await wait('.quick #back-to-table')
    key(product, 'r')
    const restored = await wait('[data-row=s-liq][aria-selected=true] td[data-column=temperatureK]:focus')
    assert(document.querySelectorAll('[data-row] [tabindex="0"]').length === 1 &&
      restored.tabIndex === 0, 'expected one table stop at the restored cell')
    assert(key(restored, 'Tab') && key(restored, 'ArrowRight', { shiftKey: true }) &&
      document.activeElement === restored, 'stole Tab or modified arrow')
    key(restored, 'ArrowRight')
    const pressure = await wait('[data-row=s-liq] td[data-column=pressurePa]:focus')
    assert(getSelection().toString() === pressure.textContent, 'arrow did not select pressure')
    key(pressure, 'End')
    key(await wait('[data-row=s-liq] td:last-child:focus'), 'Home')
    await wait('[data-row=s-liq][aria-selected=true] button[data-column=tag]:focus')
    await click('.table-bar button[title=展开]')
    await wait('.expanded [data-row=s-liq] button:focus')
    await click('[data-row=s-liq] button')
    key(await wait('[data-pfd-stream=s-liq]:focus'), 'Enter')
    key(await wait('#stream-card:focus'), 'r')
    key(await wait('.expanded [data-row=s-liq] button:focus'), 'Escape')
    await wait('.bottom [data-row=s-liq] button:focus')
    key(document.activeElement, 'Escape')
    await wait('#show-streams:focus')
    key(document.activeElement, 'k', { metaKey: true })
    await wait('#command:focus')
    await fill('#command', 'S-05')
    key(command, 'Enter')
    // Expanding the table unmounts the SVG. Use the newly focused target.
    key(await wait('[data-pfd-stream=s-liq][aria-pressed=true]:focus'), 'Enter')
    await wait('#stream-card:focus')
    assert(!find('#back-to-table') && studio().dataset.result === original &&
      studio().dataset.dirty === 'false', 'search changed applied result or inherited table origin')
    await pick('[data-field=heaterDuty]')
    const draft = await wait('#spec-value')
    assert(draft.value === '40000' && find('.spec small').textContent.includes('35 kW'), 'draft lost')
    key(draft, 'Enter')
    const raised = await result(true, original)
    await save()
    const header = box('.card header')
    const tabs = box('.card-tabs')
    const switchTab = async (from, keyName, index) => {
      key(await wait('#card-tab-' + from), keyName)
      await wait('#card-tab-' + index + '[aria-selected=true]:focus')
      assert(box('.card header').top === header.top && box('.card-tabs').top === tabs.top, 'card header moved')
    }
    await switchTab(0, 'ArrowRight', 1)
    assert(find('.port-reading') && find('.card').textContent.includes('40000.000000'), 'actual heater duty')
    await switchTab(1, 'End', 2)
    assert(find('.connections').textContent.includes('S-02'), 'heater outlet')
    await switchTab(2, 'ArrowRight', 0)
    await switchTab(0, 'ArrowLeft', 2)
    await switchTab(2, 'Home', 0)
    assert(find('#spec-value').value === '40000' && studio().dataset.result === raised, 'tabs changed the input')
    for (const [id, value] of [['s-feed', '330.00'], ['s-heated', '357.58'], ['s-vap', '5.0713'], ['s-liq', '4.9287']]) {
      assert(find('.readings [data-stream=' + id + ']').textContent.includes(value), id + ' reading')
    }
    key(find('.process-diagram'), 'h')
    await wait('.process-diagram[data-pan=true]')
    await click('.readings .show-flows')
    await wait('table[aria-label="流股工况"]')
    assert(find('[data-row=s-heated]').textContent.includes('E-101 → VLV-101'), 'flow endpoints')
    await click('.table-tabs button:last-child')
    await wait('table[aria-label="流股摩尔组成"]')
    const position = () => {
      const box = find('.sheet-body > .grid-scroll')
      return [box.scrollLeft, box.scrollTop, box.parentElement.scrollTop]
    }
    for (const [id, mode, details] of [
      ['s-vap', 'bottom', false], ['s-liq', 'bottom', true],
      ['s-vap', 'bottom', true], ['s-liq', 'bottom', false],
      ['s-vap', 'expanded', true], ['s-liq', 'expanded', false],
      ['s-vap', 'expanded', false], ['s-liq', 'expanded', true],
    ]) {
      if (mode === 'expanded' && find('.stream-table.bottom')) await click('.table-bar > button:not([aria-label])')
      await wait('.stream-table.' + mode)
      const row = '[data-row=' + id + ']'
      await pick(row + ' td[data-number][tabindex]')
      await wait(row + '[aria-selected=true]')
      if (mode === 'bottom' && id === 's-vap' && !details) {
        const cell = find(row + ' td[data-number][tabindex]')
        cell.focus()
        window.getSelection().removeAllRanges()
        const copy = new Event('copy', { bubbles: true, cancelable: true })
        const clipboard = new Map()
        Object.defineProperty(copy, 'clipboardData', { value: { setData: (type, text) => clipboard.set(type, text) } })
        cell.dispatchEvent(copy)
        assert(copy.defaultPrevented && clipboard.get('text/plain') === '39.184365' &&
          find(row + '[aria-selected=true] td:focus') && !find('#back-to-table'), 'copy changed row or value')
      }
      const box = find('.sheet-body > .grid-scroll')
      assert(box.querySelectorAll('tr[data-row]').length === 5, 'stream count')
      const edge = mode === 'bottom' && id === 's-liq'
      if (mode === 'bottom' && innerHeight >= 650) {
        assert(box.scrollHeight <= box.clientHeight + 1, 'five material rows should fit the natural sheet')
      }
      // Keep the partial-last-row regression independent of natural sheet
      // height. Apply the same constraint to the remounted table on return.
      const sheet = document.styleSheets[0]
      if (edge) {
        sheet.insertRule('.studio .stream-table.bottom { max-height: 208px }', 0)
        sheet.insertRule('.studio .stream-table.bottom table { min-width: 1400px }', 0)
      }
      box.scrollLeft = 73
      box.scrollTop = edge ? box.scrollHeight - box.clientHeight - 11 : 47
      box.parentElement.scrollTop = 31
      await nextFrame()
      const before = position()
      if (edge) {
        const button = find(row + ' button').getBoundingClientRect()
        const bottom = box.getBoundingClientRect().bottom
        assert(button.top < bottom && button.bottom > bottom, 'last tag must be partly visible')
      }
      assert(box.scrollWidth <= box.clientWidth || before[0] > 0, 'horizontal scroll')
      assert(box.scrollHeight <= box.clientHeight || before[1] > 0, 'vertical scroll')
      await click(row + ' button')
      const stream = await wait('[data-pfd-stream=' + id + '][aria-pressed=true]:focus')
      assert(find('.process-diagram[data-pan=false]'), 'locate left the pan tool active')
      const back = await wait('.quick #back-to-table:enabled')
      assert(!find('.card'), 'return to diagram opened a card')
      await nextFrame()
      const rect = back.getBoundingClientRect()
      assert(document.elementFromPoint(rect.left + rect.width / 2, rect.top + rect.height / 2)?.closest('button') === back,
        'return to table is not reachable')
      const returnedView = find('.process-diagram').getAttribute('viewBox')
      assert(returnedView === fullView, 'table changed fitted view ' + [mode, id, details, fullView, returnedView].join(' / '))
      if (details) {
        key(stream, 'Enter')
        await wait('#stream-card:focus')
        await wait('.card #back-to-table:enabled')
        assert(find('#stream-card').textContent.includes('流股详情'), 'stream details')
      }
      // On macOS an AXPress on Return can reveal the focused last tag again
      // after focus({preventScroll:true}). Reproduce that late scroll in WebKit.
      let shifted = false
      const expected = before.slice()
      if (edge) {
        const lateReveal = e => {
          if (!e.target.matches(row + ' button')) return
          document.removeEventListener('focusin', lateReveal)
          const grid = e.target.closest('.grid-scroll')
          queueMicrotask(() => {
            // An immediate wheel gesture takes precedence over restoring the old position.
            if (!details) grid.dispatchEvent(new WheelEvent('wheel', { bubbles: true, deltaY: 11 }))
            grid.scrollTop = grid.scrollHeight
            shifted = grid.scrollTop !== before[1]
            if (!details) expected[1] = grid.scrollTop
          })
        }
        document.addEventListener('focusin', lateReveal)
      }
      await click('#back-to-table')
      await wait('.stream-table.' + mode + ' ' + row + '[aria-selected=true] button:focus')
      await nextFrame()
      assert(!edge || shifted, 'missing simulated late reveal')
      assert(find('.table-tabs button:last-child[aria-pressed=true]') &&
        position().every((v, i) => v === expected[i]), mode + ' ' + id + ' return ' + expected + ' -> ' + position())
      if (edge) {
        assert(before[0] === 73, 'missing horizontal scroll fixture')
        sheet.deleteRule(0)
        sheet.deleteRule(0)
      }
    }
    await click('[data-row=s-liq] button')
    await wait('.quick #back-to-table')
    await pick('[data-pfd-unit=u-flash]')
    await wait('[data-pfd-unit=u-flash][aria-pressed=true]:focus')
    assert(!find('#back-to-table') && !find('.card'), 'stale return or open card after changing unit')
    await click('#show-streams')
    await pick('[data-row=s-vap] td[data-number][tabindex]')
    await wait('[data-row=s-vap][aria-selected=true]')
    await click('#status')
    await click('#pause-auto')
    await click('#status')
    await wait('#resume-auto:enabled')
    assert(studio().dataset.result === raised, 'pause lost current result')
    await click('#status')
    await click('#undo')
    await wait('.studio:not([data-result]) [data-row=s-vap] button:disabled')
    assert(document.querySelectorAll('tr[data-row]').length === 5 && !find('[data-row] td[tabindex]') &&
      !find('[data-row] button:enabled') && !find('#back-to-table'), 'stale rows')
    find('[data-row=s-vap] button').click()
    assert(find('.stream-table') && !find('#back-to-table'), 'stale navigation')
    await click('#resume-auto')
    const reverted = await result(false, raised)
    assert(reverted !== original && !find('[data-row][aria-selected=true]'), 'undo reused stale result')
    await save()
    await click('#show-streams')
    await pick('[data-field=heaterDuty] [data-quick]')
    await wait('#spec-value:focus')
    key(await text('40000'), 'Enter')
    const automatic = await result(true, reverted)
    await click('#undo')
    await result(false, automatic)
  }
  document.title = 'rf-smoke:close'
  const first = await wait('dialog #return:focus')
  const last = Array.from(document.querySelectorAll('dialog button:enabled')).at(-1)
  assert(!key(first, 'Tab', { shiftKey: true }) && document.activeElement === last, 'reverse dialog wrap')
  assert(!key(last, 'Tab') && document.activeElement === first, 'forward dialog wrap')
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
