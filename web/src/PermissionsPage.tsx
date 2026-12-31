import { permissionView, savePermission } from './browserPolicy.ts'
import { Fragment, useCallback, useEffect, useRef, useState } from 'react'
import { ArrowLeft, BookOpen, RefreshCw } from 'lucide-react'
import { Badge, Button, Feedback } from './ui/Controls'
import { pageHref } from './locale'
import type { Locale } from './locale'
import { messages } from './messages'
import { accountRuleLists, claimFields, conditionBranches, invalidatesEditor, requestClaimOptions, requestPermissions, reviewPermissionDraft, sameFields, sameMembers, siteClaimValues, validClaimValue, validServiceAccountSubject } from './permissions'
import type { AccountRuleList, ClaimField, ClaimOptions, FieldConditions, PermissionAction, PermissionChange, PermissionPolicy } from './permissions'
import type { BrowserAccount } from './useBrowserAccount'
import './permissions.css'

type Copy = Record<string, string>

function label(copy: Copy, kind: 'action' | 'role', id: string) {
  return copy[kind + '.' + id] ?? id
}

function roleNames(copy: Copy, roles: string[], locale: Locale) {
  return roles.length ? new Intl.ListFormat(locale, { type: 'disjunction' }).format(roles.map(role => label(copy, 'role', role))) : copy.none
}

function ConditionSummary({ fields, copy, locale }: { fields: FieldConditions; copy: Copy; locale: Locale }) {
  const active = claimFields.filter(field => fields[field] !== undefined)
  if (active.length === 0) return <>{copy.noCondition}</>
  const alternatives = new Intl.ListFormat(locale, { type: 'disjunction' })
  return <ul className="condition-summary">{active.map(field => <li key={field}>
    {copy['claim.' + field]} · {fields[field]!.length === 0 ? copy.chooseValue :
      alternatives.formatToParts(fields[field]!).map((part, index) => part.type === 'element'
        ? <code key={index}><bdi>{part.value}</bdi></code> : part.value)}
  </li>)}</ul>
}

function BranchSummary({ branches, copy, locale }: { branches: FieldConditions[]; copy: Copy; locale: Locale }) {
  if (branches.length === 0) return <>{copy.noCondition}</>
  return <div className="branch-summary">{branches.map((fields, i) => <div key={i}>
    {i > 0 && <strong>{copy.or}</strong>}
    <ConditionSummary fields={fields} copy={copy} locale={locale} />
  </div>)}</div>
}

function AccountListSummary({ subjects, empty }: { subjects: string[]; empty: string }) {
  if (subjects.length === 0) return <>{empty}</>
  return <ul className="condition-summary">{subjects.map(subject => <li key={subject}>
    <code><bdi>{subject}</bdi></code>
  </li>)}</ul>
}

const listLabels: Record<AccountRuleList, { title: string; id: string; help: string; add: string; summary: string; empty: string }> = {
  serviceAccountSubjects: { title: 'serviceAccounts', id: 'serviceAccountId', help: 'serviceAccountHelp', add: 'addServiceAccount', summary: 'serviceAccountPreview', empty: 'noServiceAccounts' },
  verifiedServiceAccountSubjects: { title: 'verifiedAccounts', id: 'serviceAccountId', help: 'verifiedAccountHelp', add: 'registerAccount', summary: 'verifiedAccounts', empty: 'none' },
}

