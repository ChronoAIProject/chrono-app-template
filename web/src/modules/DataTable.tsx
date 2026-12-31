import { useState } from 'react'
import type { ReactNode } from 'react'
import { ArrowDown, ArrowUp, ArrowUpDown, ChevronLeft, ChevronRight, Search } from 'lucide-react'
import type { Locale } from '../locale'
import { messages } from '../messages'
import { Button, Feedback } from '../ui/Controls'
import { tablePage } from './data'
import type { SortValue } from './data'

export type Column<T> = {
  label: string
  render: (row: T) => ReactNode
  value: (row: T) => SortValue
}

type Props<T> = {
  locale: Locale
  rows: T[]
  columns: Column<T>[]
  rowKey: (row: T) => string
  searchText: (row: T) => string
  caption: string
  empty: string
  initialSort: number
  size?: number
}

export function DataTable<T>({ locale, rows, columns, rowKey, searchText, caption, empty, initialSort, size = 8 }: Props<T>) {
  const t = messages(locale, 'modules')
  const [term, setTerm] = useState('')
  const [page, setPage] = useState(0)
  const [{ index, ascending }, setSort] = useState({ index: initialSort, ascending: false })
  const search = term.trim().toLocaleLowerCase(locale)
  const { items, current, pages, total } = tablePage(rows,
    row => searchText(row).toLocaleLowerCase(locale).includes(search), columns[index].value, ascending, page, size, locale)
  function sort(next: number) {
    setSort({ index: next, ascending: next !== index || !ascending })
    setPage(0)
  }
  return <div className="data-grid">
    <div className="tools-row data-controls">
      <label className="data-search"><Search size={17} aria-hidden="true" />
        <input value={term} type="search" aria-label={t.search} placeholder={t.search}
          onChange={e => { setTerm(e.target.value); setPage(0) }} />
      </label>
      <span role="status">{t.results.replace('{count}', String(total))}</span>
    </div>
    {items.length ? <>
      <div className="data-scroll" role="region" aria-label={caption} tabIndex={0}>
        <table aria-label={caption}>
          <thead><tr>{columns.map(({ label }, i) => {
            const Icon = index !== i ? ArrowUpDown : ascending ? ArrowUp : ArrowDown
            return <th scope="col" key={i} aria-sort={index === i ? ascending ? 'ascending' : 'descending' : undefined}>
              <button type="button" onClick={() => sort(i)}>{label}<Icon size={14} aria-hidden="true" /></button>
            </th>
          })}</tr></thead>
          <tbody>{items.map(row => <tr key={rowKey(row)}>
            {columns.map(({ render }, i) => <td key={i}>{render(row)}</td>)}
          </tr>)}</tbody>
        </table>
      </div>
      <div className="tools-row data-pages">
        <Button color="secondary" onPress={() => setPage(current - 1)} isDisabled={current === 0}
          iconLeading={<ChevronLeft size={15} aria-hidden="true" />}>{t.previous}</Button>
        <span role="status">{t.page.replace('{page}', String(current + 1)).replace('{pages}', String(pages))}</span>
        <Button color="secondary" onPress={() => setPage(current + 1)} isDisabled={current + 1 === pages}>
          {t.next}<ChevronRight size={15} aria-hidden="true" />
        </Button>
      </div>
    </> : <Feedback kind="info" action={search && <Button color="secondary" onPress={() => {
      setTerm(''); setPage(0)
    }}>{t.clear}</Button>}>{search ? t.noResults : empty}</Feedback>}
  </div>
}
