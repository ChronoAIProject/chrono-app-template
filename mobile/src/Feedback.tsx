import { useEffect, type ReactNode } from 'react'
import {
  AccessibilityInfo, ActivityIndicator, KeyboardAvoidingView, Modal, Platform,
  Pressable, ScrollView, StyleSheet, Text, View,
} from 'react-native'
import { useSafeAreaInsets } from 'react-native-safe-area-context'
import { Check, ChevronRight, SearchX, TriangleAlert } from 'lucide-react-native'
import { colors } from './Controls'

type DialogProps = {
  visible: boolean
  title: string
  onClose: () => void
  action?: ReactNode
  children: ReactNode
}

export function Dialog({ visible, title, onClose, action, children }: DialogProps) {
  return (
    <Modal visible={visible} transparent animationType="fade" onRequestClose={onClose}
      supportedOrientations={['portrait', 'landscape']}>
      <KeyboardAvoidingView style={styles.overlay} behavior={Platform.OS === 'ios' ? 'padding' : undefined}>
        <ScrollView key={title} style={styles.dialog} contentContainerStyle={styles.content}
          accessibilityViewIsModal onAccessibilityEscape={onClose}
          keyboardShouldPersistTaps="handled" keyboardDismissMode="on-drag">
          <View style={styles.header}>
            <Text style={styles.heading} accessibilityRole="header">{title}</Text>
            {action}
          </View>
          {children}
        </ScrollView>
      </KeyboardAvoidingView>
    </Modal>
  )
}

export function Toast({ message, onDismiss }: { message: string; onDismiss: () => void }) {
  const { top } = useSafeAreaInsets()
  useEffect(() => {
    AccessibilityInfo.announceForAccessibility(message)
    const timer = setTimeout(onDismiss, 2600)
    return () => clearTimeout(timer)
  }, [message, onDismiss])
  return (
    <View pointerEvents="none" style={[styles.toast, { top: top + 6 }]}>
      <Check size={18} color="white" />
      <Text style={styles.toastText}>{message}</Text>
    </View>
  )
}

type NoticeProps = {
  kind: 'loading' | 'empty' | 'error'
  message: string
  action?: ReactNode
}

export function Notice({ kind, message, action }: NoticeProps) {
  const loading = kind === 'loading'
  const error = kind === 'error'
  const Icon = error ? TriangleAlert : SearchX
  return (
    <View style={styles.notice}>
      <View accessible accessibilityLiveRegion="polite" accessibilityLabel={message}
        accessibilityRole={error ? 'alert' : loading ? 'progressbar' : 'text'}
        accessibilityState={{ busy: loading }} style={styles.notice}>
        {loading ? <ActivityIndicator color={colors.accent} />
          : <Icon color={error ? colors.error : colors.muted} size={26} />}
        <Text style={[styles.detail, error && styles.error]}>{message}</Text>
      </View>
      {action}
    </View>
  )
}

type Choice = {
  testID: string
  label: string
  detail: string
  selected: boolean
  onPress: () => void
  leading?: ReactNode
}

// Compact, non-virtualized options for use inside a scrollable dialog.
export function ChoiceList({ choices }: { choices: Choice[] }) {
  return (
    <View accessibilityRole="list">
      {choices.map(({ testID, label, detail, selected, onPress, leading }) => (
        <Pressable key={testID} testID={testID} accessibilityRole="button"
          accessibilityState={{ selected }} accessibilityLabel={`${label}, ${detail}`}
          onPress={onPress} style={({ pressed }) => [styles.option, (pressed || selected) && styles.selected]}>
          {leading}
          <View style={styles.labels}>
            <Text numberOfLines={2} style={styles.label}>{label}</Text>
            <Text style={styles.detail}>{detail}</Text>
          </View>
          {selected ? <Check color={colors.accent} size={19} /> : <ChevronRight color={colors.muted} size={18} />}
        </Pressable>
      ))}
    </View>
  )
}

const styles = StyleSheet.create({
  overlay: { flex: 1, backgroundColor: '#10292699', justifyContent: 'center', alignItems: 'center' },
  dialog: { backgroundColor: colors.paper, borderRadius: 22, flexGrow: 0, maxHeight: '85%', maxWidth: 440, width: '90%' },
  content: { padding: 20, gap: 14 },
  header: { flexDirection: 'row', gap: 8, alignItems: 'center', justifyContent: 'space-between', flexWrap: 'wrap' },
  heading: { fontSize: 24, fontWeight: '700', color: colors.ink },
  toast: {
    position: 'absolute', alignSelf: 'center', maxWidth: '90%', flexDirection: 'row', alignItems: 'center',
    gap: 8, paddingVertical: 12, paddingHorizontal: 16, backgroundColor: colors.ink, borderRadius: 16,
  },
  toastText: { color: 'white', fontWeight: '600', flexShrink: 1 },
  notice: { alignItems: 'center', gap: 8 },
  error: { color: colors.error },
  option: { flexDirection: 'row', alignItems: 'center', gap: 10, borderRadius: 14, padding: 10, minHeight: 56 },
  selected: { backgroundColor: '#DFEEE6' },
  labels: { flex: 1, gap: 4 },
  label: { fontSize: 16, fontWeight: '600', color: colors.ink },
  detail: { fontSize: 14, color: colors.muted },
})