function AccountListEditor({ list, ids, draft, copy, disabled, scope, setIds, setDraft }: {
  list: AccountRuleList; ids: string[]; draft: string; copy: Copy; disabled: boolean; scope?: string
  setIds: (ids: string[]) => void; setDraft: (value: string) => void
}) {
  const input = useRef<HTMLInputElement>(null)
  const labels = listLabels[list]
  const duplicate = ids.includes(draft)
  const canAdd = validServiceAccountSubject(draft) && !duplicate
  const helpId = list + '-help'
  function add() {
    if (!canAdd) return
    setIds([...ids, draft])
    setDraft('')
    input.current?.focus()
  }
  return <fieldset className="service-account-condition" disabled={disabled}>
    <legend>{copy[labels.title]}</legend>
    {scope && <p>{copy.serviceAccountScope} <code><bdi>{scope}</bdi></code></p>}
    <div className="condition-values">
      {ids.length > 0 && <ul>{ids.map(id => <li key={id}>
        <code><bdi>{id}</bdi></code>
        <button type="button" className="secondary-button" aria-label={copy.removeValue.replace('{value}', id)}
          onClick={() => { setIds(ids.filter(value => value !== id)); input.current?.focus() }}>{copy.remove}</button>
      </li>)}</ul>}
      <label>{copy[labels.id]}
        <input ref={input} type="text" value={draft} spellCheck={false} autoCapitalize="none"
          autoComplete="off" dir="ltr" aria-describedby={helpId} aria-invalid={!!draft && !canAdd}
          onChange={event => setDraft(event.currentTarget.value)}
          onKeyDown={event => {
            if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
              event.preventDefault()
              add()
            }
          }} />
      </label>
      <small id={helpId}>{copy[labels.help]}</small>
      {draft && <small role="status">{duplicate ? copy.duplicateValue : canAdd ? copy.pendingValue : copy.invalidServiceAccount}</small>}
      <button type="button" className="secondary-button" onClick={add} disabled={!canAdd}>{copy[labels.add]}</button>
    </div>
  </fieldset>
}

function AccountSummaries({ action, lists, copy }: {
  action: PermissionAction; lists: Partial<Record<AccountRuleList, string[]>>; copy: Copy
}) {
  return accountRuleLists.map(list => {
    const ids = lists[list]
    if (action[list] === undefined || ids === undefined) return null
    const labels = listLabels[list]
    return <Fragment key={list}><dt>{copy[labels.summary]}</dt><dd><AccountListSummary subjects={ids} empty={copy[labels.empty]} /></dd></Fragment>
  })
}

type BranchDraft = { id: number; fields: FieldConditions; pending: Partial<Record<ClaimField, string>> }

type RoleChoice = { custom: boolean; selected: string[] }

function RoleEditor({ channel, choice, change, roles, defaults, copy, locale, disabled }: {
  channel: 'webRoles' | 'agentRoles'; choice: RoleChoice; change: (choice: RoleChoice) => void
  roles: string[]; defaults: string[]; copy: Copy; locale: Locale; disabled: boolean
}) {
  return <fieldset disabled={disabled}>
    <legend>{copy[channel]}</legend>
    <label><input type="radio" name={channel} checked={!choice.custom}
      onChange={() => change({ ...choice, custom: false })} />
      {copy.useDefault.replace('{roles}', roleNames(copy, defaults, locale))}</label>
    <label><input type="radio" name={channel} checked={choice.custom}
      onChange={() => change({ ...choice, custom: true })} />{copy.useCustom}</label>
    {choice.custom && <div className="permission-choices">{roles.map(role => <label key={role}>
      <input type="checkbox" checked={choice.selected.includes(role)} onChange={event => change({
        custom: true, selected: event.currentTarget.checked
          ? [...choice.selected, role] : choice.selected.filter(item => item !== role),
      })} />{label(copy, 'role', role)}</label>)}</div>}
  </fieldset>
}

