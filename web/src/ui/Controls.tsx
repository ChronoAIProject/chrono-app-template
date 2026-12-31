// Adapted from Untitled UI React (MIT), bff7606. See public/untitled-ui-license.txt.
// components/base/{buttons/button,input/input,badges/badges}.tsx
import type { ReactNode } from 'react'
import { Button as AriaButton, Group, Input as AriaInput, Label, Text, TextField } from 'react-aria-components'
import type { ButtonProps, TextFieldProps } from 'react-aria-components'
import { CheckCircle2, CircleAlert, Info, LoaderCircle } from 'lucide-react'
import './controls.css'

type ActionProps = Omit<ButtonProps, 'children' | 'className'> & {
  children: ReactNode
  color?: 'primary' | 'secondary' | 'destructive'
  iconLeading?: ReactNode
  isLoading?: boolean
}

export function Button({ children, iconLeading, color = 'primary', isLoading, type = 'button', ...props }: ActionProps) {
  return <AriaButton {...props} type={type} isPending={isLoading ?? props.isPending}
    className="ui-button ui:relative ui:inline-flex ui:items-center ui:justify-center ui:gap-1.5 ui:rounded-lg ui:px-3.5 ui:py-2"
    data-color={color}>
    {({ isPending }) => <>
      {isPending ? <LoaderCircle className="ui:motion-safe:animate-spin" size={17} aria-hidden="true" /> : iconLeading}
      <span data-text="" className="ui:px-0.5">{children}</span>
    </>}
  </AriaButton>
}

type InputProps = Omit<TextFieldProps, 'children' | 'className'> & {
  label: string
  placeholder?: string
  hint?: string
  error?: string
}

export function Input({ label, hint, error, placeholder, ...props }: InputProps) {
  return <TextField {...props} isInvalid={Boolean(error) || props.isInvalid} className="ui-field ui:grid ui:gap-1.5">
    <Label>{label}{props.isRequired && <span aria-hidden="true"> *</span>}</Label>
    <Group className="ui-input ui:flex ui:items-center ui:rounded-lg">
      <AriaInput placeholder={placeholder} className="ui:min-w-0 ui:flex-1 ui:px-3 ui:py-2" />
      {error && <CircleAlert aria-hidden="true" size={16} className="ui:me-3" />}
    </Group>
    {(error || hint) && <Text slot="description" className="ui-hint">{error || hint}</Text>}
  </TextField>
}

type Tone = 'neutral' | 'success' | 'error' | 'brand'

export function Badge({ children, tone = 'neutral' }: { children: ReactNode; tone?: Tone }) {
  return <span data-tone={tone} className="ui-badge ui:inline-flex ui:items-center ui:gap-1.5 ui:rounded-full ui:px-2 ui:py-0.5">
    <span className="ui:size-1.5 ui:shrink-0 ui:rounded-full ui:bg-current" aria-hidden="true" />
    {children}
  </span>
}

const icons = { loading: LoaderCircle, error: CircleAlert, success: CheckCircle2, info: Info }
export function Feedback({ kind, children, action }: {
  kind: keyof typeof icons; children: ReactNode; action?: ReactNode
}) {
  const Icon = icons[kind]
  return <div className="ui-feedback ui:flex ui:flex-wrap ui:items-center ui:gap-3 ui:rounded-xl ui:p-4"
    data-tone={kind === 'info' || kind === 'loading' ? 'brand' : kind}>
    <Icon size={19} aria-hidden="true" className={kind === 'loading' ? 'ui:motion-safe:animate-spin' : undefined} />
    <div role={kind === 'error' ? 'alert' : 'status'}>{children}</div>
    {action}
  </div>
}
