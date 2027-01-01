// Debug-only managed case. Exercise real WebView events, Rust validation,
// scheduling and persistence without touching the normal case library.
;(async () => {
  const find = selector => document.querySelector(selector)
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; ++i) {
      const value = check()
      if (value) return value
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    throw Error(what + ' · ' + (find('[role=alert]') ?? document.body).innerText.slice(0, 220))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const key = (input, key) => input.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }))
  const fill = (selector, value) => {
    const input = find(selector)
    assert(input && !input.readOnly, 'editable ' + selector)
    input.focus()
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, value)
    input.dispatchEvent(new Event('input', { bubbles: true }))
    return input
  }
  const idle = () => find('.studio[aria-busy=false][data-phase=idle]')
  const result = () => idle()?.dataset.result
  const updated = previous => wait('fresh result', () => result() && previous !== result() && result())
  const feed = async () => {
    key(await wait('[data-field=feedTemperature]'), 'Enter')
    await wait('.feed-spec')
  }
  const a = '[data-component-id=comp-a] input'
  const b = '[data-component-id=comp-b] input'
  const check = (t, p, f, x, y) => {
    const actual = ['#spec-value', '#feed-pressure', '#feed-flow', a, b].map(id => find(id)?.value)
    assert(actual.join() === [t, p, f, x, y].join(), 'unexpected inputs ' + actual)
  }
  const modify = () => {
    key(fill('#spec-value', '331'), 'Enter')
    assert(document.activeElement === find('#feed-pressure'), 'Enter moves to pressure')
    fill('#feed-pressure', '4.8')
    fill('#feed-flow', '11')
    fill(a, '23')
    fill(b, '17')
    assert(!find('#apply:enabled'), 'unreviewed input reached Apply')
  }

  await click('#new-case')
  await wait('#case-name')
  fill('#case-name', 'F-101 校验')
  await click('#create-case')
  await click('#package')
  await click('#select')
  await click('#confirm')
  const first = await updated()
  await click('#tray .dismiss')
  await feed()
  check(330, 5, 10, 22, 18)
  const panel = find('.feed-spec')
  assert(panel.scrollWidth <= panel.clientWidth && find('#apply').getBoundingClientRect().bottom <= innerHeight,
    'feed editor overflow at minimum window size')
  fill(a, '23')
  await wait('invalid composition', () => idle() && find('#feed-total .feed-error'))
  assert(!find('#apply:enabled') && first === result(), 'unbalanced recipe')
  fill('#feed-flow', '1e-')
  await wait('#feed-flow[aria-invalid=true]')
  key(find('#feed-flow'), 'Escape')
  await wait('restore flow only', () => idle() && find('#feed-flow').value === '10')
  assert(find(a).value === '23', 'Esc cleared a different cell')
  await click('#discard-draft')
  await wait('clean feed', () => idle() && find(a).value === '22')
  modify()
  await wait('#apply:enabled')
  check(331, 4.8, 11, 23, 17)
  assert(result() === first && find('#feed-total').textContent.includes('100 mol%'), 'draft replaced readings')
  key(await wait('[data-pfd-stream=s-feed]'), 'Enter')
  await click('#edit-feed-source')
  await wait('#apply:enabled')
  check(331, 4.8, 11, 23, 17)
  await click('#apply')
  const second = await updated(first)
  await click('#undo')
  await updated(second)
  check(330, 5, 10, 22, 18)
  const third = result()
  modify()
  await click('#apply')
  await updated(third)
  await click('#project')
  await click('#save')
  await wait('saved', () => idle()?.dataset.dirty === 'false')
  await click('#project')
  await click('#close-case')
  await click('#open-case')
  await wait('reopened', idle)
  await feed()
  check(331, 4.8, 11, 23, 17)
  assert(!result() && !find('#apply:enabled'), 'reopen must await explicit resume')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error ' + error })