function RuleEditor({ action, initial, policy, copy, locale, saving, blocked, save, cancel, invalidate }: {
  initial: PermissionAction; blocked: boolean; invalidate: (code: string) => void
  action: PermissionAction; policy: PermissionPolicy; copy: Copy; locale: Locale
  saving: boolean; save: (change: PermissionChange) => void; cancel: () => void
}) {
  const [web, setWeb] = useState({ custom: initial.overridden, selected: initial.roles })
  const [agent, setAgent] = useState({ custom: initial.agentRolesOverridden, selected: initial.agentRoles })
  const [lists, setLists] = useState<Record<AccountRuleList, string[]>>({
    serviceAccountSubjects: initial.serviceAccountSubjects,
    verifiedServiceAccountSubjects: initial.verifiedServiceAccountSubjects ?? [],
  })
  const [drafts, setDrafts] = useState({ serviceAccountSubjects: '', verifiedServiceAccountSubjects: '' })
  const original = conditionBranches(action.proxyCondition)
  const [branches, setBranches] = useState<BranchDraft[]>(() => conditionBranches(initial.proxyCondition).map((fields, id) => ({ fields, id, pending: {} })))
  const nextId = useRef(branches.length)
  const nextFocus = useRef<string | null>(null)
  const [options, setOptions] = useState<ClaimOptions | null>(null)
  const [optionsError, setOptionsError] = useState('')
  const [attempt, setAttempt] = useState(0)
  const needsOptions = branches.some(branch => Object.keys(branch.fields).length > 0)
  useEffect(() => {
    if (!needsOptions) return
    const controller = new AbortController()
    setOptions(null)
    setOptionsError('')
    requestClaimOptions(policy.subject, policy.organizationId, controller.signal).then(result => {
      if (!controller.signal.aborted) setOptions(result)
    }).catch(failure => {
      if (controller.signal.aborted) return
      const code = failure instanceof Error ? failure.message : ''
      if (invalidatesEditor(code)) invalidate(code)
      else setOptionsError('optionsUnavailable')
    })
    return () => controller.abort()
  }, [needsOptions, policy.subject, policy.organizationId, attempt, invalidate])

  // Restore keyboard focus after adding or removing a condition group.
  useEffect(() => {
    if (!nextFocus.current) return
    document.getElementById(nextFocus.current)?.focus()
    nextFocus.current = null
  }, [branches])

  function updateBranch(id: number, edit: (branch: BranchDraft) => BranchDraft) {
    setBranches(previous => previous.map(branch => branch.id === id ? edit(branch) : branch))
  }

  const conditionChanged = branches.length !== original.length ||
    branches.some((branch, i) => !sameFields(branch.fields, original[i]))
  const pendingValue = branches.some(branch => Object.values(branch.pending).some(Boolean))
  const validConditions = !pendingValue && branches.every(branch => {
    const values = Object.values(branch.fields)
    return values.length > 0 && values.every(selected => selected.length > 0)
  })
  const valid = validConditions && !Object.values(drafts).some(Boolean)
  const listChanges: Partial<Record<AccountRuleList, string[]>> = {}
  for (const list of accountRuleLists) {
    const saved = action[list]
    if (saved && !sameMembers(saved, lists[list])) listChanges[list] = lists[list]
  }
  const webRoles = web.custom ? web.selected : action.defaultRoles
  const agentRoles = agent.custom ? agent.selected : action.defaultAgentRoles
  const webChanged = web.custom !== action.overridden || !sameMembers(webRoles, action.roles)
  const agentChanged = agent.custom !== action.agentRolesOverridden || !sameMembers(agentRoles, action.agentRoles)
  const changed = conditionChanged || Object.keys(listChanges).length > 0 || webChanged || agentChanged

  const locked = saving || blocked
  const dirty = changed || !valid
  const canSave = savePermission(valid, changed, locked)

  return <form className="permission-editor" data-draft={dirty ? copy.discard : undefined} onSubmit={event => {
    event.preventDefault()
    if (!canSave) return
    const groups = branches.map(branch => branch.fields)
    save({ organizationId: policy.organizationId, revision: policy.revision, action: action.id,
      ...(webChanged && { roles: web.custom ? web.selected : null }),
      ...(agentChanged && { agentRoles: agent.custom ? agent.selected : null }),
      ...(conditionChanged && { proxyCondition: groups.length > 1 ? { anyOf: groups } : groups[0] ?? null }),
      ...listChanges })
  }}>
    <RoleEditor channel="webRoles" choice={web} change={setWeb} roles={policy.roles} defaults={action.defaultRoles}
      copy={copy} locale={locale} disabled={locked} />
    <RoleEditor channel="agentRoles" choice={agent} change={setAgent} roles={policy.roles} defaults={action.defaultAgentRoles}
      copy={copy} locale={locale} disabled={locked} />
    {accountRuleLists.map(list => action[list] !== undefined && <AccountListEditor key={list}
      list={list} ids={lists[list]} draft={drafts[list]} copy={copy} disabled={locked}
      scope={list === 'serviceAccountSubjects' ? action.serviceAccountScope : undefined}
      setIds={ids => setLists(previous => ({ ...previous, [list]: ids }))}
      setDraft={value => setDrafts(previous => ({ ...previous, [list]: value }))} />)}
    {action.supportsProxyCondition && <fieldset className="proxy-condition" disabled={locked}>
      <legend>{copy.proxyCondition}</legend>
      <p>{copy.proxyHelp}</p>
      {branches.map((branch, index) => <div className="condition-branch" key={branch.id}>
        {index > 0 && <p className="condition-or">{copy.or}</p>}
        <fieldset>
          <legend>{copy.branchTitle.replace('{number}', String(index + 1))}</legend>
          {claimFields.map(field => {
            const values = branch.fields[field]
            const available = options?.[field] ?? []
            const configured = siteClaimValues(policy.actions, field, available)
            const draft = branch.pending[field] ?? ''
            const duplicate = values?.includes(draft) ?? false
            const canAdd = validClaimValue(draft) && !duplicate

            function setPending(value: string) {
              updateBranch(branch.id, current => ({ ...current, pending: { ...current.pending, [field]: value } }))
            }
            function setValues(values: string[] | undefined, clearPending = values === undefined) {
              updateBranch(branch.id, current => {
                const fields = { ...current.fields }
                if (values === undefined) delete fields[field]
                else fields[field] = values
                return { ...current, fields, pending: clearPending ? { ...current.pending, [field]: '' } : current.pending }
              })
            }
            function addIdentifier() {
              if (!values || !canAdd) return
              setValues([...values, draft], true)
            }
            return <div key={field} className="condition-field">
              <label className="condition-toggle"><input type="checkbox" id={field === claimFields[0] ? 'permission-branch-' + branch.id : undefined} checked={values !== undefined}
                onChange={event => setValues(event.target.checked ? [] : undefined)} />
                {copy['claim.' + field]}</label>
              {values !== undefined && <div className="condition-values">
                {values.length > 0 && <ul>{values.map(value => <li key={value}><code><bdi>{value}</bdi></code>
                  {!available.includes(value) && !configured.includes(value) && <small>{copy.providedSource}</small>}
                  <button type="button" className="secondary-button"
                    aria-label={copy.removeValue.replace('{value}', () => value)}
                    onClick={() => setValues(values.filter(item => item !== value))}>{copy.remove}</button>
                </li>)}</ul>}
                <label>{copy.addValue.replace('{field}', copy['claim.' + field])}
                  <select value="" onChange={event => setValues([...values, event.target.value])}>
                    <option value="" disabled>{copy.chooseValue}</option>
                    {available.length > 0 && <optgroup label={copy.nyxidValues}>
                      {available.map(value => <option key={value} value={value} disabled={values.includes(value)}>{value}</option>)}
                    </optgroup>}
                    {configured.length > 0 && <optgroup label={copy.siteValues}>
                      {configured.map(value => <option key={value} value={value} disabled={values.includes(value)}>{value}</option>)}
                    </optgroup>}
                  </select>
                </label>
                {options && available.length === 0 && <small>{copy.noValues}</small>}
                <label>{copy.provideValue.replace('{field}', copy['claim.' + field])}
                  <textarea rows={1} value={draft} spellCheck={false} autoCapitalize="none"
                    aria-describedby={'provided-help-' + branch.id + '-' + field} aria-invalid={!!draft && !validClaimValue(draft)}
                    onChange={event => {
                      const value = event.currentTarget.value
                      setPending(value)
                    }}
                    onKeyDown={event => {
                      if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
                        event.preventDefault()
                        addIdentifier()
                      }
                    }} />
                </label>
                <small id={'provided-help-' + branch.id + '-' + field}>{copy.providedHelp}</small>
                {draft && <small role="status">{!validClaimValue(draft) ? copy.invalidValue :
                  duplicate ? copy.duplicateValue : copy.pendingValue}</small>}
                <button className="secondary-button" type="button" disabled={!canAdd}
                  onClick={addIdentifier}>{copy.useValue}</button>
                {values.length === 0 && !draft && <small>{copy.emptyCondition}</small>}
              </div>}
            </div>
          })}
          <button type="button" className="secondary-button" aria-label={copy.removeBranchNumber.replace('{number}', String(index + 1))}
            onClick={() => {
              const neighbor = branches[index + 1] ?? branches[index - 1]
              nextFocus.current = neighbor ? 'permission-branch-' + neighbor.id : 'permission-add-branch'
              setBranches(current => current.filter(item => item.id !== branch.id))
            }}>{copy.removeBranch}</button>
        </fieldset>
      </div>)}
      <button type="button" className="secondary-button add-branch" id="permission-add-branch" disabled={!validConditions}
        onClick={() => {
          const id = nextId.current++
          nextFocus.current = 'permission-branch-' + id
          setBranches(current => [...current, { id, fields: {}, pending: {} }])
        }}>{branches.length ? copy.addAlternative : copy.addBranch}</button>
      {needsOptions && <>
        <small>{copy.optionsScope}</small>
        {optionsError ? <div><p role="alert">{copy[optionsError]}</p>
          <button className="secondary-button" type="button" onClick={() => setAttempt(v => v + 1)}>{copy.retryOptions}</button>
        </div> : !options && <p role="status">{copy.loadingOptions}</p>}
      </>}
    </fieldset>}
    {dirty && <div className="permission-review">
      <div><h4>{copy.changes}</h4><Badge tone="brand">{copy.unsaved}</Badge></div>
      <div className="permission-comparison">
        <div><strong>{copy.before}</strong><RuleSummary action={action} copy={copy} locale={locale} /></div>
        <div><strong>{copy.after}</strong>
          <dl className="permission-mapping" aria-live="polite">
            <dt>{copy.webRoles}</dt><dd>{roleNames(copy, webRoles, locale)} · {web.custom ? copy.database : copy.code}</dd>
            <dt>{copy.agentRoles}</dt><dd>{roleNames(copy, agentRoles, locale)} · {agent.custom ? copy.database : copy.code}</dd>
            <AccountSummaries action={action} lists={lists} copy={copy} />
            {action.supportsProxyCondition && <><dt>{copy.proxyCondition}</dt>
              <dd>{pendingValue ? copy.pendingValue : !validConditions ? copy.incompleteBranch :
                <BranchSummary branches={branches.map(branch => branch.fields)} copy={copy} locale={locale} />}</dd></>}
          </dl>
        </div>
      </div>
    </div>}
    <dl className="permission-preview">
      <dt>{copy.webPreview}</dt><dd>{webRoles.length
        ? copy.rolePreview.replace('{roles}', roleNames(copy, webRoles, locale)) : copy.denyAll}</dd>
      <dt>{copy.agentPreview}</dt><dd>{agentRoles.length
        ? copy.agentRolePreview.replace('{roles}', roleNames(copy, agentRoles, locale)) : copy.denyAll}</dd>
      {!dirty && <AccountSummaries action={action} lists={lists} copy={copy} />}
    </dl>
    {!blocked && <div className="permission-controls">
      <Button type="submit" isLoading={saving} isDisabled={!canSave && !saving}>{saving ? copy.saving : copy.save}</Button>
      <Button color="secondary" isDisabled={saving} onPress={() => {
        if (!dirty || window.confirm(copy.discard)) cancel()
      }}>{copy.cancel}</Button>
    </div>}
  </form>
}

