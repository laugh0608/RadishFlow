import { useLayoutEffect, useRef, type ReactNode } from 'react'

type Props = { id?: string, className?: string, titleId: string, cancel: () => void, children: ReactNode }

export function Modal({ id, className, titleId, cancel, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return <dialog id={id} ref={ref} className={className} aria-labelledby={titleId} onCancel={e => { e.preventDefault(); cancel() }}
    onKeyDown={e => {
      // Commands inside a dialog must not reach the canvas or its save handler.
      e.stopPropagation()
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') e.preventDefault()
      // WebKit can tab out of the WebView even with a modal dialog open.
      if (e.key !== 'Tab' || e.altKey || e.ctrlKey || e.metaKey || e.nativeEvent.isComposing || e.keyCode === 229) return
      const fields = e.currentTarget.querySelectorAll<HTMLElement>(
        'input:enabled, textarea:enabled, select:enabled, summary, button:enabled:not([tabindex="-1"]), [tabindex="0"]:not(:disabled)')
      const first = fields[0]
      const last = fields[fields.length - 1]
      if (e.target === e.currentTarget || e.target === (e.shiftKey ? first : last)) {
        e.preventDefault()
        const next = e.shiftKey ? last : first
        next?.focus()
      }
    }}>{children}</dialog>
}
