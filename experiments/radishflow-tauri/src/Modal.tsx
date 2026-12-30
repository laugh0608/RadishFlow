import { useLayoutEffect, useRef, type ReactNode } from 'react'

type Props = { titleId: string, cancel: () => void, children: ReactNode }

export function Modal({ titleId, cancel, children }: Props) {
  const ref = useRef<HTMLDialogElement>(null)
  useLayoutEffect(() => {
    const dialog = ref.current!
    dialog.showModal()
    return () => dialog.close()
  }, [])
  return <dialog ref={ref} aria-labelledby={titleId} onCancel={e => { e.preventDefault(); cancel() }}
    onKeyDown={e => {
      // WebKit can tab out of the WebView even with a modal dialog open.
      if (e.key !== 'Tab' || e.altKey || e.ctrlKey || e.metaKey || e.nativeEvent.isComposing || e.keyCode === 229) return
      const fields = e.currentTarget.querySelectorAll<HTMLElement>('input:enabled, button:enabled')
      const first = fields[0]
      const last = fields[fields.length - 1]
      if (e.target === e.currentTarget || e.target === (e.shiftKey ? first : last)) {
        e.preventDefault()
        const next = e.shiftKey ? last : first
        next?.focus()
      }
    }}>{children}</dialog>
}