function RuleSummary({ action, copy, locale }: { action: PermissionAction; copy: Copy; locale: Locale }) {
  return <dl className="permission-mapping">
    <dt>{copy.webRoles}</dt><dd>{roleNames(copy, action.roles, locale)} · {action.overridden ? copy.database : copy.code}</dd>
    <dt>{copy.agentRoles}</dt><dd>{roleNames(copy, action.agentRoles, locale)} · {action.agentRolesOverridden ? copy.database : copy.code}</dd>
    <AccountSummaries action={action} lists={action} copy={copy} />
    {action.supportsProxyCondition && <>
      <dt>{copy.proxyCondition}</dt><dd><BranchSummary branches={conditionBranches(action.proxyCondition)}
        copy={copy} locale={locale} /></dd>
    </>}
  </dl>
}

type Recovery = {
  reason: string
  change: PermissionChange
  comparison?: { latest: PermissionPolicy; draft: PermissionAction }
}

function PolicyEditor({ subject, locale, refreshAccount }: { subject: string; locale: Locale; refreshAccount: () => Promise<void> }) {
  const copy = messages(locale, 'permissions')
  const [policy, setPolicy] = useState<PermissionPolicy | null>(null)
  const [editing, setEditing] = useState<PermissionAction | null>(null)
  const [generation, setGeneration] = useState(0)
  const [recovery, setRecovery] = useState<Recovery | null>(null)
  const [pending, setPending] = useState(false)
  const [error, setError] = useState('')
  const [saved, setSaved] = useState('')
  const current = useRef<AbortController | null>(null)

  const invalidate = useCallback((code: string) => {
    current.current?.abort()
    setPending(false)
    setError(code)
    setPolicy(null)
    setEditing(null)
    setRecovery(null)
    setSaved('')
  }, [])

  // A write is always explicit. Checking a conflict only reads and never retries a PUT.
  const synchronize = useCallback(async (mode?: { change: PermissionChange; compareWith?: PermissionPolicy }) => {
    current.current?.abort()
    const request = new AbortController()
    current.current = request
    setError('')
    setSaved('')
    setPending(true)
    if (!mode) { setPolicy(null); setEditing(null); setRecovery(null) }
    try {
      const confirmed = await requestPermissions(subject, request.signal, mode?.compareWith ? undefined : mode?.change)
      if (request.signal.aborted) return
      if (confirmed.currentRole !== 'admin') throw new Error('denied')
      if (mode?.compareWith) {
        const draft = reviewPermissionDraft(mode.compareWith, mode.change, confirmed)
        setRecovery({ reason: 'reviewLatest', change: mode.change, comparison: { latest: confirmed, draft } })
        return
      }
      setPolicy(confirmed)
      setEditing(null)
      setRecovery(null)
      if (mode) setSaved(mode.change.action)
    } catch (failure) {
      if (request.signal.aborted) return
      const code = failure instanceof Error ? failure.message : ''
      if (invalidatesEditor(code)) invalidate(code)
      else if (!mode) invalidate('unavailable')
      else setRecovery({ reason: mode.compareWith ? 'checkFailed' : code === 'conflict' ? code : 'saveFailed', change: mode.change })
    } finally {
      if (!request.signal.aborted) setPending(false)
    }
  }, [subject, invalidate])

  useEffect(() => {
    void synchronize()
    return () => { current.current?.abort(); current.current = null }
  }, [synchronize])

  if (error) return <Feedback kind="error" action={
    <Button color="secondary" iconLeading={<RefreshCw size={15} aria-hidden="true" />} onPress={() => {
      if (error === 'accountChanged' || error === 'signInRequired') void refreshAccount().then(() => {
        if (current.current) void synchronize()
      })
      else void synchronize()
    }}>{error === 'accountChanged' || error === 'signInRequired' ? copy.checkAccount : copy.reload}</Button>
  }>{copy[error]}</Feedback>
  if (!policy) return <Feedback kind="loading">{copy.loading}</Feedback>

  const compared = recovery?.comparison
  const currentAction = compared?.latest.actions.find(item => item.id === editing?.id)
  function discard() {
    setEditing(null)
    setRecovery(null)
    if (compared) setPolicy(compared.latest)
    else if (recovery) void synchronize()
  }

  return <>
    <dl className="permission-identity">
      <div><dt>{copy.organization}</dt><dd><code>{policy.organizationId}</code></dd></div>
      <div><dt>{copy.currentRole}</dt><dd>{label(copy, 'role', policy.currentRole)}</dd></div>
      <div><dt>{copy.version}</dt><dd>{policy.revision}</dd></div>
    </dl>
    <section aria-labelledby="action-heading" className="permission-panel">
      <header><h2 id="action-heading">{copy.actions}</h2>
        <Button color="secondary" isDisabled={pending || editing !== null} onPress={() => void synchronize()}
          iconLeading={<RefreshCw size={15} aria-hidden="true" />}>{copy.reload}</Button></header>
      {!policy.actions.length && <Feedback kind="info">{copy.noActions}</Feedback>}
      {policy.actions.map(action => <article key={action.id} className="permission-action">
        <div className="permission-row"><div><h3>{label(copy, 'action', action.id)}</h3>
          {copy['action.' + action.id] && <code>{action.id}</code>}</div>
          {editing?.id !== action.id && <Button color="secondary" isDisabled={pending || editing !== null}
            aria-label={copy.editFor.replace('{action}', label(copy, 'action', action.id))}
            onPress={() => { setEditing(action); setSaved('') }}>{copy.edit}</Button>}</div>
        <RuleSummary action={action} copy={copy} locale={locale} />
        {saved === action.id && <Feedback kind="success">{copy.saved.replace('{action}', label(copy, 'action', saved))}</Feedback>}
        {editing?.id === action.id && <>
          <RuleEditor key={generation} action={action} initial={editing} policy={policy} copy={copy} locale={locale}
            saving={pending && !recovery} blocked={Boolean(recovery)} invalidate={invalidate}
            save={change => void synchronize({ change })} cancel={discard} />
          {recovery && <div className="permission-recovery">
            <Feedback kind={compared ? 'info' : 'error'} action={!compared &&
              <Button color="secondary" isLoading={pending} onPress={() => void synchronize({ change: recovery.change, compareWith: policy })}>
                {copy.checkLatest}
              </Button>}>{copy[recovery.reason]}</Feedback>
            {!compared && <div className="permission-controls">
              <Button color="secondary" isDisabled={pending} onPress={() => { if (window.confirm(copy.discard)) discard() }}>
                {copy.cancel}
              </Button>
            </div>}
            {compared && currentAction && <>
              <strong>{copy.latest.replace('{version}', String(compared.latest.revision))}</strong>
              <RuleSummary action={currentAction} copy={copy} locale={locale} />
              <div className="permission-controls">
                <Button onPress={() => {
                  setGeneration(n => n + 1)
                  setPolicy(compared.latest)
                  setEditing(compared.draft)
                  setRecovery(null)
                }}>{copy.applyDraft}</Button>
                <Button color="secondary" onPress={() => { if (window.confirm(copy.discard)) discard() }}>{copy.useLatest}</Button>
              </div>
            </>}
          </div>}
        </>}
      </article>)}
    </section>
  </>
}

