import { useState } from 'react'
import { Pressable, StyleSheet, Text, TextInput, View } from 'react-native'
import { LockKeyhole, Pencil, type LucideIcon } from 'lucide-react-native'
import app from '../app.json'

export const colors = {
  paper: '#FAF9F4',
  ink: '#152F2B',
  muted: '#556A64',
  accent: app.expo.extra.brandColor,
  border: '#CED8D1',
  error: '#A63622',
}

type ButtonProps = {
  testID: string
  label: string
  icon: LucideIcon
  onPress: () => void
  disabled?: boolean
  variant?: 'primary' | 'secondary' | 'link' | 'icon'
}

export function Button({ testID, label, icon: Icon, onPress, disabled, variant = 'primary' }: ButtonProps) {
  const primary = variant === 'primary'
  const color = disabled ? colors.muted : primary ? 'white' : colors.accent
  return (
    <Pressable
      testID={testID}
      accessibilityRole="button"
      accessibilityLabel={label}
      accessibilityState={{ disabled: !!disabled }}
      disabled={disabled}
      onPress={onPress}
      style={({ pressed }) => [
        styles.button, styles[variant], primary && disabled && styles.disabled, pressed && styles.pressed,
      ]}
    >
      <Icon size={variant === 'icon' ? 21 : 18} color={color} />
      {variant !== 'icon' && <Text style={[styles.buttonText, { color }]}>{label}</Text>}
    </Pressable>
  )
}

type TextFieldProps = {
  testID: string
  label: string
  value: string
  onChangeText: (text: string) => void
  onFocusChange?: (focused: boolean) => void
  locked: boolean
  compact?: boolean
  error?: string
}

export function TextField({ testID, label, value, onChangeText, onFocusChange, locked, compact, error }: TextFieldProps) {
  const [focused, setFocused] = useState(false)
  function focus(next: boolean) {
    setFocused(next)
    onFocusChange?.(next)
  }
  const Icon = locked ? LockKeyhole : Pencil
  return (
    <View style={[styles.field, compact && { gap: 4 }]}>
      <Text style={styles.label}>{label}</Text>
      <View style={[styles.inputBox, locked && styles.disabled, focused && styles.focused, !!error && styles.invalid]}>
        <TextInput
          testID={testID}
          accessibilityLabel={label}
          accessibilityState={{ disabled: locked }}
          editable={!locked}
          value={value}
          onChangeText={onChangeText}
          onFocus={() => focus(true)}
          onBlur={() => focus(false)}
          returnKeyType="done"
          selectionColor={colors.accent}
          style={styles.input}
        />
        <View pointerEvents="none" style={styles.trailing}>
          <Icon size={17} color={colors.muted} />
        </View>
      </View>
      {error && <Text accessibilityRole="alert" accessibilityLiveRegion="polite" style={styles.error}>{error}</Text>}
    </View>
  )
}

const styles = StyleSheet.create({
  button: {
    flexDirection: 'row', alignItems: 'center', justifyContent: 'center', gap: 7, minHeight: 48,
  },
  primary: { padding: 13, borderRadius: 15, backgroundColor: colors.accent, minHeight: 54 },
  secondary: { padding: 12, borderRadius: 15, borderColor: colors.border, borderWidth: 1, minHeight: 54 },
  link: { flexShrink: 1 },
  icon: { width: 48 },
  buttonText: { fontSize: 15, fontWeight: '600', flexShrink: 1, textAlign: 'center' },
  pressed: { opacity: 0.65 },
  disabled: { backgroundColor: '#E8EDE8' },
  field: { gap: 9 },
  label: { color: colors.ink, fontWeight: '600', fontSize: 15 },
  inputBox: {
    backgroundColor: 'white', borderRadius: 15, borderWidth: 1.5, borderColor: colors.border, justifyContent: 'center',
  },
  input: { paddingVertical: 12, paddingLeft: 15, paddingRight: 45, minHeight: 51, fontSize: 17, color: colors.ink },
  trailing: { position: 'absolute', right: 15 },
  focused: { borderColor: colors.accent },
  invalid: { borderColor: colors.error },
  error: { color: colors.error, fontSize: 14 },
})
