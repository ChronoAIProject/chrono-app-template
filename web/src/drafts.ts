// Only a localized warning lives in the DOM. Draft contents stay in React state.
export function confirmDiscard(root: ParentNode = document) {
  const prompt = root.querySelector<HTMLFormElement>('form[data-draft]')?.dataset.draft
  return !prompt || window.confirm(prompt)
}

export function guardUnload(event: BeforeUnloadEvent) {
  if (!document.querySelector('form[data-draft]')) return
  event.preventDefault()
  event.returnValue = true
}