export function PermissionsPage({ locale, account }: { locale: Locale; account: BrowserAccount }) {
  const copy = messages(locale, 'permissions')
  const session = messages(locale, 'account')
  const subject = account.session?.user?.subject
  const view = permissionView(Boolean(account.error), Boolean(account.session), account.leaving, Boolean(subject))
  return <main className="shell permissions">
    <a className="back-link" href={pageHref(locale, 'account')}><ArrowLeft size={15} aria-hidden="true" />{session.title}</a>
    <header className="permissions-heading">
      <h1 id="permissions-heading" tabIndex={-1}>{copy.title}</h1>
      <a className="back-link" href={pageHref(locale, 'permission-guide')}><BookOpen size={16} aria-hidden="true" />{messages(locale, 'permissionGuide').title}</a>
    </header>
    {view === 'error' ? <Feedback kind="error" action={<Button color="secondary" onPress={() => void account.refresh()}>{session.check}</Button>}>
      {session[account.error]}
    </Feedback>
      : view === 'waiting' ? <Feedback kind="loading">{account.leaving ? session.signingOut : session.checking}</Feedback>
      : view === 'editor' ? <PolicyEditor key={subject} locale={locale} subject={subject!} refreshAccount={account.refresh} />
      : <p className="permission-state">{copy.signInRequired} <a href={pageHref(locale, 'account')}>{session.title}</a></p>}
  </main>
}
