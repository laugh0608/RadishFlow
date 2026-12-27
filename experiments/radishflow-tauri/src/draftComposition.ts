// A single field owns its marked text. The browser may send the confirming
// Enter before compositionend, or immediately after it with isComposing=false.
type Key = Pick<KeyboardEvent, 'key' | 'keyCode' | 'isComposing' | 'repeat' |
  'shiftKey' | 'ctrlKey' | 'metaKey' | 'altKey'>

export function draftComposition(
  preview: (text: string | null) => void,
  change: (text: string) => void,
  cancelEnter: () => void,
) {
  let marked: string | null = null
  let ending: number | undefined
  let cancelled = false

  function settle() {
    clearTimeout(ending)
    ending = undefined
    const text = marked
    marked = null
    preview(null)
    if (!cancelled && text !== null) change(text)
  }

  function start(text: string) {
    if (ending !== undefined) settle()
    cancelEnter()
    cancelled = false
    marked = text
    preview(text)
  }

  function end(text: string, data: string) {
    if (marked === null || ending !== undefined) return
    cancelled = data === ''
    marked = text
    preview(text)
    // Coalesce a trailing input in the same turn. A mouse selection has
    // no keyup, so the next independent Enter must not stay blocked.
    ending = setTimeout(settle, 0)
  }

  function input(text: string, composing: boolean) {
    if (marked === null) {
      if (composing) start(text)
      else change(text)
      return
    }
    marked = text
    preview(text)
  }

  function enter(key: Key) {
    if (key.isComposing || key.keyCode === 229) {
      cancelEnter()
      return false
    }
    return marked === null && key.key === 'Enter' && !key.repeat && !key.shiftKey &&
      !key.ctrlKey && !key.metaKey && !key.altKey
  }

  function blur() {
    if (marked === null) return
    if (ending === undefined) cancelled = true
    settle()
  }

  function dispose() {
    clearTimeout(ending)
    ending = undefined
    marked = null
  }

  return { start, input, end, enter, blur, dispose,
    keyUp() { if (ending !== undefined) settle() } }
}
