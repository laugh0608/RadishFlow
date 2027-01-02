// Three cold starts share the completed M04 drawing. The driver validates
// the saved inputs independently after each process exits.
;(async () => {
  const stage = '__CASE__'
  const find = selector => document.querySelector(selector)
  const all = selector => [...document.querySelectorAll(selector)]
  const assert = (ok, what) => { if (!ok) throw Error(what) }
  const idle = () => find('.studio[data-authoring=true][data-phase=idle][aria-busy=false]')?.dataset
  const clean = () => idle()?.dirty === 'false' && idle().layoutDirty === 'false'
  const wait = async (what, check = () => find(what)) => {
    for (let i = 0; i < 200; i++) {
      const value = check()
      if (value) return value
      if (find('.connecting button')) break
      await new Promise(resolve => setTimeout(resolve, 40))
    }
    const context = find('[role=alert], dialog[open], #tray') ?? document.body
    throw Error(what + ' · ' + context.innerText.slice(0, 300))
  }
  const click = async selector => (await wait(selector + ':enabled')).click()
  const hit = el => el.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1, cancelable: true }))
  const feeds = () => all('svg [data-unit-kind=feed]').sort((a, b) => +a.dataset.y - +b.dataset.y)
  const outlet = i => feeds()[i].querySelector('[data-port=outlet]')
  const connected = i => outlet(i).dataset.portStream
  const flow = () => connected(0) || connected(1)
  const graph = () => all('svg [data-pfd-stream]')
  const checked = () => all('[data-component] input:checked')
    .map(input => input.closest('[data-component]').dataset.component).sort().join()
  const subset = 'comp-a,comp-b'

  async function confirmPackage() {
    await click('#package')
    await click('#select')
    await wait('#confirm:enabled')
    assert(find('#wire-tool:disabled') && find('#add-unit:disabled'), 'candidate allowed a graph edit')
    assert(clean() && idle().packageBound === 'false', 'preview applied package')
    if (stage === 'basis') {
      assert(checked() === subset + ',comp-c,comp-d', 'first preview did not select the whole bundle')
      await click('[data-component=comp-d] input')
      await click('[data-component=comp-c] input')
    }
    await wait('selected components', () => checked() === subset)
    await click('#confirm')
    await wait('confirmed package', () => idle()?.packageBound === 'true' && !find('#confirm'))
    assert(stage === 'basis' ? idle().dirty === 'true' : clean(), 'wrong change state after binding')
    await click('#tray .dismiss')
    await wait('closed package panel', () => !find('#tray'))
  }

  const fields = ['#spec-value', '#feed-pressure', '#feed-flow', '#feed-fraction-comp-a', '#feed-fraction-comp-b']
  const values = ['330', '4.8', '11', '100', '0']
  function checkFeed(blank = false) {
    assert(all('.feed-fraction').length === 2, 'wrong composition size')
    const actual = fields.map(id => find(id).value)
    assert(actual.every((v, i) => v === (blank ? '' : values[i])), 'unexpected feed inputs ' + actual)
  }

  async function editRecipe() {
    const device = feeds()[0]
    device.focus()
    device.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await wait('.feed-spec')
    checkFeed(true)
    const units = ['#spec-value-unit', '#feed-pressure-unit', '#feed-flow-unit', '#feed-composition-unit']
    assert(units.map(id => find(id).value).join() === 'K,MPa,mol/s,mol%', 'unexpected feed units')
    for (let i = 0; i < 3; i++) {
      const input = find(fields[i])
      input.focus()
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(input, values[i])
      input.dispatchEvent(new Event('input', { bubbles: true }))
    }
    await wait('feed draft', () => idle() && find('#discard-draft:enabled'))
    assert(find('#wire-tool:disabled') && find('#undo:disabled'), 'unapplied input did not block graph changes')
    const anchor = find(fields[3])
    anchor.focus()
    const paste = new Event('paste', { bubbles: true, cancelable: true })
    Object.defineProperty(paste, 'clipboardData', {
      value: { getData: type => type === 'text/plain' ? '60\t40\r\n100\t0' : '' },
    })
    assert(!anchor.dispatchEvent(paste), 'paste escaped the composition editor')
    await wait('#paste-preview input:enabled')
    assert(all('#paste-preview tbody tr').length === 2 && find('#paste-accept:disabled'), 'implicit recipe')
    await click('#paste-preview input[value="1"]')
    await click('#paste-accept')
    await wait('#apply:enabled')
    assert(find('#revert-paste:enabled'), 'missing draft rollback')
    checkFeed()
    await click('#apply')
    await wait('applied feed', () => idle() && find('#wire-tool:enabled') && find('#apply:disabled'))
    checkFeed()

    // A zero fraction is still an explicit reference to the component.
    await click('#package')
    await click('#select')
    await wait('#confirm:enabled')
    assert(checked() === subset, 'editing changed basis')
    await click('[data-component=comp-b] input')
    await wait('blocked referenced component', () =>
      find('#confirm:disabled') && find('#component-warning')?.textContent.includes(flow()))
    await click('#discard-package')
    await wait('discard candidate', () => idle()?.packageBound === 'true' && !find('#confirm'))
    await click('#tray .dismiss')
  }

  async function rewire() {
    const id = flow()
    await click('#wire-tool')
    await wait('#wire-panel')
    hit(graph().find(s => s.dataset.pfdStream === id))
    await wait('selected feed', () => find('#wire-stream')?.value === id)
    hit(outlet(1))
    await click('#wire-preview')
    await wait('dialog.topology-review')
    assert(find('dialog.topology-review').textContent.includes('重新核对'), 'missing change of source warning')
    await click('#confirm-topology')
    const changed = () => idle()?.reviews === '1' && connected(1) === id && !connected(0)
    await wait('new owner needs review', changed)
    await click('#undo')
    await wait('original owner confirmed', () => idle()?.reviews === '0' && connected(0) === id && !connected(1))
    await click('#redo')
    await wait('review restored with new owner', changed)
  }

  async function review() {
    assert(idle().reviews === '1' && connected(1) && !connected(0), 'pending review lost at reopen')
    hit(graph().find(s => s.dataset.pfdStream === flow()))
    await click('#edit-feed-source')
    await wait('#confirm-feed-review:enabled')
    checkFeed()
    assert(feeds()[1].getAttribute('aria-pressed') === 'true' && find('#apply:disabled'), 'wrong review target')
    await click('#confirm-feed-review')
    await wait('same inputs reviewed', () => idle()?.reviews === '0' && idle().dirty === 'true')
    assert(find('#undo:disabled') && !find('#confirm-feed-review:enabled'), 'review created a document command')
    checkFeed()
  }

  async function save() {
    await click('#project')
    await click('#save')
  }

  await click('.case-item[data-authoring=true]')
  await click('.case-preview[data-authoring=true] #open-case')
  await wait('open model', () => clean() && idle().reviewing === 'true' && feeds().length === 2 && graph().length === 5)
  assert(idle().caseSchema === (stage === 'basis' ? '5' : '6') && idle().packageBound === 'false', 'automatic binding')
  assert(idle().reviews === (stage === 'review' ? '1' : '0'), 'wrong reviews at load')
  await confirmPackage()
  if (stage === 'basis') {
    await editRecipe()
    await save()
    await click('#cancel-upgrade')
    await wait('cancel upgrade', () => idle()?.caseSchema === '5' && idle().dirty === 'true' && !find('#confirm-upgrade'))
    assert(idle().packageBound === 'true', 'lost binding on cancel')
    await save()
    await click('#confirm-upgrade')
  } else {
    if (stage === 'source') await rewire()
    else await review()
    await save()
  }
  await wait('published v6', () => clean() && idle().caseSchema === '6')
  assert(idle().reviews === (stage === 'source' ? '1' : '0'), 'wrong reviews after save')
  await click('#project')
  await click('#close-case')
  await wait('.case-item[data-authoring=true]')
  document.title = 'rf-smoke:close'
  await click('#discard')
})().catch(error => { document.title = 'rf-smoke:error __CASE__ ' + error })
